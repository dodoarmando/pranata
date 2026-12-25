# Region code dataset

`region-codes.csv.gz` holds every village and kelurahan in Indonesia with the
names of its district, regency and province. Columns, in order:
`code,village,district,regency,province`. `code` is the dotted 10-digit village
code (`PP.KK.CC.VVVV`). Names are as published, so regencies keep their
`Kabupaten` or `Kota` prefix. The file has 83,762 data rows plus the header;
the `bundled_dataset_is_well_formed` test pins that count, so change both
together.

## Source

- Repository: <https://github.com/cahyadsn/wilayah>
- File: `db/wilayah.sql`
- Commit: `c2eff0881e3c75b8822f8c84ea9d23affc11aadb` (2026-11-10)
- SHA-256 of that file: `c4c3396d9380d4edee072af1d9dff83573b574d7cd00a6562cf82e200e954031`
- Retrieved: 2026-11-24
- Regulation: Kepmendagri No. 300.2.2-2430 Tahun 2025, titled "Perubahan atas
  Keputusan Menteri Dalam Negeri Nomor 300.2.2-2138 Tahun 2025", amends
  No. 300.2.2-2138 Tahun 2025. The repository README states that
  `db/wilayah.sql` follows 2430. The comment header of the SQL file names 2138,
  which is not stale: it names the base decree that 2430 amends, not the
  amendment.

## Verification

The bundled row count (83,762) was compared on 2026-12-01 with the national
totals under Kepmendagri No. 300.2.2-2430 Tahun 2025 (status 23 June 2025):
8,496 kelurahan plus 75,266 desa is 83,762. The two figures agree.

The totals are confirmed by the decree's own attachment, read on 2026-12-23
from the copy of Kepmendagri No. 300.2.2-2430 Tahun 2025 (dated 23 June 2025)
on the BPK regulation database:
<https://peraturan.bpk.go.id/Download/384720/Kepmendagri%20Nomor%20300.2.2-2430%20Tahun%202025.pdf>
(SHA-256 `b5ea05544536335ee567a2a7b871a9c4325c1ba437a200d7698b6faff7a2ba1e`).
Its recap per province (page 6 of the file, a scan, read by eye) totals 416
kabupaten, 98 kota, 7,285 kecamatan, 8,496 kelurahan and 75,266 desa. The
amendment changes entries for Aceh and Sumatera Utara only.

The attachment of the amended decree, No. 300.2.2-2138 Tahun 2025,
<https://peraturan.bpk.go.id/Download/384753/Lampiran-Kepmen%20300.2.2-2138%20Tahun%202025.pdf>
(SHA-256 `ac13b5a57358fcec0503429bb06b2d6b4e5572f65fd0162979b87a79863b1de6`),
gives the same totals (page 2 of the file). On the same day, the kelurahan and
desa counts of each of the 38 provinces in that table matched this dataset,
where a village number that starts with 1 is a kelurahan.

The data.go.id recap ("Data rekapitulasi kode, data wilayah administrasi
pemerintahan per provinsi") was not read: the host that serves its file,
`api-e-database.kemendagri.go.id`, did not resolve on 2026-12-23.

## Licence

MIT, Copyright (c) 2017-2025 Cahya DSN. MIT is compatible with this project's
AGPL-3.0-or-later licence. The MIT notice must travel with copies of the data:

> Copyright (c) 2017-2025 Cahya DSN
>
> Permission is hereby granted, free of charge, to any person obtaining a copy
> of this software and associated documentation files (the "Software"), to deal
> in the Software without restriction, including without limitation the rights
> to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
> copies of the Software, and to permit persons to whom the Software is
> furnished to do so, subject to the following conditions:
>
> The above copyright notice and this permission notice shall be included in
> all copies or substantial portions of the Software.
>
> THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
> IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
> FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
> AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
> LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
> OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
> SOFTWARE.

Attribution: region data by Cahya DSN (cahyadsn/wilayah), derived from the
Kepmendagri code lists.

The other candidate, yonatanl/KODE-WILAYAH-KEPMENDAGRI-2025, was not used: its
last update predates the 2430 regulation and its licence is CC BY 4.0.

## Regenerating

```sh
curl -fL -o /tmp/wilayah.sql \
  https://raw.githubusercontent.com/cahyadsn/wilayah/c2eff0881e3c75b8822f8c84ea9d23affc11aadb/db/wilayah.sql
python3 -I tools/region-codes/build.py /tmp/wilayah.sql apps/api/data/region-codes.csv.gz
```

`tools/region-codes/build.py` keeps only 4-segment village codes, joins the
parent names, sorts by code and writes a deterministic gzip (mtime 0).

# Occupation list

`occupations.csv` holds the occupations of the family card with Dukcapil's
numbers, 1 to 99. Columns: `code,label`. The labels are spelled as printed,
including *Pertenakan*, *Penterjemah* and *Atlit*; a line break inside a label
and the blank after `Lainnya,` are dropped.

## Source

- Form F-1.01 of Permendagri 109/2019, page 2 of the file, number 31
  *Jenis Pekerjaan*.
- Copy of the Dinas Kependudukan dan Pencatatan Sipil of Kota Bandar Lampung:
  <https://disdukcapil.bandarlampungkota.go.id/uploads/media/52eb5db89d9fd4eeae8de9c835e2b286.pdf>
- SHA-256 of that file:
  `e47dce3e411a6ebcee40dd4aa9e5daa2e56f7a75b7e1a7c2c591ce7e20e926b5`
- Retrieved: 2026-12-25, through a scraping service that returned the file.

## Verification

Compared on 2026-12-25 with the page. Every number stands once. The text layer
of the PDF (`pdftotext -layout`) holds each number beside its label, except 6,
53, 54 and 55, which wrap onto a second line and were read on the page.
