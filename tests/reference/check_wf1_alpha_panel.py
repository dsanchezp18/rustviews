"""Validate official alpha/text import and text-ID panel against source XLS.

Requires xlrd for legacy Excel; no EViews or licensed software required.
Files from the official Workfiles.zip tutorial archive, not redistributed.
"""
import csv
import datetime as dt
import hashlib
import math
from pathlib import Path
import subprocess
import sys
import tempfile
import xlrd

HASHES = {
    "Data_c.wf1": "b8a0ed73ea5e1f06ebd29b7d1407cb6668198859f6d26c27fccb27bcc3e4e745",
    "Results_b.wf1": "c4b12762865b8bd7f47627848129822563c444788b9e68a8ba298c41fa7abf07",
    "Panel.xls": "d9ffed6d36ad327753c66bde0dee8604d6132add44cf699f6a90b2088a14e827",
    "Cross_Section.xls": "5a1cf3affe0f669d4f1d0d780b4bfc9f4a5d7eeda8024149fa09a5386cf2695b",
}


def equal(a, b):
    assert math.isclose(float(a), float(b), rel_tol=1e-11, abs_tol=1e-11), (a, b)


def main():
    if len(sys.argv) != 3:
        raise SystemExit("usage: python tests/reference/check_wf1_alpha_panel.py RUSTVIEWS_BINARY FIXTURE_DIRECTORY")
    exe, root = map(lambda p: Path(p).resolve(), sys.argv[1:])
    for name, digest in HASHES.items():
        assert hashlib.sha256((root / name).read_bytes()).hexdigest() == digest, name
    with tempfile.TemporaryDirectory() as tmp:
        script = Path(tmp) / "check.prg"
        out = Path(tmp) / "out.csv"

        def run(commands):
            script.write_text(commands + f'\nwfsave(type=csv) "{out.as_posix()}"\n')
            report = subprocess.run([str(exe), "run", str(script)], check=True, capture_output=True, text=True).stdout
            with out.open(newline="") as handle:
                rows = list(csv.DictReader(handle))
            out.unlink()
            return rows, report

        rows, report = run(
            f'wfopen(dataonly,alpha,undated) "{(root / "Data_c.wf1").as_posix()}"\n'
            'pagestruct @date(year,a) country\nseries lag_y=y(-1)\n'
            'equation e.ls(cx=f) y c pop'
        )
        source = xlrd.open_workbook(str(root / "Panel.xls")).sheet_by_index(0)
        assert len(rows) == 36
        for i, row in enumerate(rows):
            a = source.row_values(i + 1)
            assert row["country"] == a[0]
            assert dt.date.fromordinal(int(row["year"]) + 1) == dt.date(int(a[1]), 1, 1)
            assert int(row["rv_period"]) == int(a[1])
            equal(row["y"], a[2])
            equal(row["pop"], a[3])
            assert int(row["rv_unit"]) == i // 6 + 1
            if i % 6 == 0:
                assert row["lag_y"] == "NA"
            else:
                equal(row["lag_y"], source.cell_value(i, 2))

        # Independent within regression from original spreadsheet values.
        xs, ys = [], []
        for start in range(1, 37, 6):
            x = [source.cell_value(i, 3) for i in range(start, start + 6)]
            y = [source.cell_value(i, 2) for i in range(start, start + 6)]
            xs.extend(v - sum(x)/6 for v in x)
            ys.extend(v - sum(y)/6 for v in y)
        xx = sum(x*x for x in xs)
        beta = sum(x*y for x,y in zip(xs,ys))/xx
        se = math.sqrt(sum((y-beta*x)**2 for x,y in zip(xs,ys))/29/xx)
        estimate = next(line.split(",") for line in report.splitlines() if line.startswith("pop,"))
        equal(estimate[1], beta)
        equal(estimate[2], se)

        rows, _ = run(f'wfopen(dataonly,alpha,page=1) "{(root / "Results_b.wf1").as_posix()}"')
        states = xlrd.open_workbook(str(root / "Cross_Section.xls")).sheet_by_index(0)
        assert len(rows) == 50
        for i, row in enumerate(rows):
            a = states.row_values(i + 3)
            assert row["state"] == a[0], (i,row["state"],a[0])
            for name, value in zip(("population","area","gdp"), a[1:]):
                equal(row[name], value)
        print("344 source cells matched (including converted dates), alpha panel lags and FE coefficient/SE verified")


if __name__ == "__main__":
    main()
