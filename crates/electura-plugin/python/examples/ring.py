"""A generator: places components evenly on a circle.

    python3 ring.py my-board.electura --parts D1 D2 D3 --middle 50 40 --radius 10

Does the same as the plugin "Ring" (crates/electura-plugin/examples/ring), without the app. In the app
the user sees a proposal first; here the file is changed, or another one is written with -o.
"""

import argparse
import math
import os
import sys

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
import electura


def places(parts, x, y, radius, start=0.0, turn=True):
    """One edit for each part. 0° is at the top; on the board y points down, so this runs clockwise."""
    for i, part in enumerate(parts):
        degrees = start + 360 * i / len(parts)
        angle = math.radians(degrees)
        edit = {"op": "move_on_board", "ref": part, "x": round(x + radius * math.sin(angle), 3), "y": round(y - radius * math.cos(angle), 3)}
        if turn:
            edit["rot"] = round(degrees % 360, 3)
        yield edit


if __name__ == "__main__":
    options = argparse.ArgumentParser(description="Places components evenly on a circle.")
    options.add_argument("project")
    options.add_argument("--parts", nargs="+", required=True, metavar="D1")
    options.add_argument("--middle", nargs=2, type=float, required=True, metavar=("X", "Y"), help="in mm")
    options.add_argument("--radius", type=float, default=10.0, help="in mm")
    options.add_argument("--start", type=float, default=0.0, help="where the first one is, in degrees")
    options.add_argument("--upright", action="store_true", help="do not turn them with the circle")
    options.add_argument("-o", "--output", help="write here instead of changing the file")
    chosen = options.parse_args()
    with electura.open(chosen.project) as project:
        for line in project.edit(*places(chosen.parts, *chosen.middle, chosen.radius, chosen.start, not chosen.upright)):
            print(line)
        project.save(chosen.output)
