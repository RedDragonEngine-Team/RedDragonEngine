"""Audit packaged runtime --trace logs for actor jitter, foot jumps and melee hits."""
import argparse
import collections
import json
import math
from pathlib import Path


def summarize(path):
    actors = collections.defaultdict(list)
    gait = collections.defaultdict(list)
    last = None
    with path.open(encoding="utf8", errors="replace") as stream:
        for line in stream:
            if line.startswith("NPC_POSE "):
                pose = json.loads(line[9:])
                actors[pose["id"]].append(pose)
            if not line.startswith("MOTION "):
                continue
            frame = json.loads(line[7:])
            if last and frame["frame"] == last["frame"] + 1 and frame["state"] in ("Walk", "Run", "Sprint"):
                for foot in frame["feet"]:
                    i = foot["index"]
                    meters = math.dist(last["joints"][i][2], frame["joints"][i][2])
                    gait[frame["state"]].append((round(meters * 100, 2), frame["frame"]))
            last = frame
    if not actors or last is None:
        raise ValueError(f"{path} requires NPC_POSE and MOTION lines")
    summary = {}
    for actor, frames in sorted(actors.items()):
        jitter = 0
        contacts = []
        damage = []
        for a, b, c in zip(frames, frames[1:], frames[2:]):
            if c["frame"] == b["frame"] + 1 == a["frame"] + 2:
                if math.dist(a["position"], c["position"]) < 0.005 and math.dist(a["position"], b["position"]) > 0.025:
                    jitter += 1
        for a, b in zip(frames, frames[1:]):
            if b["frame"] != a["frame"] + 1:
                continue
            if a.get("strike_spent") is False and b.get("strike_spent") is True:
                # The HP delta belongs to the whole frame, possibly with simultaneous contacts.
                contacts.append([b["frame"], b["state"], round(a["player_hp"] - b["player_hp"], 2)])
            if "hp" in b and a["hp"] > b["hp"]:
                damage.append([b["frame"], round(a["hp"] - b["hp"], 2)])
        summary[actor] = dict(frames=len(frames), reversals=jitter,
                              invalid=sum(not f["finite"] for f in frames),
                              contacts=contacts, damage_received=damage)
    return dict(actors=summary, max_ankle_step_cm_and_frame={k: max(v) for k, v in gait.items()})


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("trace", type=Path)
    print(json.dumps(summarize(parser.parse_args().trace), indent=2))
