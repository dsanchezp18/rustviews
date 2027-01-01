"""Optional regression checks using six public Yale Fair Model archives.

Download/extract the WF1 files as documented in README. The SHA-256 checks
identify the exact tested versions; numeric spot checks are regression checks
against the source workfiles, not independent econometric parity evidence.
"""
import hashlib
from pathlib import Path
import sys
import tempfile

from check_wf1_public_examples import equal, load

# (local filename stem, SHA-256, row count, numeric series count, last period)
CASES = [
    ("fair-fmev961", "d0c14d1434dd1239d18f1172b38cc550849cd5d52760c3b6b3514aad22845e4e", 204, 418, "2002q4"),
    ("fair-fmev041", "5aeb33b86d6ab6cab7212e3b70e4950bd1a7a0cbafe44280ac1f02dbda2b55f3", 224, 580, "2007q4"),
    ("fair-fmev081", "cec6b985d0107ceb10186a1b3427f5e5319e62233bdd0df9b7660ec553eb6f49", 236, 583, "2010q4"),
    ("fair-fmev121", "7a582d96651af5ecfdb46d9a45606b5a9297b05a3597cee4633ebea8367add99", 284, 640, "2022q4"),
    ("fair-fmev161", "6eadf929cdf6ec2f982fd45c36b1a95f384d1da483f0c9363808a0b154c3d262", 284, 640, "2022q4"),
    ("fair-us-2026", "6546a354816452548212b97619b8303b0fdf3fa863c127278e1229b558e4651e", 312, 293, "2029q4"),
]


def main():
    if len(sys.argv) != 3:
        raise SystemExit("usage: python tests/reference/check_wf1_fair_model.py RUSTVIEWS_BINARY FIXTURE_DIRECTORY")
    exe, root = map(lambda p: Path(p).resolve(), sys.argv[1:])
    with tempfile.TemporaryDirectory() as tmp:
        for name, digest, n, k, last in CASES:
            source = root / (name + ".wf1")
            assert hashlib.sha256(source.read_bytes()).hexdigest() == digest, name
            rows = load(exe, source, Path(tmp) / (name + ".csv"))
            assert len(rows) == n and len(rows[0]) == k + 1, name
            assert rows[0]["obs"] == "1952q1" and rows[-1]["obs"] == last, name
            if name == "fair-us-2026":
                # PIM has a nonzero second pointer following the data offset.
                equal(rows[0]["pim"], "0.20053475936")
                equal(rows[4]["pim"], "0.18831942789")
                equal(rows[-1]["pim"], "1.2822417854")
            print(f"{name}: {n} observations, {k} series, 1952q1–{last}")


if __name__ == "__main__":
    main()
