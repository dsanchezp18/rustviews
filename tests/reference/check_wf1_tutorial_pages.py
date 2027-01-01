"""Optional checks of physical pages in EViews' official Workfiles.zip."""
import csv
import datetime as dt
import hashlib
from pathlib import Path
import subprocess
import sys
import tempfile

CASES = {
    "Data_c.wf1": ("b8a0ed73ea5e1f06ebd29b7d1407cb6668198859f6d26c27fccb27bcc3e4e745", [(36, 4, "1", "36", True)]),
    "Results_a.wf1": ("3a1c7cd2fdcba3a72a6c4bbe09c93a624e87ec5370a5534cdbe22c02c49aa3b0", [
        (756, 1, "1950m1", "2012m12", False), (50, 1, "1", "50", False), (25200, 3, "1", "25200", False)]),
    "Results_b.wf1": ("c4b12762865b8bd7f47627848129822563c444788b9e68a8ba298c41fa7abf07", [
        (50, 4, "1", "50", False), (129, 6, "1980q1", "2012q1", False), (36, 4, "1", "36", True), (36, 29, "2004q1", "2012q4", False)]),
    "Results_c.wf1": ("a51909862297a61188e4f4010fa5b05b6320a8173de5139a1553e2d18c03451c", [
        (36, 4, "1", "36", True), (6, 2, "1995", "2000", False), (6, 1, "1", "6", False),
        (396, 1, "1980m1", "2012m12", False), (129, 6, "1980q1", "2012q1", False),
        (50, 4, "1", "50", False), (36, 4, "1", "36", True)]),
}


def main():
    if len(sys.argv) != 3:
        raise SystemExit("usage: python tests/reference/check_wf1_tutorial_pages.py RUSTVIEWS_BINARY FIXTURE_DIRECTORY")
    exe, root = map(lambda p: Path(p).resolve(), sys.argv[1:])
    with tempfile.TemporaryDirectory() as tmp:
        script = Path(tmp) / "check.prg"
        out = Path(tmp) / "out.csv"
        for name, (digest, pages) in CASES.items():
            source = root / name
            assert hashlib.sha256(source.read_bytes()).hexdigest() == digest
            for i, (n, k, first, last, undated) in enumerate(pages, 1):
                option = "dataonly,undated" if undated else "dataonly"
                script.write_text(f'wfopen({option},page={i}) "{source.as_posix()}"\nwfsave(type=csv) "{out.as_posix()}"\n')
                subprocess.run([str(exe), "run", str(script)], check=True, capture_output=True)
                with out.open(newline="") as handle:
                    rows = list(csv.DictReader(handle))
                assert len(rows) == n and len(rows[0]) == k + 1, (name, i)
                assert rows[0]["obs"] == first and rows[-1]["obs"] == last, (name, i)
                out.unlink()
            script.write_text(f'wfopen(dataonly,page={len(pages)+1}) "{source.as_posix()}"\n')
            assert subprocess.run([str(exe), "run", str(script)], capture_output=True).returncode != 0
            if len(pages) > 1:
                script.write_text(f'wfopen "{source.as_posix()}"\n')
                result = subprocess.run([str(exe), "run", str(script)], capture_output=True)
                assert result.returncode != 0 and b"pages" in result.stderr
            print(f"{name}: {len(pages)} pages verified")
        # Official synthetic balanced panel: 100 units, 252 quarterly rows.
        source = root / "Results_a.wf1"
        script.write_text(
            f'wfopen(dataonly,panel,page=3) "{source.as_posix()}"\n'
            'series lag_period=rv_period(-1)\n'
            'series lead_period=rv_period(1)\n'
            'series perioddiff=d(rv_period)\n'
            f'wfsave(type=csv) "{out.as_posix()}"\n'
        )
        subprocess.run([str(exe), "run", str(script)], check=True, capture_output=True)
        with out.open(newline="") as handle:
            rows = list(csv.DictReader(handle))
        assert len(rows) == 25200
        for i, row in enumerate(rows):
            unit, quarter = divmod(i, 252)
            start = dt.date.fromordinal(int(row["dateid"]) + 1)
            expected = start.year * 4 + (start.month - 1) // 3
            assert start.day == 1 and start.month in (1, 4, 7, 10)
            assert int(row["crossid"]) == unit + 1
            assert int(row["rv_period"]) == 7800 + quarter == expected
            assert row["lag_period"] == ("NA" if quarter == 0 else str(expected - 1))
            assert row["lead_period"] == ("NA" if quarter == 251 else str(expected + 1))
            assert row["perioddiff"] == ("NA" if quarter == 0 else "1")
        print("Official panel: 25,200 rows and 75,600 lag/lead/difference checks")



if __name__ == "__main__":
    main()
