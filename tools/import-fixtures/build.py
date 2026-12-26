"""Writes the spreadsheets that the import tests read. Everyone is invented:
every NIK and family card number starts with 99, which no province has.

See README.md for how to run it.
"""

from pathlib import Path

import xlwt

FIXTURES = (
    Path(__file__).resolve().parents[2]
    / "apps"
    / "api"
    / "tests"
    / "fixtures"
    / "import"
)

COLUMNS = [
    "RW",
    "RT",
    "Dusun",
    "Alamat",
    "Kode Keluarga",
    "Nama Kepala Keluarga",
    "No.",
    "NIK",
    "Nama Anggota Keluarga",
    "Jenis Kelamin",
    "Hubungan",
    "Tempat Lahir",
    "Tanggal Lahir",
    "Usia",
    "Status",
    "Agama",
    "GDarah",
    "Kewarganegaraan",
    "Etnis / Suku",
    "Pendidikan",
    "Pekerjaan",
]

# A cell in which a formula failed.
ERROR = object()

MALE = "Laki-Laki"
FEMALE = "Perempuan"


def card(serial):
    return f"999999010120{serial:04}"


def nik(born, sex, serial):
    """The NIK that fits a birth date written dd/mm/yyyy."""
    day, month, year = born.split("/")
    return f"999999{int(day) + (40 if sex == FEMALE else 0):02}{month}{year[2:]}{serial:04}"


def person(name, sex, relationship, born, serial, **other):
    """One row. `other` replaces what the case gets wrong."""
    child = relationship.startswith("Anak")
    row = {
        "NIK": nik(born, sex, serial),
        "Nama Anggota Keluarga": name,
        "Jenis Kelamin": sex,
        "Hubungan": relationship,
        "Tempat Lahir": "PEKANBARU",
        "Tanggal Lahir": born,
        # Prodeskel counts it once and lets it go stale; nobody may read it.
        "Usia": 3,
        "Status": "Belum Kawin" if child else "Kawin",
        "Agama": "Islam",
        "GDarah": "O",
        "Kewarganegaraan": "Warga Negara Indonesia",
        "Etnis / Suku": "MELAYU",
        "Pendidikan": "Sedang SD/sederajat" if child else "Tamat SLTA/sederajat",
        "Pekerjaan": "Pelajar" if child else "Petani",
    }
    return row | other


def family(rw, rt, hamlet, number, *people, address="JL. MELATI 7"):
    """The rows of one Family, all at one place."""
    heads = [p for p in people if p["Hubungan"] == "Kepala Keluarga"]
    return [
        {
            "RW": rw,
            "RT": rt,
            "Dusun": hamlet,
            "Alamat": address,
            "Kode Keluarga": number,
            "Nama Kepala Keluarga": (heads or people)[0]["Nama Anggota Keluarga"],
            "No.": place,
        }
        | member
        for place, member in enumerate(people, 1)
    ]


# A: nothing is wrong. The tests also type this Family by hand.
CASE_A = family(
    1,
    3,
    "MAWAR",
    card(1),
    person("SUTRISNO", MALE, "Kepala Keluarga", "12/03/1980", 1),
    person("WAGIYEM", FEMALE, "Istri", "15/07/1983", 2, Pekerjaan="Ibu Rumah Tangga"),
    person("BUDI SANTOSO", MALE, "Anak Kandung", "04/09/2010", 3),
    person("RINA LESTARI", FEMALE, "Anak Tiri", "21/01/2013", 4),
)

CASES = [
    *CASE_A,
    # B: a NIK of 12 digits and one of 18.
    *family(
        1,
        3,
        "Dsn. Mawar",
        card(2),
        person("PONIMAN", MALE, "Kepala Keluarga", "02/05/1975", 5),
        person("SUMINAH", FEMALE, "Istri", "11/11/1978", 6, NIK="999999511178"),
        person("AGUS", MALE, "Anak Kandung", "30/06/2008", 7, NIK="999999300608000712"),
    ),
    # C and D: the same NIK in both.
    *family(
        1,
        1,
        "mawar",
        card(3),
        person("SLAMET", MALE, "Kepala Keluarga", "17/08/1970", 8),
        person("TUGIYEM", FEMALE, "Istri", "09/02/1972", 9),
    ),
    *family(
        1,
        1,
        "mawar",
        card(4),
        person("SLAMET RIYADI", MALE, "Kepala Keluarga", "17/08/1970", 8),
        person("KARTINI", FEMALE, "Istri", "21/04/1974", 10),
    ),
    # E: the wife's NIK is the number of the card.
    *family(
        1,
        1,
        "MAWAR",
        card(5),
        person("JUMADI", MALE, "Kepala Keluarga", "05/12/1965", 11),
        person("SRI WAHYUNI", FEMALE, "Istri", "08/03/1969", 12, NIK=card(5)),
    ),
    # F: a card number of 15 digits.
    *family(
        1,
        2,
        "MAWAR",
        card(6)[:15],
        person("HARTONO", MALE, "Kepala Keluarga", "23/10/1982", 13),
        person("YULIANA", FEMALE, "Istri", "14/02/1985", 14),
        person("DEWI", FEMALE, "Anak Kandung", "27/07/2012", 15),
    ),
    # G: nobody is the head.
    *family(
        1,
        2,
        "MAWAR",
        card(7),
        person("NURHAYATI", FEMALE, "Istri", "19/09/1977", 16),
        person("ILHAM", MALE, "Anak Kandung", "03/03/2005", 17),
    ),
    # H: two heads under one card number.
    *family(
        1,
        2,
        "MAWAR",
        card(8),
        person("BAMBANG", MALE, "Kepala Keluarga", "26/01/1960", 18),
        person("JOKO", MALE, "Kepala Keluarga", "13/06/1988", 19),
    ),
    # I: there is no RT 9.
    *family(
        1,
        9,
        "MAWAR",
        card(9),
        person("RUSLAN", MALE, "Kepala Keluarga", "07/07/1977", 20),
    ),
    # J: his birth date is one day off his NIK, and her sex is not the NIK's.
    *family(
        2,
        1,
        "MELATI",
        card(10),
        person(
            "ZAINAL",
            MALE,
            "Kepala Keluarga",
            "18/05/1979",
            21,
            **{"Tanggal Lahir": "19/05/1979"},
        ),
        person("MARLINA", MALE, "Istri", "22/12/1981", 22, **{"Jenis Kelamin": FEMALE}),
    ),
    # K: a birth date that no calendar has, and one that lies ahead.
    *family(
        2,
        1,
        "MELATI",
        card(11),
        person("SYAFRUDIN", MALE, "Kepala Keluarga", "01/10/1973", 23),
        person(
            "ROSMAWATI",
            FEMALE,
            "Istri",
            "28/02/1980",
            24,
            **{"Tanggal Lahir": "31/02/1980"},
        ),
        person("FITRI", FEMALE, "Anak Kandung", "06/08/2099", 25),
    ),
    # L: the Hamlet is not the one the RW lies in.
    *family(
        1,
        1,
        "Melati",
        card(12),
        person("DARMAWAN", MALE, "Kepala Keluarga", "10/04/1984", 26),
        person("LASMI", FEMALE, "Istri", "16/06/1986", 27),
    ),
    # M: words with a meaning of their own, and one that nobody knows.
    *family(
        2,
        1,
        "MELATI",
        card(13),
        person(
            "SUMARNI",
            FEMALE,
            "Kepala Keluarga",
            "24/11/1968",
            28,
            Status="Janda/Duda",
            Pekerjaan="Pawang Hujan",
        ),
        person(
            "ANDIKA",
            MALE,
            "Anak Kandung",
            "12/12/2011",
            29,
            Pendidikan="Sedang SLTP/sederajat",
        ),
    ),
    # N: a relationship that nobody knows.
    *family(
        2,
        1,
        "MELATI",
        card(14),
        person("MULYADI", MALE, "Kepala Keluarga", "29/03/1971", 30),
        person("WAHYU", MALE, "Sepupu Jauh", "25/05/1995", 31),
    ),
    # O: one card number at two RTs.
    *family(
        1,
        1,
        "MAWAR",
        card(15),
        person("TARNO", MALE, "Kepala Keluarga", "20/02/1976", 32),
    ),
    *family(
        1,
        2,
        "MAWAR",
        card(15),
        person("PARTINI", FEMALE, "Istri", "01/09/1980", 33),
    ),
]


# What prodeskel.xls does not have: people who stand in the file twice, and
# rows that are not as they should be.
YUSUF = nik("08/08/1996", MALE, 103)
TWICE = [
    person("HERMAN", MALE, "Kepala Keluarga", "06/01/1972", 105),
    person("ERNAWATI", FEMALE, "Istri", "13/05/1975", 106),
]
DULLAH = person("DULLAH", MALE, "Kepala Keluarga", "30/11/1958", 107, NIK="")
KEPT = person("RAHMAT", MALE, "Anak Kandung", "17/04/2007", 109)
REPEATS = [
    # P: a son who heads a Family of his own is still on his parents' card.
    *family(
        1,
        1,
        "MAWAR",
        card(21),
        person("HASAN", MALE, "Kepala Keluarga", "02/02/1968", 101),
        person("ROHANI", FEMALE, "Istri", "03/06/1970", 102),
        person("YUSUF", MALE, "Anak Kandung", "08/08/1996", 103, NIK=YUSUF),
    ),
    *family(
        1,
        2,
        "MAWAR",
        card(22),
        person("YUSUF", MALE, "Kepala Keluarga", "08/08/1996", 103, NIK=YUSUF),
        person("LINDA", FEMALE, "Istri", "19/03/1998", 104),
    ),
    # Q: one Family under two card numbers.
    *family(1, 3, "MAWAR", card(23), *TWICE),
    *family(1, 3, "MAWAR", card(24), *TWICE),
    # R: one Family twice without any number, once before S and once after it.
    *family(2, 1, "MELATI", "", DULLAH),
    # S: the child's row stands there twice.
    *family(
        1,
        1,
        "MAWAR",
        card(25),
        person("SOFYAN", MALE, "Kepala Keluarga", "11/09/1974", 108),
        KEPT,
        KEPT,
    ),
    *family(2, 1, "MELATI", "", DULLAH),
    # T: no birth date, and a cell that holds an error.
    None,
    *family(
        1,
        2,
        "MAWAR",
        card(26),
        person(
            "NURDIN",
            MALE,
            "Kepala Keluarga",
            "05/05/1966",
            110,
            **{"Tanggal Lahir": ""},
        ),
        person("ASMAWATI", FEMALE, "Istri", "09/10/1969", 111, Pekerjaan=ERROR),
    ),
    None,
    None,
    # Someone added the rows up.
    {"RW": "JUMLAH", "Kode Keluarga": 8, "NIK": 17},
]


def prodeskel(name, rows, nik_as_number=False):
    """The way Prodeskel writes its list of family members. `None` is a row
    without anything in it."""
    book = xlwt.Workbook(encoding="utf-8")
    sheet = book.add_sheet("Worksheet")
    for column, title in enumerate(COLUMNS):
        sheet.write(0, column, title)
    for line, row in enumerate(rows, 1):
        for column, title in enumerate(COLUMNS):
            value = (row or {}).get(title, "")
            if value is ERROR:
                sheet.row(line).set_cell_error(column, "#DIV/0!")
                continue
            if title == "NIK" and nik_as_number:
                value = int(value)
            elif title in ("NIK", "Kode Keluarga") and isinstance(value, str):
                value = value and f"_{value}"
            if value != "":
                sheet.write(line, column, value)
    book.save(str(FIXTURES / name))


def shared_text(name):
    """A small file whose cells all share one long text. It asks for 670 MB when
    every cell gets a copy of its own."""
    book = xlwt.Workbook(encoding="utf-8")
    sheet = book.add_sheet("Worksheet")
    for column, title in enumerate(COLUMNS):
        sheet.write(0, column, title)
        for line in range(1, 1001):
            sheet.write(line, column, "A" * 32_000)
    book.save(str(FIXTURES / name))


if __name__ == "__main__":
    prodeskel("prodeskel.xls", CASES)
    prodeskel("prodeskel-numbers.xls", CASE_A, nik_as_number=True)
    prodeskel("prodeskel-repeats.xls", REPEATS)
    shared_text("prodeskel-shared-text.xls")
