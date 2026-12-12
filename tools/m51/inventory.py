"""Read-only recursive media audit. Output outside the source archive."""
import csv, os, sys
from pathlib import Path
from PIL import Image
import soundfile

root, out = map(Path, sys.argv[1:])
if out.resolve().is_relative_to(root.resolve()):
    raise ValueError("Choose an output outside the archive")
with out.open("x", encoding="utf-8-sig", newline="") as stream:
    writer = csv.writer(stream)
    writer.writerow("path format bytes width height seconds hz channels error".split())
    for directory, _, files in os.walk(root, onerror=lambda e: writer.writerow([e.filename]+[""]*7+[str(e)])):
        for name in files:
            path = Path(directory, name)
            ext = path.suffix.lower()[1:]
            row = [path.relative_to(root), ext] + [""]*7
            try:
                row[2] = path.stat().st_size
                if ext in {"jpg","jpeg","png","tga","tif","tiff","bmp","webp","dds"}:
                    with Image.open(path) as im:
                        row[3:5] = im.size
                elif ext in {"wav","ogg","flac","mp3","aiff"}:
                    info = soundfile.info(str(path))
                    row[5:8] = [round(info.duration,4),info.samplerate,info.channels]
            except Exception as error:
                row[-1] = str(error)
            writer.writerow(row)
