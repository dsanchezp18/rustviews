"""Optional real-file validation using public research/teaching workfiles.

Provide the two research workfiles and source data, plus two teaching WF1 files
named as in README. No reference dataset is redistributed. Python stdlib only.
"""
import csv
import datetime as dt
import math
from pathlib import Path
import subprocess
import sys
import tempfile
import xml.etree.ElementTree as ET
import zipfile


def load(exe, source, destination):
    with tempfile.TemporaryDirectory() as tmp:
        script = Path(tmp) / "test.prg"
        script.write_text(
            f'wfopen(dataonly) "{source.resolve().as_posix()}"\n'
            f'wfsave(type=csv) "{destination.resolve().as_posix()}"\n',
            encoding="utf-8",
        )
        subprocess.run([str(exe), "run", str(script)], check=True, capture_output=True)
        with destination.open(newline="", encoding="utf-8") as handle:
            return list(csv.DictReader(handle))


def equal(got, expected):
    if expected == "NA":
        assert got == "NA"
    else:
        assert math.isclose(float(got), float(expected), rel_tol=1e-13, abs_tol=1e-13), (got, expected)


def workbook_rows(path):
    ns = {"x": "http://schemas.openxmlformats.org/spreadsheetml/2006/main"}
    with zipfile.ZipFile(path) as z:
        strings = ET.fromstring(z.read("xl/sharedStrings.xml"))
        names = [i.find("x:t", ns).text for i in strings]
        data = ET.fromstring(z.read("xl/worksheets/sheet1.xml")).find("x:sheetData", ns)
        return [dict(zip(names, [c.find("x:v", ns).text for c in row])) for row in list(data)[1:]]


def main():
    if len(sys.argv) != 3:
        raise SystemExit("usage: python tests/reference/check_wf1_public_examples.py RUSTVIEWS_BINARY FIXTURE_DIRECTORY")
    exe, root = map(lambda p: Path(p).resolve(), sys.argv[1:])
    with tempfile.TemporaryDirectory() as tmp:
        def imported(name):
            return load(exe, root / (name + ".wf1"), Path(tmp) / (name + ".csv"))

        rba = imported("rba-nairu")
        with (root / "rba-nairu-reference.csv").open(newline="", encoding="utf-8-sig") as handle:
            ref = list(csv.DictReader(handle))
        by_period = {}
        for row in ref:
            date = dt.datetime.strptime(row["Date"], "%d/%m/%Y")
            by_period[f"{date.year}q{(date.month - 1) // 3 + 1}"] = row
        assert len(rba) == 244 and len(ref) == 254
        for row in rba:
            source = by_period[row["obs"]]
            for col in ("inf", "ulc", "pm", "u", "infx", "oil"):
                equal(row[col], source[col])
        print("RBA: 1,464 matched source cells, including missing values; 244 matching quarterly dates")

        green = imported("green-innovation")
        references = {row["year"]: row for row in workbook_rows(root / "green-innovation-reference.xlsx")}
        assert len(green) == len(references) == 26
        for row in green:
            source = references[row["obs"]]
            for col in ("gi", "cpu", "epu", "gpr", "eui"):
                equal(row[col], source[col])
        print("Green innovation: 130 matched source cells; 26 matching annual dates")

        coffee = imported("coffee")
        assert len(coffee) == 53 and coffee[0]["obs"] == "1942" and coffee[-1]["obs"] == "1994"
        assert {"cons", "pcinc", "price", "year"}.issubset(coffee[0])
        drinking = imported("drkdr")
        assert len(drinking) == 336 and drinking[0]["obs"] == "1" and drinking[-1]["obs"] == "336"
        assert {"state", "year", "drkage", "resid"}.issubset(drinking[0])
        print("Voteview teaching files: 53 and 336 rows imported; expected series and labels")


if __name__ == "__main__":
    main()
