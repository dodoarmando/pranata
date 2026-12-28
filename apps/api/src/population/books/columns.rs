//! The columns of the four books, as the annex of Permendagri 47/2016 has them
//! (Appendix A of the spec). A new regulation changes a definition here and not
//! a program (D-86).

use serde::Serialize;

/// One column of a book.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Column {
    /// As the form counts it, which is printed under the headings.
    pub number: u8,
    pub heading: &'static str,
    /// The headings above it, the outermost first. Columns beside each other
    /// share the ones they have in common.
    pub group: &'static [&'static str],
    /// On landscape F4, where the columns of a book fill the 310 mm between the
    /// margins. Narrower paper narrows them all alike.
    pub width_mm: f32,
}

const fn column(
    number: u8,
    width_mm: f32,
    group: &'static [&'static str],
    heading: &'static str,
) -> Column {
    Column {
        number,
        heading,
        group,
        width_mm,
    }
}

const BORN_AT: &[&str] = &["Tempat & tanggal lahir"];

/// The Resident Register (*Buku Induk Penduduk*). Columns 14 and 15 hold a number
/// on one line on A4 too.
pub static B1: [Column; 16] = [
    column(1, 10.0, &[], "Nomor urut"),
    column(2, 29.0, &[], "Nama lengkap/ panggilan"),
    column(3, 13.0, &[], "Jenis kelamin"),
    column(4, 14.0, &[], "Status perka\u{ad}winan"),
    column(5, 24.0, BORN_AT, "Tempat lahir"),
    column(6, 17.0, BORN_AT, "Tanggal lahir"),
    column(7, 18.0, &[], "Agama"),
    column(8, 19.0, &[], "Pendidikan terakhir"),
    column(9, 21.0, &[], "Pekerjaan"),
    column(10, 14.0, &[], "Dapat membaca huruf"),
    column(11, 15.0, &[], "Kewarga\u{ad}negaraan"),
    column(12, 27.0, &[], "Alamat lengkap"),
    column(13, 17.0, &[], "Kedudukan dalam keluarga"),
    column(14, 27.5, &[], "NIK"),
    column(15, 27.5, &[], "Nomor KK"),
    column(16, 17.0, &[], "Ket"),
];

const ADDED: &[&str] = &["Penambahan"];
const TAKEN: &[&str] = &["Pengurangan"];

/// The Mutation Register (*Buku Mutasi Penduduk Desa*).
pub static B2: [Column; 13] = [
    column(1, 11.0, &[], "Nomor urut"),
    column(2, 44.0, &[], "Nama lengkap/ panggilan"),
    column(3, 28.0, BORN_AT, "Tempat"),
    column(4, 17.0, BORN_AT, "Tanggal"),
    column(5, 13.0, &[], "Jenis kelamin"),
    column(6, 16.0, &[], "Kewarga\u{ad}negaraan"),
    column(7, 32.0, ADDED, "Datang dari"),
    column(8, 17.0, ADDED, "Tanggal"),
    column(9, 32.0, TAKEN, "Pindah ke"),
    column(10, 17.0, TAKEN, "Tanggal"),
    column(11, 28.0, TAKEN, "Meninggal"),
    column(12, 17.0, TAKEN, "Tanggal"),
    column(13, 38.0, &[], "Ket"),
];

const OPENING: &str = "Jumlah penduduk awal bulan";
const MORE: &str = "Tambahan bulan ini";
const LESS: &str = "Pengurangan bulan ini";
const CLOSING: &str = "Jml penduduk akhir bulan";

/// The Monthly Recap (*Buku Rekapitulasi Jumlah Penduduk*). The heading of column
/// 32 says "(31+32)" in the annex, whose own instructions say to add 30 and 31.
pub static B3: [Column; 33] = [
    column(1, 8.0, &[], "Nomor urut"),
    column(2, 27.0, &[], "Nama dusun/ lingkungan"),
    column(3, 7.0, &[OPENING, "WNA"], "L"),
    column(4, 7.0, &[OPENING, "WNA"], "P"),
    column(5, 7.0, &[OPENING, "WNI"], "L"),
    column(6, 7.0, &[OPENING, "WNI"], "P"),
    column(7, 7.0, &[OPENING], "Jml KK"),
    column(8, 11.0, &[OPENING], "Jml anggota keluarga"),
    column(9, 9.0, &[OPENING], "Jml jiwa (7+8)"),
    column(10, 6.5, &[MORE, "Lahir", "WNA"], "L"),
    column(11, 6.5, &[MORE, "Lahir", "WNA"], "P"),
    column(12, 6.5, &[MORE, "Lahir", "WNI"], "L"),
    column(13, 6.5, &[MORE, "Lahir", "WNI"], "P"),
    column(14, 6.5, &[MORE, "Datang", "WNA"], "L"),
    column(15, 6.5, &[MORE, "Datang", "WNA"], "P"),
    column(16, 6.5, &[MORE, "Datang", "WNI"], "L"),
    column(17, 6.5, &[MORE, "Datang", "WNI"], "P"),
    column(18, 6.5, &[LESS, "Meninggal", "WNA"], "L"),
    column(19, 6.5, &[LESS, "Meninggal", "WNA"], "P"),
    column(20, 6.5, &[LESS, "Meninggal", "WNI"], "L"),
    column(21, 6.5, &[LESS, "Meninggal", "WNI"], "P"),
    column(22, 6.5, &[LESS, "Pindah", "WNA"], "L"),
    column(23, 6.5, &[LESS, "Pindah", "WNA"], "P"),
    column(24, 6.5, &[LESS, "Pindah", "WNI"], "L"),
    column(25, 6.5, &[LESS, "Pindah", "WNI"], "P"),
    column(26, 7.0, &[CLOSING, "WNA"], "L"),
    column(27, 7.0, &[CLOSING, "WNA"], "P"),
    column(28, 7.0, &[CLOSING, "WNI"], "L"),
    column(29, 7.0, &[CLOSING, "WNI"], "P"),
    column(30, 7.0, &[CLOSING], "Jml KK"),
    column(31, 11.0, &[CLOSING], "Jml anggota keluarga"),
    column(32, 9.0, &[CLOSING], "Jml jiwa (30+31)"),
    column(33, 61.0, &[], "Ket"),
];

const SEX: &[&str] = &["Jenis kelamin"];
const NATIONALITY: &[&str] = &["Kewarganegaraan"];

/// The Temporary Stay Register (*Buku Penduduk Sementara*). Column 5 holds a NIK
/// on one line on A4 too.
pub static B4: [Column; 15] = [
    column(1, 11.0, &[], "Nomor urut"),
    column(2, 33.0, &[], "Nama lengkap"),
    column(3, 7.0, SEX, "L"),
    column(4, 7.0, SEX, "P"),
    column(5, 27.5, &[], "Nomor identitas/ tanda pengenal"),
    column(6, 28.0, &[], "Tempat dan tanggal lahir/ umur"),
    column(7, 22.0, &[], "Pekerjaan"),
    column(8, 19.0, NATIONALITY, "Kebangsaan"),
    column(9, 19.0, NATIONALITY, "Keturunan"),
    column(10, 25.0, &[], "Datang dari"),
    column(11, 26.0, &[], "Maksud dan tujuan kedatangan"),
    column(12, 31.0, &[], "Nama dan alamat yang didatangi"),
    column(13, 17.0, &[], "Datang tanggal"),
    column(14, 17.0, &[], "Pergi tanggal"),
    column(15, 20.5, &[], "Ket"),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_columns_are_numbered_and_fill_the_page() {
        for (book, columns) in [
            ("B.1", &B1[..]),
            ("B.2", &B2[..]),
            ("B.3", &B3[..]),
            ("B.4", &B4[..]),
        ] {
            let last = columns.len().try_into().unwrap();
            assert!(columns.iter().map(|c| c.number).eq(1..=last), "{book}");
            let width: f32 = columns.iter().map(|column| column.width_mm).sum();
            assert!((width - 310.0).abs() < 0.01, "{book} is {width} mm wide");
        }
    }
}
