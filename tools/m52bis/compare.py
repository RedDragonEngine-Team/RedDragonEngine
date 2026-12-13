"""Present synchronized 30 Hz captures at normal and quarter speed."""
import argparse
import subprocess
from pathlib import Path
import imageio_ffmpeg

parser = argparse.ArgumentParser()
parser.add_argument("before", type=Path)
parser.add_argument("after", type=Path)
parser.add_argument("out", type=Path)
args = parser.parse_args()
for suffix in (".json",".txt"):
    if args.before.with_suffix(suffix).read_bytes() != args.after.with_suffix(suffix).read_bytes():
        raise ValueError("Camera or input mismatch")
for file in (args.before,args.after):
    if "2200 GIS streets" not in file.with_suffix(".log").read_text(errors="replace"):
        raise ValueError("Missing world data")
ff = imageio_ffmpeg.get_ffmpeg_exe()
video = ("[0:v]scale=960:540[a];[1:v]scale=960:540[b];"
         "[a][b]hstack=inputs=2,split=2[fast][slow];"
         "[fast]setpts=PTS-STARTPTS[x];[slow]setpts=4*(PTS-STARTPTS)[y];"
         "[x][y]concat=n=2:v=1:a=0,fps=30[v]")
subprocess.run([ff,"-loglevel","error","-n","-i",args.before,"-i",args.after,
                "-filter_complex",video,"-map","[v]","-c:v","libx264","-crf","18",
                "-pix_fmt","yuv420p","-movflags","+faststart",args.out],check=True)
