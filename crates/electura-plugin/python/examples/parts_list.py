"""A parts list in another format: a Markdown table.

    python3 parts_list.py my-board.electura parts.md

Does the same as the plugin "Parts list as Markdown" (crates/electura-plugin/examples/parts-list),
without the app.
"""

import os
import sys

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
import electura


def cell(text):
    return str(text).replace("|", "\\|")  # a bar would end the cell


def table(name, lines):
    rows = ["# " + cell(name), "", "| Quantity | Parts | Value | Footprint | Part number |", "|---:|---|---|---|---|"]
    for line in lines:
        cells = [line["qty"], ", ".join(line["refs"]), line.get("value", ""), line.get("footprint", ""), line.get("mpn", "")]
        rows.append("| " + " | ".join(cell(c) for c in cells) + " |")
    return "\n".join(rows) + "\n"


if __name__ == "__main__":
    if len(sys.argv) != 3:
        sys.exit("Usage: python3 parts_list.py <project.electura> <parts.md>")
    with electura.open(sys.argv[1]) as project:
        text = table(project.data["name"], project.call("bom"))
    with open(sys.argv[2], "w", encoding="utf-8", newline="\n") as file:
        file.write(text)
