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
    books::one_line,
    events::{self, PersonEvent},
    families::{self, ResidentState, check::free_text, snapshot},
    history,
    lists::{
        Citizenship, Education, MaritalStatus, Occupation, Reads, Relationship, Religion, Sex,
    },
    numbers::Number16,
    places,
    progress::{rows_of, rt_place},
    recap::ChangeKind,
    search::{self, NikState, ResidentFilter},
    summaries::{
        self, PRINTED_CHECK_LIST, PRINTED_MUTATIONS, PRINTED_RECAP, PRINTED_RECORD,
        PRINTED_REGISTER, PRINTED_RESIDENT_LIST, PRINTED_STAYS,
    },
};
use crate::{
    ApiError,
    audit::{AuditAction, FieldChange},
    auth::CurrentUser,
    ids::{RegionUnitId, ResidentId, UserId},
    print::{self, Layout, Paper, Print, Printer},
    village,
    writes::invalid,
};

/// The empty lines for people a Check List does not have.
const MISSING_LINES: usize = 12;
/// The most a list's title may hold.
const TITLE_MAX: usize = 80;
const LIST_TITLE: &str = "Daftar Penduduk";
/// What a field without a value reads on a person's own print.
const NOT_RECORDED: &str = "Belum dicatat";

/// How a print of one thing is asked for.
#[derive(Debug, Default, Deserialize, ToSchema)]
#[serde(default, deny_unknown_fields)]
pub struct PaperInput {
    /// F4 unless said otherwise.
    pub paper: Paper,
}

/// How a list of Residents is asked for.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct ResidentListInput {
    pub filter: ResidentFilter,
    /// At most 80 characters and no NIK or family card number; "Daftar
    /// Penduduk" when left out or empty. It may name someone, so it is not
    /// recorded.
    #[serde(default)]
    pub title: Option<String>,
    /// With every NIK and family card number.
    #[serde(default)]
    pub with_numbers: bool,
    /// F4 unless said otherwise.
    #[serde(default)]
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
    /// Which print, as `summary` in [`record_print`] knows it.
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
        "check_list" => PRINTED_CHECK_LIST,
        "resident_list" => PRINTED_RESIDENT_LIST,
        "resident_record" => PRINTED_RECORD,
        "monthly_recap" => PRINTED_RECAP,
        "mutation_register" => PRINTED_MUTATIONS,
        "resident_register" => PRINTED_REGISTER,
        "stay_register" => PRINTED_STAYS,
        other => anyhow::bail!("no summary for the print {other}"),
    };
    let mut changes = print.filter;
    changes.push(FieldChange::plain(
        "full_numbers",
        Value::Null,
        print.full_numbers.into(),
    ));
    summaries::record(
        conn,
        summaries::Entry {
            actor: user,
            action: AuditAction::Print,
            object_type: "population_print",
            object_id: print.kind.to_owned(),
            summary,
            changes,
            residents: print.residents,
        },
    )
    .await?;
    Ok(())
}

/// The Residents a filter finds, as a list with a title (D-62). Nothing found
/// is nothing to print. Whether `user` may ask for the numbers is the caller's
/// to check.
///
/// # Errors
/// 422 `validation_failed` (the filter's codes, `title`/`text_too_long` or
/// `number_in_text`, `filter`/`nobody_matches`); 503 `print_busy`.
pub async fn resident_list(
    db: &PgPool,
    printer: &Printer,
    mode: Mode,
    user: &CurrentUser,
    today: Date,
    input: &ResidentListInput,
) -> Result<Pdf, ApiError> {
    let filter = &input.filter;
    filter.check()?;
    let mut errors = Vec::new();
    let title = free_text("title", input.title.clone(), TITLE_MAX, &mut errors)
        .unwrap_or_else(|| LIST_TITLE.to_owned());
    if !errors.is_empty() {
        return Err(ApiError::Validation(errors));
    }

    let mut tx = snapshot(db).await?;
    let residents = search::matching(&mut tx, filter, today).await?;
    if residents.is_empty() {
        return Err(ApiError::Validation(vec![invalid(
            "filter",
            "nobody_matches",
        )]));
    }
    let village = sqlx::query!("SELECT hamlet_term, region_has_rw FROM village WHERE id = 1")
        .fetch_one(&mut *tx)
        .await
        .context("reading the region's words")?;
    let hamlet_term = village.hamlet_term;
    let rows = list_rows(&mut tx, &residents, today, input.with_numbers).await?;
    let subtitle = filter_words(&mut tx, filter, &hamlet_term).await?;
    drop(tx);
    // As soon as it is known that the number is somebody's: a print that then
    // fails has told it too. The print's own entry does not say a number was
    // matched.
    let found: Vec<_> = residents.iter().map(|resident| resident.0).collect();
    search::record_match(db, user, filter.text.as_deref(), &found).await?;

    let mut headings = vec![
        "No",
        "Nama",
        "L/P",
        "Tanggal lahir",
        "Umur",
        "Hubungan",
        "Alamat",
        if village.region_has_rw { "RT/RW" } else { "RT" },
        &hamlet_term,
    ];
    if input.with_numbers {
        headings.extend(["NIK", "Nomor KK"]);
    }
    let head = print::head(db, title, Some(subtitle), mode == Mode::Demo, today).await?;
    let bytes = printer
        .render(Print {
            layout: Layout::ResidentList,
            paper: input.paper,
            head,
            parts: table_parts(&headings, &rows),
        })
        .await?;

    record(
        db,
        user.id,
        PrintRecord {
            kind: "resident_list",
            filter: filter_changes(filter),
            full_numbers: input.with_numbers,
            residents: &residents,
        },
    )
    .await?;
    Ok(Pdf {
        bytes,
        file_name: "daftar-penduduk.pdf".to_owned(),
    })
}

/// Append the entry once there is a paper to hand out, and before it leaves.
pub(super) async fn record(
    db: &PgPool,
    user: UserId,
    print: PrintRecord<'_>,
) -> anyhow::Result<()> {
    let mut tx = db.begin().await.context("starting transaction")?;
    record_print(&mut tx, user, print).await?;
    tx.commit().await.context("committing the print's entry")?;
    Ok(())
}

/// A table's rows in parts, each with its headings, whose row counts towards
/// [`print::PART_ROWS`].
fn table_parts(headings: &[&str], rows: &[Vec<String>]) -> Vec<Value> {
    rows.chunks(print::PART_ROWS - 1)
        .map(|rows| json!({ "headings": headings, "rows": rows }))
        .collect()
}

/// A cell for each heading of [`resident_list`], in the order of `residents`.
async fn list_rows(
    conn: &mut PgConnection,
    residents: &[ResidentId],
    today: Date,
    with_numbers: bool,
) -> anyhow::Result<Vec<Vec<String>>> {
    let ids: Vec<_> = residents.iter().map(|resident| resident.0).collect();
    let rows = sqlx::query!(
        r#"SELECT r.name, r.sex, r.birth_date, r.relationship, r.nik, f.card_number,
                  f.address, f.rt_id,
                  date_part('year', age($2::date::timestamp, r.birth_date::timestamp))::smallint
                      AS age
           FROM unnest($1::uuid[]) WITH ORDINALITY AS asked(id, place)
           JOIN residents r ON r.id = asked.id
           JOIN families f ON f.id = r.family_id
           ORDER BY asked.place"#,
        &ids,
        today,
    )
    .fetch_all(&mut *conn)
    .await
    .context("reading the residents to print")?;
    let rts: Vec<_> = rows.iter().map(|row| row.rt_id).collect();
    let places = places(conn, &rts).await?;
    rows.into_iter()
        .zip(1_usize..)
        .map(|(row, number)| {
            let place = places.get(&row.rt_id).context("an RT has no place")?;
            let relationship = Relationship::from_word(&row.relationship)
                .unwrap_or(Relationship::Other)
                .label();
            let mut cells = vec![
                number.to_string(),
                row.name,
                sex_letter(Sex::from_word(&row.sex).context("unknown stored sex")?).to_owned(),
                row.birth_date.map(written).transpose()?.unwrap_or_default(),
                row.age.map_or_default(|age| age.to_string()),
                relationship.to_owned(),
                row.address.unwrap_or_default(),
                rt_and_rw(place),
                place.hamlet.clone(),
            ];
            if with_numbers {
                cells.push(row.nik.unwrap_or_default());
                cells.push(row.card_number.unwrap_or_default());
            }
            Ok(cells)
        })
        .collect()
}

pub(super) fn sex_letter(sex: Sex) -> &'static str {
    match sex {
        Sex::Male => "L",
        Sex::Female => "P",
    }
}

fn written(date: Date) -> anyhow::Result<String> {
    date.format(format_description!("[day]-[month]-[year]"))
        .context("writing a date")
}

/// "Dusun Mawar, RW 001, RT 003": RT numbers start again in each RW.
pub(super) fn whole_place(hamlet_term: &str, place: &Place) -> String {
    let rw = place.rw.map(|rw| format!("RW {rw:03}, "));
    format!(
        "{hamlet_term} {}, {}RT {:03}",
        place.hamlet,
        rw.unwrap_or_default(),
        place.rt
    )
}

/// "003/001", or the RT alone where the Village has no RWs.
fn rt_and_rw(place: &Place) -> String {
    match place.rw {
        Some(rw) => format!("{:03}/{rw:03}", place.rt),
        None => format!("{:03}", place.rt),
    }
}

/// The filter as the line under a list's title. A number is never repeated,
/// and neither is a text that holds digits, which may be part of one.
async fn filter_words(
    conn: &mut PgConnection,
    filter: &ResidentFilter,
    hamlet_term: &str,
) -> anyhow::Result<String> {
    let ResidentFilter {
        text,
        hamlet_id,
        rw_id,
        rt_id,
        sex,
        age_from,
        age_to,
        religion,
        education,
        occupation,
        marital_status,
        citizenship,
        relationship,
        state,
        nik,
    } = filter;
    let mut words = Vec::new();
    match search::used_text(text.as_deref()) {
        Some(search::UsedText::Name(name)) if !name.chars().any(|c| c.is_ascii_digit()) => {
            words.push(format!("pencarian \u{201c}{name}\u{201d}"));
        }
        Some(search::UsedText::Name(_)) => words.push("pencarian teks".to_owned()),
        Some(search::UsedText::Number) => {
            words.push("pencarian satu nomor lengkap".to_owned());
        }
        None => {}
    }
    // An RT says where it lies, so what was narrowed down to reach it is not
    // said again.
    if let Some(rt) = rt_id {
        let place = places(conn, &[*rt]).await?.remove(rt);
        words.extend(place.map(|place| whole_place(hamlet_term, &place)));
    }
    let above = [(hamlet_term, hamlet_id), ("RW", rw_id)];
    for (term, id) in above.into_iter().filter(|_| rt_id.is_none()) {
        let Some(id) = id else { continue };
        let unit = sqlx::query!("SELECT name, number FROM region_units WHERE id = $1", id)
            .fetch_optional(&mut *conn)
            .await
            .context("reading a region unit")?;
        if let Some(unit) = unit {
            let named = unit
                .name
                .or_else(|| unit.number.map(|number| format!("{number:03}")))
                .unwrap_or_default();
            words.push(format!("{term} {named}"));
        }
    }
    words.extend(sex.map(|sex| sex.label().to_lowercase()));
    words.extend(match (age_from, age_to) {
        (Some(from), Some(to)) => Some(format!("umur {from} sampai {to} tahun")),
        (Some(from), None) => Some(format!("umur {from} tahun ke atas")),
        (None, Some(to)) => Some(format!("umur sampai {to} tahun")),
        (None, None) => None,
    });
    words.extend(religion.map(|religion| format!("agama {}", religion.label())));
    words.extend(education.map(|education| format!("pendidikan {}", education.label())));
    words.extend(
        occupation
            .and_then(Occupation::new)
            .map(|occupation| format!("pekerjaan {}", occupation.label())),
    );
    words.extend(marital_status.map(|status| format!("status {}", status.label())));
    words.extend(citizenship.map(|citizenship| format!("warga negara {}", citizenship.label())));
    words.extend(relationship.map(|relationship| format!("hubungan {}", relationship.label())));
    words.extend(match state {
        Some(ResidentState::Died) => Some("sudah meninggal".to_owned()),
        Some(ResidentState::Left) => Some("sudah pindah".to_owned()),
        Some(ResidentState::Active) | None => None,
    });
    words.extend(nik.map(|nik| {
        match nik {
            NikState::Missing => "NIK belum ada",
            NikState::Mismatch => "NIK tidak cocok",
        }
        .to_owned()
    }));

    let words = words.join("; ");
    let mut letters = words.chars();
    Ok(match letters.next() {
        Some(first) => first.to_uppercase().chain(letters).collect(),
        None => "Semua penduduk".to_owned(),
    })
}

/// The filter as the Audit Log keeps it: every choice, but of a search text
/// only that there was one, and whether it was a number.
fn filter_changes(filter: &ResidentFilter) -> Vec<FieldChange> {
    let ResidentFilter {
        text,
        hamlet_id,
        rw_id,
        rt_id,
        sex,
        age_from,
        age_to,
        religion,
        education,
        occupation,
        marital_status,
        citizenship,
        relationship,
        state,
        nik,
    } = filter;
    let text = search::used_text(text.as_deref()).map(|text| match text {
        search::UsedText::Name(_) => "used",
        search::UsedText::Number => "complete_number",
    });
    [
        ("text", json!(text)),
        ("hamlet_id", json!(hamlet_id)),
        ("rw_id", json!(rw_id)),
        ("rt_id", json!(rt_id)),
        ("sex", json!(sex)),
        ("age_from", json!(age_from)),
        ("age_to", json!(age_to)),
        ("religion", json!(religion)),
        ("education", json!(education)),
        ("occupation", json!(occupation)),
        ("marital_status", json!(marital_status)),
        ("citizenship", json!(citizenship)),
        ("relationship", json!(relationship)),
        ("state", json!(state)),
        ("nik", json!(nik)),
    ]
    .into_iter()
    .filter(|(_, value)| !value.is_null())
    .map(|(field, value)| FieldChange::plain(field, Value::Null, value))
    .collect()
}

/// Everything recorded about one Resident and everything done with it, for the
/// Resident who asks (D-94). Nothing of the others in their Family is on it.
///
/// # Errors
/// 404 `resident_not_found`; 503 `print_busy`.
pub async fn resident_record(
    db: &PgPool,
    printer: &Printer,
    mode: Mode,
    actor: UserId,
    today: Date,
    id: ResidentId,
    paper: Paper,
) -> Result<Pdf, ApiError> {
    let zone = village::time_zone(db).await?;
    let mut tx = snapshot(db).await?;
    let person = person_on_paper(&mut tx, id).await?;
    let events: Vec<[String; 3]> = events::of(&mut tx, id)
        .await?
        .into_iter()
        .map(event_cells)
        .collect::<anyhow::Result<_>>()?;
    let history = history::of(&mut tx, id).await?;
    drop(tx);

    let moment = format_description!("[day]-[month]-[year] [hour]:[minute]");
    let history: Vec<[String; 3]> = history
        .into_iter()
        .map(|line| {
            Ok([
                line.at
                    .to_offset(zone.utc_offset())
                    .format(moment)
                    .context("writing a moment")?,
                line.what,
                line.role.unwrap_or_else(|| "Sistem".to_owned()),
            ])
        })
        .collect::<anyhow::Result<_>>()?;

    let head = print::head(
        db,
        "Data dan Riwayat Warga".to_owned(),
        None,
        mode == Mode::Demo,
        today,
    )
    .await?;
    let bytes = printer
        .render(Print {
            layout: Layout::ResidentRecord,
            paper,
            head,
            parts: record_parts(&person, &events, &history, zone.abbreviation()),
        })
        .await?;

    // After the history was read, so that this print is not on it.
    record(
        db,
        actor,
        PrintRecord {
            kind: "resident_record",
            filter: Vec::new(),
            full_numbers: true,
            residents: &[id],
        },
    )
    .await?;
    Ok(Pdf {
        bytes,
        file_name: "data-warga.pdf".to_owned(),
    })
}

/// One event as its line of the print, with what is to be known of it: that it
/// only corrects the records (D-80), and that it was voided. A Hamlet and RT are
/// where they lived after it, which could be read as where it happened.
fn event_cells(event: PersonEvent) -> anyhow::Result<[String; 3]> {
    let (what, place_is) = match event.kind {
        ChangeKind::Birth => ("Kelahiran", "Tinggal di "),
        ChangeKind::Death => ("Kematian", ""),
        ChangeKind::Arrival => ("Kedatangan", "Dari "),
        ChangeKind::Departure => ("Kepindahan", "Ke "),
        ChangeKind::Move => ("Pindah RT", "Tinggal di "),
        ChangeKind::Regroup => ("Pindah keluarga", "Tinggal di "),
    };
    let marks = match (event.record_correction, event.voided) {
        (true, true) => " (koreksi pencatatan, dibatalkan)",
        (true, false) => " (koreksi pencatatan)",
        (false, true) => " (dibatalkan)",
        (false, false) => "",
    };
    Ok([
        written(event.happened_on)?,
        format!("{what}{marks}"),
        event
            .place
            .map_or_default(|place| format!("{place_is}{}", one_line(&place))),
    ])
}

/// The person's fields with their events and the history, and the rest of a
/// long history in parts of its own. Each table's rows count towards
/// [`print::PART_ROWS`]; nobody has so many events that they need parts.
fn record_parts(
    person: &[(String, String)],
    events: &[[String; 3]],
    history: &[[String; 3]],
    zone: &str,
) -> Vec<Value> {
    // Both tables have a heading row, also in the first part.
    let events_rows = if events.is_empty() {
        0
    } else {
        events.len() + 1
    };
    let room = print::PART_ROWS.saturating_sub(person.len() + events_rows + 1);
    let (first, rest) = history.split_at(history.len().min(room.max(1)));
    // What a User typed, such as the notes, can have line breaks.
    let person: Vec<(&str, String)> = person
        .iter()
        .map(|(label, value)| (label.as_str(), one_line(value)))
        .collect();
    let part = |person: Option<&[(&str, String)]>, history: &[[String; 3]]| {
        let events = person.map(|_| events);
        json!({ "person": person, "events": events, "history": history, "zone": zone })
    };
    std::iter::once(part(Some(&person), first))
        .chain(
            rest.chunks(print::PART_ROWS - 1)
                .map(|history| part(None, history)),
        )
        .collect()
}

/// Each field of D-63 with its words, then where they live.
async fn person_on_paper(
    conn: &mut PgConnection,
    id: ResidentId,
) -> Result<Vec<(String, String)>, ApiError> {
    let families::Whole {
        card,
        person,
        state,
        unknown_fields,
    } = families::whole(conn, id).await?;
    let place = places(conn, &[card.rt_id.0])
        .await?
        .remove(&card.rt_id.0)
        .context("a Family's RT has no place")?;
    let hamlet_term = sqlx::query_scalar!("SELECT hamlet_term FROM village WHERE id = 1")
        .fetch_one(conn)
        .await
        .context("reading the Hamlet term")?;

    let text = |value: Option<String>| value.unwrap_or_else(|| NOT_RECORDED.to_owned());
    let listed = |field: &str, label: Option<&str>| match label {
        Some(label) => label.to_owned(),
        None if unknown_fields.contains(&field) => "Tidak dikenal di versi aplikasi ini".to_owned(),
        None => NOT_RECORDED.to_owned(),
    };
    let number = |number: Option<Number16>| text(number.map(|number| number.as_str().to_owned()));
    let mut fields = [
        ("Nama", person.name),
        ("NIK", number(person.nik)),
        ("Nomor KK", number(card.card_number)),
        ("Jenis kelamin", person.sex.label().to_owned()),
        ("Tempat lahir", text(person.birth_place)),
        (
            "Tanggal lahir",
            text(person.birth_date.map(written).transpose()?),
        ),
        (
            "Kewarganegaraan",
            listed("citizenship", person.citizenship.map(Citizenship::label)),
        ),
        (
            "Agama",
            listed("religion", person.religion.map(Religion::label)),
        ),
        (
            "Pendidikan",
            listed("education", person.education.map(Education::label)),
        ),
        (
            "Pekerjaan",
            listed(
                "occupation",
                person
                    .occupation
                    .and_then(Occupation::new)
                    .map(Occupation::label),
            ),
        ),
        (
            "Status perkawinan",
            listed(
                "marital_status",
                person.marital_status.map(MaritalStatus::label),
            ),
        ),
        (
            "Dapat membaca",
            listed("reads", person.reads.map(Reads::label)),
        ),
        (
            "Hubungan dalam keluarga",
            person.relationship.label().to_owned(),
        ),
        ("Nama ayah", text(person.father_name)),
        ("Nama ibu", text(person.mother_name)),
        ("Keterangan", text(person.notes)),
        ("Alamat", text(card.address)),
        (
            if place.rw.is_some() { "RT/RW" } else { "RT" },
            rt_and_rw(&place),
        ),
    ]
    .map(|(label, value)| (label.to_owned(), value))
    .to_vec();
    // By the Village's own word for it.
    fields.push((hamlet_term, place.hamlet));
    match state {
        ResidentState::Active => {}
        ResidentState::Died => fields.push(("Keadaan".to_owned(), "Sudah meninggal".to_owned())),
        ResidentState::Left => fields.push(("Keadaan".to_owned(), "Sudah pindah".to_owned())),
    }
    Ok(fields)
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

    let subtitle = whole_place(&hamlet_term, &place);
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

    record(
        db,
        actor,
        PrintRecord {
            kind: "check_list",
            filter: vec![FieldChange::plain("rt_id", Value::Null, json!(place.rt_id))],
            full_numbers: false,
            residents: &residents,
        },
    )
    .await?;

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
    let mut blocks = Vec::with_capacity(families.len() + 1);
    for family in families {
        let lines = members
            .iter()
            .filter(|member| member.family_id == family.id.0)
            .map(|member| {
                let sex = sex_letter(Sex::from_word(&member.sex).context("unknown stored sex")?);
                Ok(Line {
                    name: member.name.clone(),
                    sex,
                    // Left empty for the RT head to write it in.
                    birth_date: member
                        .birth_date
                        .map(written)
                        .transpose()?
                        .unwrap_or_default(),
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
    use time::macros::date;

    use super::*;
    use crate::{
        population::families::check::{ADDRESS_MAX, NOTES_MAX},
        print::{
            PrintHead,
            overflow::{END, overflowing, text_of_length},
        },
    };

    /// A cell of a person's print never goes on to the next page, so a text
    /// that is mostly line breaks must not be taller than one.
    #[test]
    fn the_longest_place_and_notes_have_room() {
        let broken = |length: usize| {
            let text = "a\n".repeat((length - END.len()) / 2);
            format!("{text}{END}")
        };
        let died_at = |place| {
            event_cells(PersonEvent {
                kind: ChangeKind::Death,
                happened_on: date!(2026 - 11 - 15),
                place: Some(place),
                record_correction: true,
                voided: true,
            })
            .unwrap()
        };
        let events = [
            text_of_length("Rumah Sakit Contoh ", ADDRESS_MAX),
            broken(ADDRESS_MAX),
        ]
        .map(died_at);
        let person = [("Keterangan".to_owned(), broken(NOTES_MAX))];
        for paper in [Paper::F4, Paper::A4] {
            let print = Print {
                layout: Layout::ResidentRecord,
                paper,
                head: PrintHead {
                    title: "Data dan Riwayat Warga".to_owned(),
                    subtitle: None,
                    village: "Contoh Makmur".to_owned(),
                    district: "Contoh Hilir".to_owned(),
                    regency: "Kabupaten Contoh".to_owned(),
                    printed_on: date!(2026 - 11 - 30),
                    demo: true,
                    draft: false,
                },
                parts: record_parts(&person, &events, &[], "WIB"),
            };
            assert_eq!(overflowing(&print), [""; 0], "{paper:?}");
        }
    }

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
    fn a_part_of_a_table_counts_its_heading_row() {
        let rows = vec![vec![String::new()]; 600];
        let held: Vec<_> = table_parts(&["No"], &rows)
            .iter()
            .map(|part| part["rows"].as_array().unwrap().len() + 1)
            .collect();
        assert_eq!(held, [250, 250, 103]);
    }

    #[test]
    fn a_long_history_goes_on_in_parts_without_the_person() {
        let person = vec![(String::new(), String::new()); 19];
        let history = vec![<[String; 3]>::default(); 500];
        let events = vec![<[String; 3]>::default(); 4];
        let held: Vec<_> = record_parts(&person, &[], &history, "WIB")
            .iter()
            .map(|part| {
                let fields = part["person"].as_array().map_or(0, Vec::len);
                (fields, part["history"].as_array().unwrap().len() + 1)
            })
            .collect();
        assert_eq!(held, [(19, 231), (0, 250), (0, 22)]);

        // Their table takes its rows from the first part.
        let parts = record_parts(&person, &events, &history, "WIB");
        assert_eq!(parts[0]["events"].as_array().unwrap().len(), 4);
        assert_eq!(parts[0]["history"].as_array().unwrap().len(), 225);
        assert_eq!(parts[1]["events"], Value::Null);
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
