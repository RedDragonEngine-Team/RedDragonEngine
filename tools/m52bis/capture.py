"""Capture matched player inputs from two packaged builds. Never edits the source packages."""
import argparse
import json
import os
import subprocess
import tempfile
from pathlib import Path

import imageio_ffmpeg

parser = argparse.ArgumentParser()
parser.add_argument("package", type=Path)
parser.add_argument("output", type=Path)
parser.add_argument("name")
parser.add_argument("actions")
parser.add_argument("--frames", type=int, default=360)
parser.add_argument("--follow", action="store_true")
parser.add_argument("--view", type=Path)
parser.add_argument("--trace", action="store_true")
args = parser.parse_args()
package = args.package.resolve()
out = args.output.resolve()
out.mkdir(parents=True, exist_ok=True)
base = out / args.name
view = dict(position=[2.5, 1.15, 2.5], target=[0, 1.1, 0], fov=46, soak_seconds=0)
if args.view:
    view = json.loads(args.view.read_text(encoding="utf-8-sig"))
base.with_suffix(".json").write_text(json.dumps(view))
base.with_suffix(".txt").write_text(args.actions)
with tempfile.TemporaryDirectory(dir=out) as frames:
    env = {k:v for k,v in os.environ.items() if not k.startswith("RDE_")}
    if args.trace:
        env["RDE_MOTION_TRACE"] = "1"
    env.update(RDE_RUNTIME_CAPTURE="1", RDE_SKIP_MAIN_MENU="1",
               RDE_CAPTURE_FOLLOW_CAM=str(int(args.follow)), RDE_CAPTURE_VIDEO_DIR=frames,
               RDE_CAPTURE_VIDEO_FRAMES=str(args.frames), RDE_CAPTURE_VIDEO_STRIDE="1",
               RDE_SCRIPTED_ACTIONS=args.actions)
    with base.with_suffix(".log").open("w") as log:
        subprocess.run([package/"MetallariVsTruzzi.exe","--capture",base.with_suffix(".json"),
                        base.with_suffix(".png"),package/"game.scene.json"],cwd=package,env=env,
                       stdout=log,stderr=subprocess.STDOUT,check=True)
    count = len(list(Path(frames).glob("frame_*.png")))
    if count != args.frames:
        raise RuntimeError(f"Unexpected frame count {count}")
    subprocess.run([imageio_ffmpeg.get_ffmpeg_exe(),"-loglevel","error","-n","-framerate","30",
                    "-i",str(Path(frames)/"frame_%05d.png"),"-c:v","libx264","-pix_fmt","yuv420p",
                    "-crf","17",base.with_suffix(".mp4")],check=True)
