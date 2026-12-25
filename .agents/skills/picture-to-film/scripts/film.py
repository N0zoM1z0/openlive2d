#!/usr/bin/env python3
"""Render a scene as a video, in parts at the same time, and check it.

  film.py SCENE.can3 OUT.mp4 [--voice VOICE.wav --start N --quiet DB --mouth TRACK,...] [--lines LINES.txt]
          [--louder DB] [--jobs 3] [--width 640] [--glow 0.4] [--out 15] [--sound MIX.wav]

The parts have the same pictures as the whole scene: `l2d motion --range` lets physics run up to them.
With --voice it tells how far the mouths of these tracks move while nobody speaks (wanted: 0.000); --lines, the
file for lips.py, says better than the loudness when somebody does.
A small --width is a draft in a fifth of the time. --glow lets bright places shine over their edges, like a lens
does at night: 0.2 is little, 0.5 much. --out: the last frames go to black, and the sound with them.
--sound: this file from --start on in place of the sounds of the scene, which often has only the voice for the mouth.
OUT-sheet.png gets 24 moments of the finished film.
"""
import argparse
import json
import os
import shutil
import subprocess
import sys
import tempfile
from concurrent.futures import ThreadPoolExecutor

from PIL import Image

import speech


def run(*command):
    r = subprocess.run([str(c) for c in command], capture_output=True, text=True)
    if r.returncode:
        sys.exit(f"{' '.join(map(str, command[:3]))}: {r.stdout}{r.stderr}")
    return r.stdout


def size(folder):
    with Image.open(f"{folder}/{sorted(os.listdir(folder))[0]}") as i:
        return i.size


def main():
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    p.add_argument("scene")
    p.add_argument("out")
    p.add_argument("--voice")
    p.add_argument("--start", type=int, default=0)
    p.add_argument("--quiet", type=float, default=16)
    p.add_argument("--lines")
    p.add_argument("--mouth", metavar="TRACK[,TRACK]")
    p.add_argument("--louder", type=float, default=0)
    p.add_argument("--width", type=int)
    p.add_argument("--sound")
    p.add_argument("--glow", type=float, default=0)
    p.add_argument("--out", dest="end", type=int, default=0)
    p.add_argument("--jobs", type=int, default=3)
    a = p.parse_args()
    l2d = os.environ.get("L2D", "l2d")
    base = os.path.splitext(a.out)[0]
    work = tempfile.mkdtemp(prefix="film-", dir=os.path.dirname(os.path.abspath(a.out)))
    try:
        run(l2d, "motion", a.scene, f"{work}/curves.json", "--physics")
        with open(f"{work}/curves.json") as f:
            data = json.load(f)
        frames, fps, first = data["frames"], data["fps"], int(data["range"][0])
        if a.voice and a.mouth:
            if a.lines:
                with open(a.lines) as f:
                    rows = [line.split() for line in f if line.strip() and not line.startswith("#")]
                words = [(int(r[0]) - a.start, int(r[1]) - a.start) for r in rows]
            else:
                words = speech.words(speech.loudness(a.voice, fps), fps, a.quiet)
            spoken = {i + a.start for x, y in words for i in range(x - 4, y + 5)}
            for track in a.mouth.split(","):
                still = [(v, i + first) for i, v in enumerate(data["tracks"][track]["ParamMouthOpenY"])
                         if i + first not in spoken]
                most = max(still, default=(0, 0))
                print(f"{track}: mouth while nobody speaks: at most {most[0]:.3f}, at frame {most[1]}")

        cuts = [first + frames * k // a.jobs for k in range(a.jobs + 1)]
        with ThreadPoolExecutor(a.jobs + 1) as pool:
            # A tiny film has the sounds of the whole scene, mixed as in the tool
            jobs = [pool.submit(run, l2d, "motion", a.scene, f"{work}/sound.mp4", "--width", 96)]
            jobs += [pool.submit(run, "nice", "-n", 19, l2d, "motion", a.scene, f"{work}/{k}/", "--physics",
                                 "--range", f"{x},{y - 1}", *(["--width", a.width] if a.width else [])) for k, (x, y) in enumerate(zip(cuts, cuts[1:]))]
            for job in jobs:
                job.result()
        width, height = size(f"{work}/0")
        os.mkdir(f"{work}/all")
        pictures = [f"{work}/{k}/{n}" for k in range(a.jobs) for n in sorted(os.listdir(f"{work}/{k}"))]
        if len(pictures) != frames:
            sys.exit(f"{len(pictures)} pictures instead of {frames}")
        for i, path in enumerate(pictures):
            os.rename(path, f"{work}/all/{i:05}.png")
        looks, sounds = "format=gbrp", f"volume={a.louder}dB"
        if a.sound:
            sounds = f"adelay={1000 * a.start / fps:.0f}:all=1,apad,atrim=0:{frames / fps:.4f}," + sounds
        if a.glow:  # what is brighter than skin at night, blurred twice, near and wide
            bright = ":".join(f"{c}='clip((val-150)*2.4,0,255)'" for c in "rgb")
            looks += (f",split=3[p][q][r];[q]lutrgb={bright},scale=iw/2:-2,gblur=sigma={width / 320},scale={width}:{height}[near];"
                      f"[r]lutrgb={bright},scale=iw/4:-2,gblur=sigma={width / 130},scale={width}:{height}[wide];"
                      f"[p][near]blend=all_mode=screen:all_opacity={a.glow}[one];"
                      f"[one][wide]blend=all_mode=screen:all_opacity={0.7 * a.glow:.3f}")
        if a.end:
            looks += f",fade=t=out:start_frame={frames - a.end}:nb_frames={a.end}"
            sounds += f",afade=t=out:st={(frames - a.end) / fps:.3f}:d={a.end / fps:.3f}"
        run("ffmpeg", "-y", "-loglevel", "error", "-framerate", fps, "-i", f"{work}/all/%05d.png",
            "-i", a.sound or f"{work}/sound.mp4", "-map", "0:v", "-map", "1:a?", "-c:v", "libx264", "-crf", 15,
            "-vf", looks, "-pix_fmt", "yuv420p", "-af", sounds, "-c:a", "aac", "-b:a", "192k",
            "-movflags", "+faststart", a.out)
        run("ffmpeg", "-y", "-loglevel", "error", "-i", a.out, "-vf",
            f"select='not(mod(n,{max(frames // 24, 1)}))',scale=480:-1,tile=6x4", "-frames:v", 1, f"{base}-sheet.png")
        print(f"{a.out}: {frames} frames at {fps:g} per second")
    finally:
        shutil.rmtree(work)


if __name__ == "__main__":
    main()
