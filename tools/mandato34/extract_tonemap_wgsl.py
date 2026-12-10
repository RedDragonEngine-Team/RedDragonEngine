"""Extract tonemapping helpers from SCENE_WGSL into a shared tonemap.wgsl (Mandato 34 WS17/WS21).

Moves aces/agx/filmic/reinhard/neutral/apply_tonemap/srgb_to_linear/linear_to_srgb verbatim
so the raster scene pass and the HDRI sky backdrop share one implementation.
"""
import re
import sys

path = sys.argv[1]
out_wgsl = sys.argv[2]
src = open(path, encoding="utf-8").read()
names = ["aces_tonemap", "agx_tonemap", "filmic_tonemap", "reinhard_tonemap", "neutral_tonemap",
         "apply_tonemap", "srgb_to_linear", "linear_to_srgb"]
start_scene = src.index("pub const SCENE_WGSL")
end_scene = src.index("pub const SKY_WGSL")
scene = src[start_scene:end_scene]
moved = []
for n in names:
    m = re.search(r"\nfn " + n + r"\(", scene)
    assert m, n
    i = m.start() + 1
    j = scene.index("{", i)
    depth = 0
    k = j
    while True:
        if scene[k] == "{":
            depth += 1
        elif scene[k] == "}":
            depth -= 1
            if depth == 0:
                break
        k += 1
    end = k + 1
    # swallow following newline(s)
    while end < len(scene) and scene[end] in "\r\n":
        end += 1
    moved.append(scene[i:k + 1])
    scene = scene[:i] + scene[end:]
header = "// Shared display transforms (tonemappers + sRGB-ish gamma) used by the raster scene pass and the\n// HDRI sky backdrop so both are graded identically (Mandato 34 WS17 / WS21).\n"
open(out_wgsl, "w", encoding="utf-8", newline="\n").write(header + "\n\n".join(m.replace("\r\n", "\n") for m in moved) + "\n")
src = src[:start_scene] + scene + src[end_scene:]
open(path, "w", encoding="utf-8", newline="").write(src)
print("moved", len(moved))
