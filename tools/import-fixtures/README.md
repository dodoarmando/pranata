# Spreadsheets for the import tests

`build.py` writes `prodeskel.xls` and `prodeskel-numbers.xls` into
`apps/api/tests/fixtures/import`. Each Family in them is a case of its own, with
a comment that says what is wrong with it. Everyone is invented; every NIK and
family card number starts with `99`. Never put a real export here.

The result is committed and no CI job runs the script. Run it after changing a
case, from the root of the repository:

```sh
python3 -m venv /tmp/import-fixtures
/tmp/import-fixtures/bin/pip install xlwt==1.3.0
/tmp/import-fixtures/bin/python tools/import-fixtures/build.py
```

The same rows always give the same bytes, so `git status` shows whether a file
changed.
