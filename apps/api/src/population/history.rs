//! What was done with one Resident's data (D-94), read from the Audit Log and
//! put into words for them. An entry about a Family or a print names many
//! people, so the words say only what is true of each of them and nothing
//! about the others. A User appears as the Role they held then, never by name;
//! the log has the name. Entries of release 0.11.0 and before did not keep the
//! Role, so they tell the one held today.

use anyhow::Context;
use serde_json::Value;
use sqlx::PgConnection;
use time::OffsetDateTime;

use crate::ids::ResidentId;

/// One thing done with a person's data.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HistoryLine {
    pub at: OffsetDateTime,
    /// In Indonesian, without any value.
    pub what: String,
    /// `None` for what no User did.
    pub role: Option<String>,
}

/// Everything the Audit Log holds about `resident`, oldest first.
///
/// # Errors
/// Fails when the query fails.
pub async fn of(db: &mut PgConnection, resident: ResidentId) -> anyhow::Result<Vec<HistoryLine>> {
    let entries = sqlx::query!(
        r#"SELECT e.at, e.summary, e.changes, COALESCE(e.actor_role, r.name) AS role
           FROM audit_entries e
           LEFT JOIN users u ON u.id = e.actor
           LEFT JOIN roles r ON r.id = u.role_id
           WHERE e.resident_ids @> ARRAY[$1::uuid]
           ORDER BY e.at, e.id"#,
        resident.0,
    )
    .fetch_all(db)
    .await
    .context("reading a person's history")?;
    // The entries of one save or move share their moment.
    let moments = |summaries: &[&str]| -> Vec<OffsetDateTime> {
        entries
            .iter()
            .filter(|entry| summaries.contains(&entry.summary.as_str()))
            .map(|entry| entry.at)
            .collect()
    };
    let recorded = moments(&[CREATED_FAMILY, CREATED]);
    let moved = moments(&[MOVED]);
    Ok(entries
        .into_iter()
        .filter(|entry| match entry.summary.as_str() {
            // A save that records a person may change their Family's card or
            // its order too, and that is none of theirs: they never had what
            // was there before.
            UPDATED_FAMILY | REORDERED => !recorded.contains(&entry.at),
            // A move that empties the Family they leave deletes it, and not
            // them.
            DELETED_FAMILY => !moved.contains(&entry.at),
            _ => true,
        })
        .map(|entry| HistoryLine {
            at: entry.at,
            what: words(&entry.summary, &entry.changes),
            role: entry.role,
        })
        .collect())
}

const CREATED: &str = "Created resident";
const CREATED_FAMILY: &str = "Created family";
const UPDATED_FAMILY: &str = "Updated family";
const REORDERED: &str = "Reordered the members of a family";
const MOVED: &str = "Moved a resident to another family";
const DELETED_FAMILY: &str = "Deleted family";

/// An entry in words.
fn words(summary: &str, changes: &Value) -> String {
    let words = match summary {
        CREATED | CREATED_FAMILY => "Dicatat",
        "Imported residents from a file" => "Diimpor dari berkas",
        "Updated resident" | UPDATED_FAMILY => return changed(changes),
        REORDERED => "Diubah: urutan di Kartu Keluarga",
        MOVED => "Dipindahkan ke keluarga lain",
        "Recorded a birth" => "Dicatat: Kelahiran",
        "Recorded a death" => "Dicatat: Kematian",
        "Recorded an arrival" => "Dicatat: Kedatangan",
        "Recorded a departure" => "Dicatat: Kepindahan",
        "Recorded an internal move" => "Dicatat: Pindah RT",
        "Recorded a split or join" => "Dicatat: Pindah keluarga",
        "Voided a birth" => "Dibatalkan: Kelahiran",
        "Voided a death" => "Dibatalkan: Kematian",
        "Voided an arrival" => "Dibatalkan: Kedatangan",
        "Voided a departure" => "Dibatalkan: Kepindahan",
        "Voided an internal move" => "Dibatalkan: Pindah RT",
        "Voided a split or join" => "Dibatalkan: Pindah keluarga",
        "Revealed the numbers of a resident" | "Revealed the numbers of a family" => {
            "Nomor ditampilkan"
        }
        "Matched the number of a resident in a search" => "Ditemukan lewat pencarian NIK lengkap",
        "Matched the number of a family in a search" => {
            "Ditemukan lewat pencarian nomor KK lengkap"
        }
        "Printed a Check List" => "Dicetak: Daftar periksa RT",
        "Printed a resident list" if holds_numbers(changes) => {
            "Dicetak: Daftar penduduk dengan NIK dan nomor KK"
        }
        "Printed a resident list" => "Dicetak: Daftar penduduk",
        "Printed a resident's data" => "Dicetak: Data dan riwayat warga",
        "Printed a Mutation Register" => "Dicetak: Buku mutasi penduduk",
        "Printed a Resident Register" => "Dicetak: Buku induk penduduk",
        // Someone removed by one User comes back under the same id when
        // another keeps their own version, so a history can tell of both.
        DELETED_FAMILY | "Deleted resident" => "Dihapus",
        // Of a newer release (D-50): better said vaguely than left out.
        _ => "Tindakan lain atas data",
    };
    words.to_owned()
}

fn holds_numbers(changes: &Value) -> bool {
    changes.as_array().is_some_and(|changes| {
        changes
            .iter()
            .any(|change| change["field"] == "full_numbers" && change["after"] == true)
    })
}

/// The fields an entry can name, by their words and in the order of the form.
const FIELDS: [(&str, &str); 18] = [
    ("name", "Nama"),
    ("nik", "NIK"),
    ("sex", "Jenis kelamin"),
    ("relationship", "Hubungan dalam keluarga"),
    ("birth_date", "Tanggal lahir"),
    ("birth_place", "Tempat lahir"),
    ("citizenship", "Kewarganegaraan"),
    ("religion", "Agama"),
    ("education", "Pendidikan"),
    ("occupation", "Pekerjaan"),
    ("marital_status", "Status perkawinan"),
    ("reads", "Dapat membaca"),
    ("father_name", "Nama ayah"),
    ("mother_name", "Nama ibu"),
    ("notes", "Keterangan"),
    ("card_number", "Nomor KK"),
    ("address", "Alamat"),
    ("rt_id", "RT"),
];

/// "Diubah: " and the fields by their words.
fn changed(changes: &Value) -> String {
    let recorded: Vec<&str> = changes
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|change| change["field"].as_str())
        .collect();
    let mut names: Vec<&str> = FIELDS
        .into_iter()
        .filter(|(field, _)| recorded.contains(field))
        .map(|(_, name)| name)
        .collect();
    // One of a newer release.
    if names.len() < recorded.len() {
        names.push("data lain");
    }
    format!("Diubah: {}", names.join(", "))
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn a_change_names_its_fields_and_no_value() {
        let changes = json!([
            {"field": "nik", "sensitive": true},
            {"field": "name", "before": "Sutrisno", "after": "Hadi", "sensitive": true},
            {"field": "of_a_newer_release", "before": 1, "after": 2},
        ]);
        assert_eq!(
            words("Updated resident", &changes),
            "Diubah: Nama, NIK, data lain"
        );
    }

    #[test]
    fn an_event_is_told_by_its_kind() {
        for (summary, told) in [
            ("Recorded a birth", "Dicatat: Kelahiran"),
            ("Recorded a death", "Dicatat: Kematian"),
            ("Recorded an arrival", "Dicatat: Kedatangan"),
            ("Recorded a departure", "Dicatat: Kepindahan"),
            ("Recorded an internal move", "Dicatat: Pindah RT"),
            ("Recorded a split or join", "Dicatat: Pindah keluarga"),
            ("Voided a birth", "Dibatalkan: Kelahiran"),
            ("Voided a death", "Dibatalkan: Kematian"),
            ("Voided an arrival", "Dibatalkan: Kedatangan"),
            ("Voided a departure", "Dibatalkan: Kepindahan"),
            ("Voided an internal move", "Dibatalkan: Pindah RT"),
            ("Voided a split or join", "Dibatalkan: Pindah keluarga"),
        ] {
            assert_eq!(words(summary, &json!([])), told);
        }
    }

    #[test]
    fn an_entry_of_a_newer_release_is_still_told() {
        assert_eq!(
            words("Lent a resident to another village", &json!([])),
            "Tindakan lain atas data"
        );
        for deleted in ["Deleted resident", "Deleted family"] {
            assert_eq!(words(deleted, &json!([])), "Dihapus", "{deleted}");
        }
    }
}
