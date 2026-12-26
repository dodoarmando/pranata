//! Gathers each print about people, has it laid out and records it (D-88).

use anyhow::Context;
use bytes::Bytes;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sqlx::{PgConnection, PgPool};
use time::{Date, macros::format_description};
use utoipa::ToSchema;

use super::{
    Place,
    access::Mode,
    families::snapshot,
    lists::{Relationship, Sex},
    progress::{rows_of, rt_place},
};
use crate::{
    ApiError,
    audit::{self, AuditAction, FieldChange, NewAuditEntry},
    ids::{RegionUnitId, ResidentId, UserId},
    print::{self, Layout, Paper, Print, Printer},
};

/// The empty lines for people a Check List does not have.
const MISSING_LINES: usize = 12;

/// How a print of one thing is asked for.
#[derive(Debug, Default, Deserialize, ToSchema)]
#[serde(default, deny_unknown_fields)]
pub struct PaperInput {
    /// F4 unless said otherwise.
    pub paper: Paper,
}

/// A print ready to be sent.
pub struct Pdf {
    pub bytes: Bytes,
    /// Never holds a name or a number.
    pub file_name: String,
}

/// What the Audit Log keeps of one print.
pub struct PrintRecord<'a> {
    /// Which print: `check_list`.
    pub kind: &'static str,
    /// What was asked for.
    pub filter: Vec<FieldChange>,
    /// The paper holds whole NIKs or family card numbers.
    pub full_numbers: bool,
    /// Everyone on the paper.
    pub residents: &'a [ResidentId],
}

/// Append the entry of a print.
///
/// # Errors
/// Fails when the insert fails, or for a kind without a summary.
pub async fn record_print(
    conn: &mut PgConnection,
    user: UserId,
    print: PrintRecord<'_>,
) -> anyhow::Result<()> {
    let summary = match print.kind {
        "check_list" => "Printed a Check List",
        other => anyhow::bail!("no summary for the print {other}"),
    };
    let mut changes = print.filter;
    changes.push(FieldChange::plain(
        "full_numbers",
        Value::Null,
        print.full_numbers.into(),
    ));
    audit::record(
        conn,
        NewAuditEntry {
            actor: Some(user),
            action: AuditAction::Print,
            object_type: "population_print",
            object_id: print.kind.to_owned(),
            summary: summary.to_owned(),
            changes,
            residents: print.residents,
        },
    )
    .await?;
    Ok(())
}

/// One part of a Check List's body; the layout tells them apart by `kind`.
#[derive(Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum Block {
    Family {
        head: Option<String>,
        address: Option<String>,
        members: Vec<Line>,
    },
    /// The empty lines and the RT head's signature.
    Missing { lines: usize },
}

impl Block {
    /// Its table rows: the title and the column names, then one per person
    /// or empty line.
    fn rows(&self) -> usize {
        2 + match self {
            Self::Family { members, .. } => members.len(),
            Self::Missing { lines } => *lines,
        }
    }
}

#[derive(Serialize)]
struct Line {
    name: String,
    sex: &'static str,
    birth_date: String,
    relationship: &'static str,
}

/// The Check List of one RT (D-77): no number on it, because it leaves the
/// office. It works on a locked Baseline.
///
/// # Errors
/// 404 `region_unit_not_found`; 503 `print_busy`.
pub async fn check_list(
    db: &PgPool,
    printer: &Printer,
    mode: Mode,
    actor: UserId,
    today: Date,
    rt: RegionUnitId,
    paper: Paper,
) -> Result<Pdf, ApiError> {
    let mut tx = snapshot(db).await?;
    let place = rt_place(&mut tx, rt).await?;
    let (blocks, residents) = families_on_paper(&mut tx, &place).await?;
    let hamlet_term = sqlx::query_scalar!("SELECT hamlet_term FROM village WHERE id = 1")
        .fetch_one(&mut *tx)
        .await
        .context("reading the Hamlet term")?;
    drop(tx);

    let rw = place.rw.map(|rw| format!("RW {rw:03}, "));
    let subtitle = format!(
        "{hamlet_term} {}, {}RT {:03}",
        place.hamlet,
        rw.unwrap_or_default(),
        place.rt
    );
    let head = print::head(
        db,
        "Daftar Periksa Data Warga".to_owned(),
        Some(subtitle),
        mode == Mode::Demo,
        today,
    )
    .await?;
    let bytes = printer
        .render(Print {
            layout: Layout::CheckList,
            paper,
            head,
            parts: print::parts_of_blocks(&blocks, Block::rows),
        })
        .await?;

    // Once there is a paper to hand out, and before it leaves.
    let mut tx = db.begin().await.context("starting transaction")?;
    record_print(
        &mut tx,
        actor,
        PrintRecord {
            kind: "check_list",
            filter: vec![FieldChange::plain("rt_id", Value::Null, json!(place.rt_id))],
            full_numbers: false,
            residents: &residents,
        },
    )
    .await?;
    tx.commit().await.context("committing the print's entry")?;

    let rw = place.rw.map(|rw| format!("rw-{rw:03}-"));
    Ok(Pdf {
        bytes,
        file_name: format!(
            "daftar-periksa-{}rt-{:03}.pdf",
            rw.unwrap_or_default(),
            place.rt
        ),
    })
}

/// A block for each Family of the RT and one for who is missing, and everyone
/// who is named.
async fn families_on_paper(
    conn: &mut PgConnection,
    place: &Place,
) -> Result<(Vec<Block>, Vec<ResidentId>), ApiError> {
    let families = rows_of(conn, place).await?;
    let ids: Vec<_> = families.iter().map(|family| family.id.0).collect();
    let members = sqlx::query!(
        "SELECT id, family_id, name, sex, birth_date, relationship FROM residents
         WHERE family_id = ANY($1) AND state = 'active' ORDER BY position, id",
        &ids
    )
    .fetch_all(conn)
    .await
    .context("reading the members")?;

    let residents = members.iter().map(|member| ResidentId(member.id)).collect();
    let date = format_description!("[day]-[month]-[year]");
    let mut blocks = Vec::with_capacity(families.len() + 1);
    for family in families {
        let lines = members
            .iter()
            .filter(|member| member.family_id == family.id.0)
            .map(|member| {
                let sex = match Sex::from_word(&member.sex).context("unknown stored sex")? {
                    Sex::Male => "L",
                    Sex::Female => "P",
                };
                Ok(Line {
                    name: member.name.clone(),
                    sex,
                    // Left empty for the RT head to write it in.
                    birth_date: match member.birth_date {
                        Some(born) => born.format(date).context("writing a birth date")?,
                        None => String::new(),
                    },
                    // As a word of a newer release reads everywhere (D-50).
                    relationship: Relationship::from_word(&member.relationship)
                        .unwrap_or(Relationship::Other)
                        .label(),
                })
            })
            .collect::<anyhow::Result<_>>()?;
        blocks.push(Block::Family {
            head: family.head_name,
            address: family.address,
            members: lines,
        });
    }
    blocks.push(Block::Missing {
        lines: MISSING_LINES,
    });
    Ok((blocks, residents))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A Family of `members`, drawn as its title, its column names and them.
    fn family_of(members: usize) -> Block {
        let line = || Line {
            name: String::new(),
            sex: "L",
            birth_date: String::new(),
            relationship: "Anak",
        };
        Block::Family {
            head: None,
            address: None,
            members: std::iter::repeat_with(line).take(members).collect(),
        }
    }

    #[test]
    fn a_part_counts_both_heading_rows_of_each_block() {
        assert_eq!(family_of(3).rows(), 5);
        assert_eq!(Block::Missing { lines: 12 }.rows(), 14);

        // 125 rows each, so two fill a part to the limit, and no third row fits.
        let parts = |blocks: &[Block]| print::parts_of_blocks(blocks, Block::rows).len();
        assert_eq!(parts(&[family_of(123), family_of(123)]), 1);
        assert_eq!(parts(&[family_of(123), family_of(124)]), 2);
    }
}
