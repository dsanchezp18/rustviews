"""Optional real-file interoperability check; no test data is redistributed.

Supply the hexView data4-1.wf1 and gretl data4-1.gdt described in README.
Run from the repo root after cargo build --release. Requires NumPy.
"""
import csv
import io
from pathlib import Path
import subprocess
import sys
import tempfile
import xml.etree.ElementTree as ET

import numpy as np


def main():
    if len(sys.argv) != 3:
        raise SystemExit("usage: python tests/reference/check_legacy_wf1.py DATA.WF1 REFERENCE.GDT")
    workfile, reference = map(lambda p: Path(p).resolve(), sys.argv[1:])
    binary = Path("target/release/rustviews.exe" if sys.platform == "win32"
                  else "target/release/rustviews").resolve()
    root = ET.parse(reference).getroot()
    names = [v.attrib["name"] for v in root.find("variables")]
    expected = np.array([[float(v) for v in obs.text.split()]
                         for obs in root.find("observations")])
    with tempfile.TemporaryDirectory() as folder:
        program = Path(folder) / "check.prg"
        program.write_text(f'wfopen "{workfile.as_posix()}"\n'
                           'equation eq.ls price c sqft baths bedrms\n', encoding="utf-8")
        result = subprocess.run([str(binary), "run", str(program)],
                                check=True, capture_output=True, text=True)
    report, raw = result.stdout.split("\n\n", 1)
    rows = list(csv.DictReader(io.StringIO(raw)))
    actual = np.array([[float(row[k]) for k in names] for row in rows])
    np.testing.assert_array_equal(actual, expected)
    assert len(rows) == len(expected) and all(r["resid"] == "NA" for r in rows)
    predictors = ["sqft", "baths", "bedrms"]
    X = np.column_stack([np.ones(len(expected))] +
                        [expected[:, names.index(k)] for k in predictors])
    y = expected[:, names.index("price")]
    beta = np.linalg.lstsq(X, y, rcond=None)[0]
    actual_beta = [float(line.split(",")[1]) for line in report.splitlines()[3:7]]
    np.testing.assert_allclose(actual_beta, beta, rtol=1e-12, atol=1e-10)
    print(f"{expected.size}/{expected.size} data values, {len(rows)} missing residuals, "
          f"and {len(beta)} OLS coefficients matched")


if __name__ == "__main__":
    main()
