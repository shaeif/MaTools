"""Rebuilds oui.txt from the public IEEE MA-L list.

Download https://standards-oui.ieee.org/oui/oui.csv, then run:
    python update_oui.py oui.csv
Writes one `AABBCC<tab>Organization` line per assignment, sorted.
"""
import csv
import sys
from pathlib import Path

rows = {}
with open(sys.argv[1], encoding="utf-8", newline="") as source:
    for row in csv.DictReader(source):
        if row["Registry"] != "MA-L":
            continue
        name = " ".join(row["Organization Name"].split())
        if name:
            rows[row["Assignment"].upper()] = name
lines = [f"{prefix}\t{name}\n" for prefix, name in sorted(rows.items())]
Path(__file__).with_name("oui.txt").write_text("".join(lines), encoding="utf-8", newline="\n")
print(f"{len(lines)} assignments")
