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

use super::summaries::{
    self, CREATED_FAMILY, CREATED_RESIDENT, DELETED_FAMILY, MOVED, PRINTED_RESIDENT_LIST,
    REORDERED, Summary, UPDATED_FAMILY, UPDATED_RESIDENT,
};
use crate::ids::ResidentId;

/// What an entry reads whose summary this release does not know.
const OTHER: &str = "Tindakan lain atas data";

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
    let moments = |asked: &[Summary]| -> Vec<OffsetDateTime> {
        entries
            .iter()
            .filter(|entry| asked.iter().any(|one| one.text() == entry.summary))
            .map(|entry| entry.at)
            .collect()
    };
    let recorded = moments(&[CREATED_FAMILY, CREATED_RESIDENT]);
    let moved = moments(&[MOVED]);
    Ok(entries
        .into_iter()
        .filter(|entry| match entry.summary.as_str() {
            // A save that records a person may change their Family's card or
            // its order too, and that is none of theirs: they never had what
            // was there before.
            summary if summary == UPDATED_FAMILY.text() || summary == REORDERED.text() => {
                !recorded.contains(&entry.at)
            }
            // A move that empties the Family they leave deletes it, and not
            // them.
            summary if summary == DELETED_FAMILY.text() => !moved.contains(&entry.at),
            _ => true,
        })
        .map(|entry| HistoryLine {
            at: entry.at,
            what: words(&entry.summary, &entry.changes),
            role: entry.role,
        })
        .collect())
}

/// An entry in words.
fn words(summary: &str, changes: &Value) -> String {
    if [UPDATED_FAMILY.text(), UPDATED_RESIDENT.text()].contains(&summary) {
        return changed(changes);
    }
    if summary == PRINTED_RESIDENT_LIST.text() && holds_numbers(changes) {
        return "Dicetak: Daftar penduduk dengan NIK dan nomor KK".to_owned();
    }
    // Of a newer release (D-50): better said vaguely than left out.
    summaries::words(summary).unwrap_or(OTHER).to_owned()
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
    fn every_summary_has_words() {
        for summary in summaries::ALL {
            let told = words(summary.text(), &json!([]));
            assert_ne!(told, OTHER, "{}", summary.text());
        }
    }

    /// The writers can only pass a summary of the list; this holds for the
    /// entries that are built by hand.
    #[test]
    fn no_entry_is_written_with_a_summary_of_its_own() {
        let mut folders = vec![std::path::PathBuf::from(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/src/population"
        ))];
        let mut seen = 0;
        while let Some(folder) = folders.pop() {
            for entry in std::fs::read_dir(folder).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    folders.push(path);
                    continue;
                }
                let source = std::fs::read_to_string(&path).unwrap();
                for line in source.lines().map(str::trim) {
                    if let Some(value) = line.strip_prefix("summary: ") {
                        assert!(!value.starts_with(['"', 'f']), "{}: {line}", path.display());
                    }
                }
                seen += 1;
            }
        }
        assert!(seen > 20, "{seen}");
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
