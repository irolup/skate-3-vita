#!/usr/bin/env python3
"""Reads the converter's report (step 3 of the README's guide) and says whether the Vita misses anything.

Three parts need a Windows program and are always reported: the ocean's animation and the menu tables and music pack the
Vita makes by itself. Anything else in the report is missing game data.

    python3 tools/check_setup.py ../game_data/prepared
"""
import argparse
import json
from pathlib import Path

EXPECTED = {"Environment ocean", "Environment menus", "Music"}


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("prepared", type=Path, help="the converter's --output folder")
    prepared = parser.parse_args().prepared
    pointer = prepared / "installation.json"
    if not pointer.is_file():
        raise SystemExit(f"{pointer} is not there: the converter has not finished")
    install = prepared / json.loads(pointer.read_text())["directory"]
    warnings = json.loads((install / "setup-report.json").read_text())["warnings"]
    problems = [w for w in warnings if w.get("component") not in EXPECTED]
    for w in problems:
        print(f"MISSING {w.get('component')}: {w.get('error')}")
        if "vgmstream-cli" in str(w.get("error")):
            print("  delete the old sound decoder and run the converter again: "
                  f"rm -rf {prepared}/tools/vgmstream-cli")
    if problems:
        raise SystemExit("the game data is not complete: fix this before step 4")
    print("everything the Vita needs is there")


if __name__ == "__main__":
    main()
