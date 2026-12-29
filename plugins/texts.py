#!/usr/bin/env python3
from pathlib import Path

HERE = Path(__file__).resolve().parent
rows = []
for path in sorted(HERE.glob("*/texts.txt")):
    for line in path.read_text(encoding="utf-8").splitlines():
        key, english, italian = (part.strip() for part in line.split(" | "))
        rows.append((f"{path.parent.name}.{key}", english, italian))
for index, code in ((1, "en"), (2, "it")):
    text = "".join(f"{row[0]} = {row[index]}\n" for row in rows)
    (HERE / "locales" / f"{code}.lang").write_text(text, encoding="utf-8")
print(len(rows))
