"""Offline end-to-end smoke test. Run from outside the generated project."""
import array
import json
import subprocess
import sys
import tempfile
from pathlib import Path

cli = Path(sys.argv[1]).resolve()


def run(*args):
    return subprocess.check_output(args, cwd=root)


with tempfile.TemporaryDirectory() as tmp:
    root = Path(tmp)
    project = root / 'project'
    project.mkdir()
    run('ffmpeg', '-v', 'error', '-f', 'lavfi', '-i',
        'sine=frequency=440:sample_rate=44100:duration=1', project / 'tone.wav')
    scene = dict(preset='rainy_courtyard', backend='software3d')
    config = project / 'preview.json'
    config.write_text(json.dumps(dict(scene, width=180, height=320, fps=24, duration_sec=10)))
    preview = root / 'preview.png'
    run(cli, 'sandbox', 'preview', config, '-o', preview)
    assert run('ffprobe', '-v', 'error', '-show_entries', 'stream=width,height',
               '-of', 'csv=p=0', preview).strip() == b'180,320'
    for name, content in {
        'analog': dict(scenes=[dict(type='title_card', id='title', heading='SIGNAL', duration_sec=1)]),
        'screenlife': dict(steps=[dict(action='open_window', window='ai', greeting='Signal', duration=1)]),
        '3d': dict(scenes=[dict(scene, type='scene3d', id='window', duration_sec=1)]),
    }.items():
        script = project / (name + '.json')
        video = root / (name + '.mp4')
        sheet = root / (name + '.png')
        script.write_text(json.dumps(dict(content, meta=dict(title=name, organization='QA'),
            video=dict(width=640, height=360, fps=24), beds=[],
            soundtracks=[dict(source=dict(kind='file', path='tone.wav'), gain=1)])))
        run(cli, 'validate', script)
        run(cli, 'assets', script)
        run(cli, 'render', script, '--hwaccel', 'cpu', '-o', video)
        run(cli, 'inspect', video, '--cols', '2', '--rows', '2', '-o', sheet)
        assert sheet.stat().st_size > 0
        streams = json.loads(run('ffprobe', '-v', 'error', '-show_streams', '-of', 'json', video))['streams']
        v, a = (next(s for s in streams if s['codec_type'] == kind) for kind in ('video', 'audio'))
        assert (v['width'], v['height'], int(v['nb_frames'])) == (640, 360, 24), v
        assert abs(float(v['duration']) - 1) < .05 and int(a['sample_rate']) == 48000
        assert run('ffprobe', '-v', 'error', '-select_streams', 'v:0', '-skip_frame', 'nokey',
                   '-show_entries', 'frame=key_frame', '-of', 'csv=p=0', video).startswith(b'1')
        pcm = array.array('h', run('ffmpeg', '-v', 'error', '-i', video, '-ac', '1', '-f', 's16le', '-'))
        assert max(pcm) > 100 and 45000 < len(pcm) < 51000
        print(name, v['codec_name'], a['codec_name'], v['nb_frames'], max(pcm))
