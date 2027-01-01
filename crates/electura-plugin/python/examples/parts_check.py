"""A check of one's own: can every part be ordered?

    python3 parts_check.py my-board.electura

Does the same as the plugin "Ready to order" (crates/electura-plugin/examples/parts-check), without the
app. It ends with code 1 when something is wrong, so it can stand in the checks of a repository.
"""

import os
import sys

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
import electura

# Any of these is enough to order a part by.
NUMBERS = ["mpn", "lcsc", "mouser", "digikey"]


def findings(project):
    for line in project.call("bom"):
        if not line.get("footprint"):
            severity, lacks = "error", "has no footprint, so it cannot be on the board"
        elif not any(line.get(number) for number in NUMBERS):
            severity, lacks = "warning", "has no part number to order it by"
        else:
            continue
        for part in line["refs"]:
            yield severity, "{} ({}) {}.".format(part, line.get("value", ""), lacks)


if __name__ == "__main__":
    if len(sys.argv) != 2:
        sys.exit("Usage: python3 parts_check.py <project.electura>")
    with electura.open(sys.argv[1]) as project:
        found = list(findings(project))
    for severity, message in found:
        print("{:8} {}".format(severity, message))
    sys.exit(1 if any(severity == "error" for severity, _ in found) else 0)
