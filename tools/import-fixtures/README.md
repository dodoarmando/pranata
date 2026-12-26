# Spreadsheets for the import tests

`build.py` writes these into `apps/api/tests/fixtures/import`:

| File | What it holds |
|---|---|
| `prodeskel.xls` | cases A to O: 15 Families, of which 10 are ready and 5 refused |
| `prodeskel-numbers.xls` | case A with every NIK stored as a number |
| `prodeskel-repeats.xls` | cases P to T, people and Families who stand there twice, blank rows and a line of totals: 9 Families, of which 2 are ready and 7 refused |
| `prodeskel-shared-text.xls` | a small file that asks for more memory than its reader has |
| `opensid.xlsx` | OpenSID's sheet: 2 Families, one coded in numbers and one in labels, two people who have died, and a row of `###` with more below it |
| `siak.xls` | SIAK's list: 2 Families, one person who has died, and the columns about officers |

Each case has a comment that says what is wrong with it. Everyone is invented;
every NIK and family card number starts with `99`. Never put a real export here.

The tests of the import screen count the Families of `prodeskel.xls`, so a new
case goes into another file.

The result is committed and no CI job runs the script. Run it after changing a
case, from the root of the repository:

```sh
python3 -m venv /tmp/import-fixtures
/tmp/import-fixtures/bin/pip install openpyxl==3.1.5 xlwt==1.3.0
/tmp/import-fixtures/bin/python tools/import-fixtures/build.py
```

The same rows always give the same bytes, so `git status` shows whether a file
changed.
