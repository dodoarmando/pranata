//! Every summary of an Audit Entry about the population (D-69), each with what
//! a history calls it (D-94). [`record`] writes every such entry and takes a
//! [`Summary`], which only this list makes, so none can be recorded without its
//! words.

use sqlx::PgConnection;

use crate::{
    audit::{self, AuditAction, FieldChange, NewAuditEntry},
    ids::{ResidentId, UserId},
};

/// One summary. None says whose it is.
#[derive(Debug, Clone, Copy)]
pub struct Summary {
    text: &'static str,
    /// In Indonesian, for the person it is about.
    words: &'static str,
}

impl Summary {
    /// As the Audit Log keeps it, in English.
    #[must_use]
    pub const fn text(self) -> &'static str {
        self.text
    }
}

/// The words for `text`, or `None` for one of another release.
#[must_use]
pub fn words(text: &str) -> Option<&'static str> {
    ALL.iter()
        .find(|summary| summary.text == text)
        .map(|summary| summary.words)
}

/// An entry about the population, as [`NewAuditEntry`] has it.
pub(super) struct Entry<'a> {
    pub(super) actor: UserId,
    pub(super) action: AuditAction,
    pub(super) object_type: &'a str,
    pub(super) object_id: String,
    pub(super) summary: Summary,
    pub(super) changes: Vec<FieldChange>,
    pub(super) residents: &'a [ResidentId],
}

/// Append an entry, with the transaction that carries the change.
///
/// # Errors
/// Fails when the insert fails.
pub(super) async fn record(conn: &mut PgConnection, entry: Entry<'_>) -> anyhow::Result<()> {
    audit::record(
        conn,
        NewAuditEntry {
            actor: Some(entry.actor),
            action: entry.action,
            object_type: entry.object_type,
            object_id: entry.object_id,
            summary: entry.summary.text.to_owned(),
            changes: entry.changes,
            residents: entry.residents,
        },
    )
    .await?;
    Ok(())
}

macro_rules! summaries {
    ($($name:ident: $text:literal, $words:literal;)*) => {
        $(pub(super) const $name: Summary = Summary { text: $text, words: $words };)*
        /// All of them.
        pub const ALL: &[Summary] = &[$($name),*];
    };
}

summaries! {
    // Families and Residents.
    CREATED_FAMILY: "Created family", "Dicatat";
    CREATED_RESIDENT: "Created resident", "Dicatat";
    IMPORTED: "Imported residents from a file", "Diimpor dari berkas";
    // These two are told by their fields.
    UPDATED_FAMILY: "Updated family", "Diubah";
    UPDATED_RESIDENT: "Updated resident", "Diubah";
    REORDERED: "Reordered the members of a family", "Diubah: urutan di Kartu Keluarga";
    MOVED: "Moved a resident to another family", "Dipindahkan ke keluarga lain";
    // Someone removed by one User comes back under the same id when another
    // keeps their own version, so a history can tell of both.
    DELETED_FAMILY: "Deleted family", "Dihapus";
    DELETED_RESIDENT: "Deleted resident", "Dihapus";
    REVEALED_FAMILY: "Revealed the numbers of a family", "Nomor ditampilkan";
    REVEALED_RESIDENT: "Revealed the numbers of a resident", "Nomor ditampilkan";
    MATCHED_FAMILY: "Matched the number of a family in a search",
        "Ditemukan lewat pencarian nomor KK lengkap";
    MATCHED_RESIDENT: "Matched the number of a resident in a search",
        "Ditemukan lewat pencarian NIK lengkap";

    // Before the lock, and the lock.
    CHECKED_RT: "Checked an RT on paper", "Pemeriksaan RT di kertas ditandai";
    CLEARED_RT_CHECK: "Cleared the check of an RT", "Tanda pemeriksaan RT dihapus";
    LOCKED: "Locked the Baseline", "Data awal dikunci";
    UNLOCKED: "Unlocked the Baseline", "Kunci data awal dibuka";

    // Dated changes.
    BIRTH: "Recorded a birth", "Dicatat: Kelahiran";
    DEATH: "Recorded a death", "Dicatat: Kematian";
    ARRIVAL: "Recorded an arrival", "Dicatat: Kedatangan";
    DEPARTURE: "Recorded a departure", "Dicatat: Kepindahan";
    MOVE: "Recorded an internal move", "Dicatat: Pindah RT";
    REGROUP: "Recorded a split or join", "Dicatat: Pindah keluarga";
    VOIDED_BIRTH: "Voided a birth", "Dibatalkan: Kelahiran";
    VOIDED_DEATH: "Voided a death", "Dibatalkan: Kematian";
    VOIDED_ARRIVAL: "Voided an arrival", "Dibatalkan: Kedatangan";
    VOIDED_DEPARTURE: "Voided a departure", "Dibatalkan: Kepindahan";
    VOIDED_MOVE: "Voided an internal move", "Dibatalkan: Pindah RT";
    VOIDED_REGROUP: "Voided a split or join", "Dibatalkan: Pindah keluarga";

    // Months.
    CLOSED_MONTH: "Closed a month", "Bulan rekap ditutup";
    REOPENED_MONTH: "Reopened a month", "Bulan rekap dibuka kembali";
    SENT_MONTH: "Marked a month as sent", "Bulan rekap ditandai terkirim";

    // Temporary Stays.
    RECORDED_STAY: "Recorded a temporary stay", "Dicatat: Penduduk sementara";
    CORRECTED_STAY: "Corrected a temporary stay", "Diubah: Penduduk sementara";
    ENDED_STAY: "Ended a temporary stay", "Dicatat: Kepergian penduduk sementara";
    VOIDED_STAY: "Voided a temporary stay", "Dibatalkan: Penduduk sementara";
    REVEALED_STAY: "Revealed the number of a temporary stay",
        "Nomor penduduk sementara ditampilkan";

    // Prints.
    PRINTED_CHECK_LIST: "Printed a Check List", "Dicetak: Daftar periksa RT";
    PRINTED_RESIDENT_LIST: "Printed a resident list", "Dicetak: Daftar penduduk";
    PRINTED_RECORD: "Printed a resident's data", "Dicetak: Data dan riwayat warga";
    PRINTED_RECAP: "Printed a Monthly Recap", "Dicetak: Rekapitulasi bulanan";
    PRINTED_MUTATIONS: "Printed a Mutation Register", "Dicetak: Buku mutasi penduduk";
    PRINTED_REGISTER: "Printed a Resident Register", "Dicetak: Buku induk penduduk";
    PRINTED_STAYS: "Printed a Temporary Stay Register", "Dicetak: Buku penduduk sementara";
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    /// An entry built anywhere else could hold a summary without words.
    #[test]
    fn only_this_file_builds_an_entry() {
        let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut folders = vec![source.join("population"), source.join("http/population")];
        let mut building = Vec::new();
        while let Some(folder) = folders.pop() {
            for entry in std::fs::read_dir(folder).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    folders.push(path);
                } else if std::fs::read_to_string(&path)
                    .unwrap()
                    .contains("NewAuditEntry")
                {
                    building.push(path);
                }
            }
        }
        assert_eq!(building, [source.join("population/summaries.rs")]);
    }
}
