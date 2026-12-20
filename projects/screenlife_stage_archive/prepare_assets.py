#!/usr/bin/env python3
"""Make the two offline source assets (not the film).

From the repository root: python3 projects/screenlife_stage_archive/prepare_assets.py
Requires Python 3.9+ and FFmpeg with libx264. No packages, fonts, or downloaded media.
Run before validating or rendering script.yaml with a vstruc that supports input_edit.
"""

from array import array
from functools import lru_cache
from math import ceil, hypot, pi, sin, sqrt
from pathlib import Path
import random
import re
import shutil
import subprocess
import sys
from tempfile import TemporaryDirectory
import wave
import xml.etree.ElementTree as ET


ASSETS = Path(__file__).resolve().parent / "assets"
FPS = 15
WIDTH, HEIGHT = 960, 540
LEAD_FRAMES = 2 * FPS
BLACK_FRAMES = 8 * FPS
HOUSE_FRAMES = 42
RATE = 48_000
NUMBER = r"[-+]?(?:\d*\.\d+|\d+\.?\d*)"
PATH_TOKEN = re.compile(rf"[MLCZ]|{NUMBER}")


def tag(node):
    return node.tag.rsplit("}", 1)[-1]


def coord(node, key, default=0.0):
    return float(node.get(key, default))


def rgb(value):
    return tuple(bytes.fromhex(value.removeprefix("#")))


def gradient_ramp(gradient, opacity):
    stops = [(coord(s, "offset"), (*rgb(s.get("stop-color")), coord(s, "stop-opacity", 1)))
             for s in gradient]
    ramp = []
    i = 0
    for j in range(256):
        pos = j / 255
        while i + 1 < len(stops) - 1 and pos > stops[i + 1][0]:
            i += 1
        x0, a = stops[i]
        x1, b = stops[i + 1]
        u = max(0.0, min(1.0, (pos - x0) / (x1 - x0)))
        ramp.append(tuple(round(a[c] + (b[c] - a[c]) * u) for c in range(3))
                    + ((a[3] + (b[3] - a[3]) * u) * opacity,))
    return ramp


def subpaths(data):
    """Flatten the plate's absolute M/L/C/Z subset; each returned contour is filled."""
    path = PATH_TOKEN.findall(data)
    i = 0
    contour = []
    while i < len(path):
        op = path[i]
        i += 1
        if op in ("M", "L"):
            if op == "M" and contour:
                yield contour
                contour = []
            contour.append((float(path[i]), float(path[i + 1])))
            i += 2
        elif op == "C":
            x0, y0 = contour[-1]
            x1, y1, x2, y2, x3, y3 = map(float, path[i:i + 6])
            i += 6
            length = hypot(x1 - x0, y1 - y0) + hypot(x2 - x1, y2 - y1) + hypot(x3 - x2, y3 - y2)
            count = max(6, ceil(length / 7))
            for k in range(1, count + 1):
                u = k / count
                v = 1 - u
                contour.append((v**3 * x0 + 3 * v*v*u * x1 + 3 * v*u*u * x2 + u**3 * x3,
                                v**3 * y0 + 3 * v*v*u * y1 + 3 * v*u*u * y2 + u**3 * y3))
        elif op == "Z":
            yield contour
            contour = []
        else:
            raise ValueError(f"Unsupported stage SVG path operation: {op}")
    if contour:
        yield contour


def render_stage(svg, house):
    """Rasterize the authored plate without an external SVG library.

    Only used for stage.svg, whose shapes are filled (no fonts, CSS or filters).
    The editable office props go straight to vstruc's normal SVG renderer.
    """
    canvas = bytearray(WIDTH * HEIGHT * 3)
    definitions = {e.get("id"): e for e in svg.find("{*}defs")}

    @lru_cache(maxsize=None)
    def paint(fill, opacity):
        if not fill.startswith("url(#"):
            return (*rgb(fill), opacity), None
        g = definitions[fill[5:-1]]
        ramp = gradient_ramp(g, opacity)
        if tag(g) == "radialGradient":
            cx, cy, r = coord(g, "cx"), coord(g, "cy"), coord(g, "r")
            return None, lambda x, y: ramp[min(255, int(hypot(x - cx, y - cy) * 255 / r))]
        x0, y0 = coord(g, "x1"), coord(g, "y1")
        dx, dy = coord(g, "x2") - x0, coord(g, "y2") - y0
        scale = 255 / (dx * dx + dy * dy)
        return None, lambda x, y: ramp[min(255, max(0, int(((x - x0) * dx + (y - y0) * dy) * scale)))]

    def span(y, lo, hi, color, sample):
        x0, x1 = max(0, ceil(lo - .5)), min(WIDTH, ceil(hi - .5))
        if x0 >= x1:
            return
        p = (y * WIDTH + x0) * 3
        if color and color[3] == 1:
            canvas[p:p + 3 * (x1 - x0)] = bytes(color[:3]) * (x1 - x0)
            return
        for x in range(x0, x1):
            red, green, blue, a = color if sample is None else sample(x + .5, y + .5)
            if a > 0:
                inv = 1 - a
                canvas[p] = int(red * a + canvas[p] * inv + .5)
                canvas[p + 1] = int(green * a + canvas[p + 1] * inv + .5)
                canvas[p + 2] = int(blue * a + canvas[p + 2] * inv + .5)
            p += 3

    def polygon(verts, color, sample):
        intersections = {}
        for (x0, y0), (x1, y1) in zip(verts, verts[1:] + verts[:1]):
            if y0 == y1:
                continue
            slope = (x1 - x0) / (y1 - y0)
            for y in range(max(0, ceil(min(y0, y1) - .5)), min(HEIGHT, ceil(max(y0, y1) - .5))):
                intersections.setdefault(y, []).append(x0 + (y + .5 - y0) * slope)
        for y, xs in intersections.items():
            xs.sort()
            for lo, hi in zip(xs[::2], xs[1::2]):
                span(y, lo, hi, color, sample)

    def draw(e, fill="#000000", opacity=1.0):
        kind, name = tag(e), e.get("id")
        if kind in {"defs", "title", "desc"}:
            return
        if name in {"house-up", "audience-house"}:
            if not house:
                return
        elif e.get("display") == "none" or (house and name in {"audience-night", "show-special"}):
            return
        fill = e.get("fill", fill)
        opacity *= coord(e, "opacity", 1)
        if kind in {"svg", "g"}:
            for child in e:
                draw(child, fill, opacity)
            return
        color, sample = paint(fill, opacity)
        if kind == "rect":
            x, y = coord(e, "x"), coord(e, "y")
            for row in range(max(0, ceil(y - .5)), min(HEIGHT, ceil(y + coord(e, "height") - .5))):
                span(row, x, x + coord(e, "width"), color, sample)
        elif kind in {"circle", "ellipse"}:
            cx, cy = coord(e, "cx"), coord(e, "cy")
            rx, ry = (coord(e, "r"),) * 2 if kind == "circle" else (coord(e, "rx"), coord(e, "ry"))
            for y in range(max(0, ceil(cy - ry - .5)), min(HEIGHT, ceil(cy + ry - .5))):
                half = rx * sqrt(max(0, 1 - ((y + .5 - cy) / ry)**2))
                span(y, cx - half, cx + half, color, sample)
        elif kind == "path":
            for contour in subpaths(e.get("d")):
                polygon(contour, color, sample)
        else:
            raise ValueError(f"Unsupported element in stage.svg: {kind}")

    draw(svg)
    return bytes(canvas)


def make_video(ffmpeg, path):
    svg = ET.parse(ASSETS / "stage.svg").getroot()
    night = render_stage(svg, house=False)
    house = render_stage(svg, house=True)
    black = bytes(WIDTH * HEIGHT * 3)
    # LX-17 is a hard blackout. The house practicals rise over 11 frames after it.
    rise = 11
    house_rise = []
    for i in range(1, rise + 1):
        level = 1 - (1 - i / rise)**2
        lut = bytes(round(level * x) for x in range(256))
        house_rise.append(house.translate(lut))
    # No grain is applied to the interval that's meant to be literally black.
    up_frame = LEAD_FRAMES + BLACK_FRAMES
    grain = ("format=yuv420p,noise=all_seed=179:c0_seed=179:c0s=6:c0f=t+u:"
             "c1_seed=180:c1s=2:c1f=t+u:c2_seed=181:c2s=2:c2f=t+u:"
             f"enable='lt(n,{LEAD_FRAMES})+gte(n,{up_frame})'")
    command = [ffmpeg, "-hide_banner", "-loglevel", "error", "-nostdin", "-y",
               "-f", "rawvideo", "-pix_fmt", "rgb24", "-s", f"{WIDTH}x{HEIGHT}",
               "-framerate", str(FPS), "-i", "pipe:0", "-an", "-filter_threads", "1",
               "-vf", grain, "-c:v", "libx264", "-threads", "1", "-crf", "17", "-preset", "fast",
               "-g", "30", "-pix_fmt", "yuv420p", "-map_metadata", "-1", "-movflags", "+faststart",
               str(path)]
    with subprocess.Popen(command, stdin=subprocess.PIPE) as proc:
        try:
            for plate, count in ((night, LEAD_FRAMES), (black, BLACK_FRAMES)):
                for _ in range(count):
                    proc.stdin.write(plate)
            for plate in house_rise:
                proc.stdin.write(plate)
            for _ in range(HOUSE_FRAMES - rise):
                proc.stdin.write(house)
        except BrokenPipeError:
            pass  # FFmpeg reports its error on stderr; the exit code is checked below.
        finally:
            proc.stdin.close()
        if proc.wait():
            raise subprocess.CalledProcessError(proc.returncode, command)


def make_applause(path):
    """Seat clusters with individual timing, hand transients, and short stereo reflections."""
    rng = random.Random(170825)
    frames = (BLACK_FRAMES + HOUSE_FRAMES) * RATE // FPS
    left = array("f", [0.0]) * frames
    right = array("f", [0.0]) * frames
    room = 0.0
    for i in range(frames):
        # Quiet recording perspective; no score or dialogue under the black.
        room = .91 * room + .09 * rng.uniform(-1, 1)
        tone = .00047 * sin(2 * pi * 59 * i / RATE)
        left[i] = .0026 * room + tone
        right[i] = .0023 * room + .92 * tone

    # A single patron breaks the stillness. The next few are separated and differently placed.
    events = [(1.12, -.32, .64), (2.47, .37, .52), (3.29, -.28, .57),
              (3.74, -.35, .53), (4.15, .51, .46), (4.51, -.63, .50)]
    # Small auditorium, not a stadium. Each seat has its own tempo and distance.
    for i, start in enumerate((4.43, 4.78, 5.04, 5.18, 5.36, 5.59, 5.73, 6.02, 6.31, 6.48,
                               6.61, 6.97, 7.17, 7.42, 7.61, 7.84, 8.14, 8.39)):
        pan = rng.uniform(-.91, .91)
        pace = rng.uniform(.33, .69)
        level = rng.uniform(.20, .43)
        t = start + rng.uniform(.01, .12)
        while t < 10.50 and t < 9.58 + .9 * (i % 5) / 4:
            events.append((t, pan, level * rng.uniform(.54, 1.07)))
            t += pace * rng.uniform(.78, 1.24)

    for t, pan, strength in sorted(events):
        # Broad initial slap, lower hand/body sound, two imperfect palm/finger contacts.
        signal = []
        body = bright = 0.0
        offset1, offset2 = rng.randint(85, 220), rng.randint(220, 510)
        soft = rng.uniform(.19, .48)
        color = rng.uniform(.13, .40)
        for i in range(3240):
            white = rng.uniform(-1, 1)
            body += .12 * (white - body)
            bright += color * (white - bright)
            attack = min(1, i / 34)
            slap = attack * (.9960**i) * (.75 * bright + .49 * (white - body) + .26 * body)
            palm = attack * (.9976**i) * .52 * body
            fingers = 0.0
            if i >= offset1:
                j = i - offset1
                fingers += soft * min(1, j / 29) * (.9951**j) * (bright + .37 * white)
            if i >= offset2:
                j = i - offset2
                fingers += .27 * min(1, j / 43) * (.9958**j) * (bright - .20 * body)
            signal.append(strength * (slap + palm + fingers))
        at = round(t * RATE)
        for delay, gain, p in ((0, 1.0, pan), (.022, .32, -pan * .75), (.049, .24, pan * .57),
                               (.078, .20, -.38), (.107, .145, .47), (.146, .11, -.64),
                               (.188, .080, .28), (.239, .053, -.21), (.299, .024, .19)):
            j = at + round(delay * RATE)
            l = gain * sqrt((1 - p) / 2)
            r = gain * sqrt((1 + p) / 2)
            low = 0.0
            for s in signal[:max(0, frames - j)]:
                if delay:
                    low += (.78 - min(.60, delay * 2)) * (s - low)
                    s = low
                left[j] += s * l
                right[j] += s * r
                j += 1

    fade_frames = round(RATE * .62)
    peak = max(max(map(abs, left)), max(map(abs, right)))
    scale = min(1.6, .84 / peak)
    pcm = array("h")
    for i, (l, r) in enumerate(zip(left, right)):
        fade = min(1.0, (frames - i - 1) / fade_frames)
        pcm.extend((round(l * scale * fade * 32767), round(r * scale * fade * 32767)))
    if sys.byteorder != "little":
        pcm.byteswap()
    with wave.open(str(path), "wb") as output:
        output.setparams((2, 2, RATE, frames, "NONE", "not compressed"))
        output.writeframes(pcm.tobytes())


def main():
    ffmpeg = shutil.which("ffmpeg")
    if not ffmpeg:
        raise SystemExit("FFmpeg with libx264 must be on PATH.")
    output = ASSETS / "generated"
    output.mkdir(exist_ok=True)
    video = output / "stage_tail.mp4"
    audio = output / "applause.wav"
    with TemporaryDirectory(prefix=".prepare-", dir=output) as staging:
        staging = Path(staging)
        new_video, new_audio = staging / video.name, staging / audio.name
        make_video(ffmpeg, new_video)
        make_applause(new_audio)
        new_video.replace(video)
        new_audio.replace(audio)
    total = (LEAD_FRAMES + BLACK_FRAMES + HOUSE_FRAMES) / FPS
    black_at, up_at = LEAD_FRAMES / FPS, (LEAD_FRAMES + BLACK_FRAMES) / FPS
    print(f"{video}: {total:g} s, silent video; black [{black_at:.1f}, {up_at:.1f}), then house up")
    print(f"{audio}: {total - black_at:g} s, stereo 48 kHz; align sample zero with LX-17 / 25.200 s in-film")


if __name__ == "__main__":
    main()
