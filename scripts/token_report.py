#!/usr/bin/env python3
"""Tokens per step, by model, from every project's journal on this Mac (docs/issues.md 163).

Reads each project's journal.db read-only and prints, for each model: steps, and the average and largest input,
output and thinking tokens per step. Steps run before November 27, 2026 have only a total, so they are counted
under "total only". Nothing is written, and nothing leaves this Mac.

Usage: python3 -I scripts/token_report.py [data folder]
"""
import json
import os
import sqlite3
import sys
from collections import defaultdict

DATA = sys.argv[1] if len(sys.argv) > 1 else os.path.expanduser("~/Library/Application Support/app.sproutcrew.mac")
METERS = {"tokens": "total", "tokens_in": "input", "tokens_out": "output", "tokens_thinking": "thinking"}


def steps_of(db):
    con = sqlite3.connect(f"file:{db}?mode=ro", uri=True)
    try:
        rows = con.execute("select kind, payload from events order by id").fetchall()
    finally:
        con.close()
    steps = defaultdict(dict)
    for kind, payload in rows:
        try:
            p = json.loads(payload)
        except ValueError:
            continue
        if kind == "usage" and p.get("meter") in METERS and p.get("value") is not None:
            s = steps[p.get("step")]
            s[METERS[p["meter"]]] = p["value"]
            s.setdefault("model", p.get("detail"))
        elif kind == "worker.timing":
            steps[p.get("task")]["model"] = p.get("model")
        elif kind == "worker.failed":
            steps[p.get("task")]["failed"] = True
    return steps


def main():
    root = os.path.join(DATA, "projects")
    by_model = defaultdict(list)
    for name in sorted(os.listdir(root)):
        db = os.path.join(root, name, "journal.db")
        if os.path.exists(db):
            for step, s in steps_of(db).items():
                if step != "plan" and s.get("model") and len(s) > 1:
                    by_model[s["model"]].append(s)
    print(f"{'model':36} {'steps':>5} {'failed':>6} {'total only':>10}  {'input avg/max':>17}  {'output avg/max':>15}  {'thinking avg/max':>16}")
    for model, ss in sorted(by_model.items()):
        def avg_max(key):
            v = [s[key] for s in ss if key in s]
            return f"{int(sum(v) / len(v)):,}/{int(max(v)):,}" if v else "-"
        only = sum(1 for s in ss if "total" in s and "output" not in s)
        failed = sum(1 for s in ss if s.get("failed"))
        print(f"{model[:36]:36} {len(ss):5} {failed:6} {only:10}  {avg_max('input'):>17}  {avg_max('output'):>15}  {avg_max('thinking'):>16}")


if __name__ == "__main__":
    main()
