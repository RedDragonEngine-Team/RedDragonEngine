"""Evaluate the rotating 30 minute showcase run and its nvidia-smi monitor."""
import csv
from collections import Counter
import json
from pathlib import Path
import sys
import numpy as np

root = Path(sys.argv[1])
rows = [json.loads(line) for line in (root/"soak/soak.jsonl").read_text().splitlines()]
hw = list(csv.reader((root/"hardware.csv").read_text().splitlines()))
assert rows[-1]["s"] >= 1799 and len(rows) == rows[-1]["frame"]
scene = Counter(r["scene"] for r in rows)
v = Counter(tuple(r["validation"] or ()) for r in rows)
temps, util, vram, ram, cpu = np.array([line[1:] for line in hw],float).T
gpu = np.array([r["gpu_ms"] for r in rows])
wall = np.array([r["wall_ms"] for r in rows])
tracked = np.array([r["tracked_bytes"] for r in rows])/2**20
report = f"""# Stabilità della build 0e783c7

La prova RDE_SOAK_SECONDS=1800 ha registrato {len(rows)} frame in {rows[-1]['s']:.2f} s fino all’ultimo campione. Il ciclo varia camera, sole, scala interna, profili e SSR. RTX effettivo in {sum(r["rt"] for r in rows)} frame. La modalità RTX del profilo non implica dispatch RTX nel soggiorno.

| Scena | Frame |
|---|---:|
""" + "".join(f"| {name} | {count} |\n" for name,count in scene.items())
report += f"""
Distribuzione dei contatori Vulkan per frame {dict(v)}.

| Misura | Primo | Ultimo | Picco |
|---|---:|---:|---:|
| GPU °C | {temps[0]:.0f} | {temps[-1]:.0f} | {max(temps):.0f} |
| VRAM intera GPU MiB | {vram[0]:.0f} | {vram[-1]:.0f} | {max(vram):.0f} |
| Working set processo MiB | {ram[0]/2**20:.1f} | {ram[-1]/2**20:.1f} | {max(ram)/2**20:.1f} |
| Memoria locale tracciata MiB | {tracked[0]:.1f} | {tracked[-1]:.1f} | {max(tracked):.1f} |

Utilizzo GPU medio {util.mean():.1f}%, massimo {util.max():.0f}%. CPU del processo {cpu[-1]:.1f} secondi cumulativi. Il monitor campiona ogni 10 secondi e il primo campione precede il caricamento. Mediana GPU delle finestre iniziale e finale {np.median(gpu[:900]):.2f} e {np.median(gpu[-900:]):.2f} ms su circa 900 frame per finestra. P99 wall di render_frame {np.percentile(wall,99):.2f} ms esclusa la pausa del limitatore.

Build intermedia con sonde RTX iniziali. Le prove e le compilazioni concorrenti alterano i tempi e la VRAM globale. Il ciclo cambia scene e profili, quindi la variazione di memoria non basta a dimostrare o escludere un leak. Ripetere sulla build conclusiva con VSM e cache progressiva. Dati in soak/soak.jsonl, hardware.csv, soak.log e soak.err.
"""
Path("docs/MANDATO_47_STABILITY_REPORT.md").write_text(report, encoding="utf8")

