"""Offline end-to-end smoke test. Run from outside the generated project."""
import array
import json
import os
import shutil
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
        assert json.loads(run(cli, 'qa', video, '--json'))['status'] == 'pass'
        result = json.loads(run(cli, 'render', script, '--hwaccel', 'cpu', '-o', video,
                                '--draft', '--width', '480', '--height', '270', '--fps', '20',
                                '--qa', '--json'))
        qa = result['qa']
        if name == 'screenlife':
            assert qa['status'] == 'review' and all(i['code'] in {
                'text_overflow', 'text_safe_area', 'text_clipped'} for i in qa['issues']), qa
        else:
            assert qa['status'] == 'pass', qa
        assert qa['shots'][0]['start_frame'] == 0 and qa['shots'][-1]['end_frame'] == 20
        assert qa['expected'] == dict(width=480, height=270, fps=20, frames=20,
                                      duration_sec=1, audio_required=True), qa
        assert qa['measured']['frames'] == 20 and result['render']['total_frames'] == 20

    def check(path, status, code=None, env=None):
        before = path.read_bytes() if path.exists() else None
        p = subprocess.run([cli, 'qa', path, '--json'], cwd=root, env=env, stdout=subprocess.PIPE)
        report = json.loads(p.stdout)
        assert report['version'] == 1 and report['status'] == status, report
        assert p.returncode == {'fail': 1, 'incomplete': 2}.get(status, 0), report
        if code:
            assert code in [i['code'] for i in report['issues']], report
        if before is not None:
            assert path.read_bytes() == before
        print(path.name, status, p.returncode)

    for name, audio, status, code in [
        ('normal', 'sine=d=1', 'pass', None),
        ('silent', 'anullsrc=d=1', 'review', 'silent_audio'),
        ('mute', None, 'review', 'missing_audio'),
        ('mismatch', 'sine=d=0.25', 'fail', 'av_duration_mismatch'),
    ]:
        path = root / (name + '.mp4')
        inputs = ['-f', 'lavfi', '-i', audio] if audio else []
        run('ffmpeg', '-v', 'error', '-f', 'lavfi', '-i', 'testsrc2=s=160x90:r=24:d=1',
            *inputs, '-c:v', 'libx264', '-movflags', '+faststart', path)
        check(path, status, code)
    assert '需复核' in run(cli, 'qa', root / 'silent.mp4').decode()
    normal = root / 'normal.mp4'
    broken = root / 'truncated.mp4'
    data = normal.read_bytes()
    broken.write_bytes(data[:len(data) * 2 // 3])
    check(broken, 'fail')
    check(root / 'absent.mp4', 'incomplete')
    check(normal, 'incomplete', env={'PATH': str(root)})

    # Simulate a probe reporting a missing required track only after the encoder closes.
    proxy = root / 'ffprobe'
    proxy.write_text("""#!/bin/sh
for arg do
    if [ "$arg" = "$QA_OUTPUT" ]; then
        printf '%s\\n' '{"streams":[{"codec_type":"video","width":640,"height":360,"avg_frame_rate":"24/1","duration":"1"}]}'
        exit 0
    fi
done
exec "$REAL_PROBE" "$@"
""")
    proxy.chmod(0o700)
    output = root / 'retained.mp4'
    env = dict(os.environ, PATH=str(root) + os.pathsep + os.environ['PATH'],
               QA_OUTPUT=str(output.resolve()), REAL_PROBE=shutil.which('ffprobe'))
    p = subprocess.run([cli, 'render', project / 'analog.json', '--hwaccel', 'cpu', '-o', output,
                        '--qa', '--json'], cwd=root, env=env, stdout=subprocess.PIPE)
    qa = json.loads(p.stdout)['qa']
    assert p.returncode == 1 and qa['status'] == 'fail', qa
    assert any(i['code'] == 'missing_audio' for i in qa['issues']), qa
    assert output.stat().st_size > 0
    check(output, 'pass')
    original = json.loads(run(cli, 'render', project / 'analog.json', '--hwaccel', 'cpu',
                              '-o', root / 'original.mp4', '--json'))
    assert 'qa' not in original

    # Universal IR: real text, previews, reproducible cache and partial invalidation.
    demo = root / 'film.yaml'
    sample = (Path(__file__).resolve().parents[1] / 'examples/film_qa.yaml').read_text()
    demo.write_text(sample)
    film = root / 'film.mp4'
    report = root / 'report'

    def render_sample(*args):
        result = json.loads(run(cli, 'render', demo, '--hwaccel', 'cpu', '-o', film,
                                '--stable-seed', '--frame-cache', '--cache-dir', root / 'frames',
                                '--qa', '--json', *args))
        stats = result['render']
        print('frames/hits/misses', stats['total_frames'], stats['cache_hits'], stats['cache_misses'])
        assert stats['cache_write_errors'] == stats['cache_bypassed'] == 0
        return result

    cold = render_sample('--report-dir', report, '--screenshots')
    assert cold['render']['cache_misses'] == 40
    assert json.loads((report / 'report.json').read_text()) == cold['qa']
    assert (report / 'index.html').is_file() and list(report.glob('*-detail.png'))
    assert {'reading_time', 'text_clipped', 'text_overflow'} <= {i['code'] for i in cold['qa']['issues']}
    html = (report / 'index.html').read_text()
    assert 'data-shot="warning"' in html and 'data-time="1.000000"' in html
    assert 'src="../film.mp4"' in html and 'film.currentTime' in html
    assert list(report.glob('*-before.png')) and list(report.glob('*-after.png'))
    assert next(i for i in cold['qa']['issues'] if i['code'] == 'text_clipped')['evidence_sec'] == 1.0
    def decoded():
        return run('ffmpeg', '-v', 'error', '-i', film, '-map', '0:v', '-f', 'framemd5', '-')
    expected = decoded()
    assert render_sample()['render']['cache_hits'] == 40 and decoded() == expected
    next((root / 'frames').rglob('*.rgba')).write_bytes(b'broken')
    assert render_sample()['render']['cache_hits'] == 39 and decoded() == expected
    assert render_sample('--clip', 'warning')['render']['source_start_frame'] == 20
    segment = render_sample('--range', '0.5:1.25')
    assert segment['render']['total_frames'] == 15 and segment['qa']['shots'][1]['start_frame'] == 10
    demo.write_text(sample.replace('zoom: 2,', 'zoom: 1.5,'))
    assert render_sample()['render']['cache_misses'] == 20
    for args in [('--range', '1:0'), ('--clip', 'absent')]:
        assert subprocess.run([cli, 'render', demo, '-o', film, *args], cwd=root,
                              capture_output=True).returncode != 0

    # Render the same desktop with the same custom wallpaper. The OS must
    # change the shell, not the pixels in the middle of an empty desktop.
    examples = Path(__file__).resolve().parents[1] / 'examples'
    run(cli, 'validate', examples / 'analog_gallery.yaml')
    demo = (examples / 'xp_showcase.yaml').read_text()
    for height in (360, 720):
        frames = []
        for os_name in ('xp_bliss', 'xp_classic'):
            script = project / (os_name + '.yaml')
            script.write_text(demo.replace('os: xp_bliss', f'os: {os_name}\n  wallpaper: preview.png'))
            shutil.copyfile(preview, project / 'preview.png')
            output = root / (os_name + '.mp4')
            result = json.loads(run(cli, 'render', script, '--width', str(height * 16 // 9),
                                    '--height', str(height), '--fps', '5', '--hwaccel', 'cpu',
                                    '--qa', '--json', '-o', output))
            issues = result['qa']['issues']
            assert not [i for i in issues if i['code'] == 'text_clipped'], issues
            assert not [i for i in issues if i['code'] == 'text_overflow'], issues
            frames.append(run('ffmpeg', '-v', 'error', '-ss', '1', '-i', output, '-frames:v', '1',
                              '-vf', 'scale=320:180', '-pix_fmt', 'rgb24', '-f', 'rawvideo', '-'))
        def mean_diff(start, stop):
            a, b = (frame[start:stop] for frame in frames)
            return sum(abs(x - y) for x, y in zip(a, b)) / len(a)
        assert mean_diff(320 * 60 * 3, 320 * 120 * 3) < 4
        assert mean_diff(320 * 173 * 3, 320 * 180 * 3) > 20
        print('xp shell and wallpaper', height, 'ok')
