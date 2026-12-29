//! The months of the Monthly Recap (D-81, D-82) as the screens and the books
//! read them, and how they are closed, reopened and sent. An open month is
//! computed from the facts as they stand; a stored one is read as it was stored.

use anyhow::Context;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sqlx::{PgConnection, PgPool};
use time::{Date, OffsetDateTime};
use utoipa::ToSchema;
use uuid::Uuid;

use super::{
    access::Mode,
    baseline::residents_now,
    books::{SignedPaper, signed_books, store_books},
    changes::Now,
    day,
    families::{
        check::{free_text, valid},
        snapshot,
    },
    figures::figures,
    recap::{
        Balance, Month, MonthRecap,
        facts::{facts, first_open},
        recap,
        stored::{
            Counts, HamletRow, MonthContent, content, from_stored, store_people, stored_content,
            total,
        },
    },
    state,
    summaries::{self, CLOSED_MONTH, REOPENED_MONTH, SENT_MONTH, Summary},
};
use crate::{
    ApiError,
    audit::{AuditAction, FieldChange},
    content::{iso_date, iso_date_opt},
    ids::UserId,
    print::Printer,
    writes,
};

const NOTE_MAX: usize = 500;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum MonthState {
    /// Its figures follow the facts.
    Open,
    /// Stored, so that it can be signed.
    Closed,
    /// Reported to the district, and final.
    Sent,
}

impl MonthState {
    /// The word for it, which a stored month has in the database.
    const fn as_str(self) -> &'static str {
        match self {
            Self::Open => "open",
            Self::Closed => "closed",
            Self::Sent => "sent",
        }
    }
}

/// What a month allows as it stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum MonthAction {
    Close,
    Reopen,
    Send,
}

/// One month in the list.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
pub struct MonthLine {
    /// By its first day.
    #[serde(serialize_with = "iso_date")]
    #[schema(value_type = String, format = Date)]
    pub month: Date,
    pub state: MonthState,
    /// Its last day is over in the Village.
    pub ended: bool,
    /// How many there are at its end, or now. `null` when the open months cannot
    /// be computed, because what is recorded contradicts itself: a defect of
    /// Pranata. Only the first of them is listed then, and it allows nothing.
    pub closing: Option<Balance>,
    /// The day the report went to the district; `null` until it is Sent.
    #[serde(serialize_with = "iso_date_opt")]
    #[schema(value_type = Option<String>, format = Date)]
    pub sent_on: Option<Date>,
    /// What can be done with it, whoever asks.
    pub can: Vec<MonthAction>,
}

/// How a closed month went to the district.
#[derive(Debug, Clone, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct SendInput {
    /// After the month, and not after today.
    #[serde(deserialize_with = "day")]
    #[schema(value_type = String, format = Date)]
    pub sent_on: Date,
    /// When the month that the User looked at was closed. Opaque value; send back
    /// exactly as received.
    #[serde(with = "time::serde::rfc3339")]
    #[schema(value_type = String, format = DateTime)]
    pub closed_at: OffsetDateTime,
    /// Such as who took it there.
    #[serde(default)]
    #[schema(max_length = 500)]
    pub note: Option<String>,
}

/// One month with its figures, which name nobody.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
pub struct MonthDetail {
    pub line: MonthLine,
    /// One for each Hamlet, in the Village's order.
    pub rows: Vec<HamletRow>,
    pub total: Counts,
    /// How many people the newest open month counts otherwise than they are
    /// recorded: one too many, one too few, or in another Hamlet, Family, sex or
    /// citizenship. That is a defect of Pranata, and no month can be closed until
    /// it is solved. `null` when there is none, and for every other month.
    pub difference: Option<i64>,
    /// When it was closed, the last time; `null` while it is open. A month that
    /// was reopened and closed again can have the same figures and other signers.
    #[serde(with = "time::serde::rfc3339::option")]
    #[schema(value_type = Option<String>, format = DateTime)]
    pub closed_at: Option<OffsetDateTime>,
    /// What was noted when it was marked as Sent.
    pub sent_note: Option<String>,
}

/// One month as it is read for a screen or a book.
pub(super) struct MonthRead {
    pub line: MonthLine,
    pub content: MonthContent,
    pub difference: Option<i64>,
    pub closed_at: Option<OffsetDateTime>,
    pub sent_note: Option<String>,
}

/// A month that is closed or Sent.
struct Stored {
    month: Month,
    state: MonthState,
    closed_at: OffsetDateTime,
    sent_on: Option<Date>,
    sent_note: Option<String>,
    closing: Balance,
}

impl Stored {
    fn line(&self, today: Date) -> MonthLine {
        MonthLine {
            month: self.month.first_day(),
            state: self.state,
            ended: has_ended(self.month, today),
            closing: Some(self.closing),
            sent_on: self.sent_on,
            can: match self.state {
                MonthState::Closed => vec![MonthAction::Reopen, MonthAction::Send],
                MonthState::Open | MonthState::Sent => Vec::new(),
            },
        }
    }
}

/// The open months, as they stand at one moment.
struct Open {
    /// The earliest first.
    months: Vec<MonthRecap>,
    /// See [`MonthDetail::difference`].
    difference: Option<i64>,
}

impl Open {
    /// Fails before the lock, when a query fails, and when what is recorded
    /// contradicts itself.
    async fn read(conn: &mut PgConnection, today: Date) -> anyhow::Result<Self> {
        let facts = facts(conn).await?;
        let months = recap(&facts, Month::of(today)).context("computing the open months")?;
        let difference = match months.last() {
            Some(newest) => difference(conn, newest).await?,
            None => None,
        };
        Ok(Self { months, difference })
    }

    /// Why the month at `index` cannot be closed, if anything speaks against it.
    /// Every one of `stored` has to be Sent. The Baseline is not among those and
    /// needs no sending.
    fn obstacle(&self, index: usize, stored: &[Stored], today: Date) -> Option<ApiError> {
        let earlier_sent = index == 0 && stored.iter().all(|m| m.state == MonthState::Sent);
        if !has_ended(self.months[index].month, today) {
            Some(ApiError::Conflict("month_not_ended"))
        } else if !earlier_sent {
            Some(ApiError::Conflict("earlier_month_not_sent"))
        } else if self.difference.is_some() {
            Some(ApiError::Conflict("recap_does_not_add_up"))
        } else {
            None
        }
    }

    fn lines(&self, stored: &[Stored], today: Date) -> Vec<MonthLine> {
        let months = self.months.iter().enumerate();
        months
            .map(|(index, recap)| {
                let closing = total(recap.rows.values().map(Counts::from)).closing;
                let mut line = open_line(recap.month, Some(closing), today);
                if self.obstacle(index, stored, today).is_none() {
                    line.can.push(MonthAction::Close);
                }
                line
            })
            .collect()
    }
}

/// The months that are over in the Village and not Sent, closed or not, the
/// earliest first (D-84). The dates alone tell, so nothing is computed. Empty
/// before the lock.
///
/// # Errors
/// Fails when the query fails.
pub async fn waiting(db: &PgPool, today: Date) -> anyhow::Result<Vec<Date>> {
    sqlx::query_scalar!(
        r#"SELECT month AS "month!" FROM recap_months WHERE state = 'closed'
           UNION ALL
           SELECT generate_series(max(month) + interval '1 month',
                                  $1::date - interval '1 month', interval '1 month')::date
           FROM recap_months
           ORDER BY 1"#,
        Month::of(today).first_day(),
    )
    .fetch_all(db)
    .await
    .context("listing the months that wait")
}

/// A month is over once its last day is, in the Village.
fn has_ended(month: Month, today: Date) -> bool {
    month.last_day() < today
}

/// An open month that allows nothing.
fn open_line(month: Month, closing: Option<Balance>, today: Date) -> MonthLine {
    MonthLine {
        month: month.first_day(),
        state: MonthState::Open,
        ended: has_ended(month, today),
        closing,
        sent_on: None,
        can: Vec::new(),
    }
}

/// The closed and Sent months, the earliest first.
async fn stored(conn: &mut PgConnection) -> anyhow::Result<Vec<Stored>> {
    sqlx::query!(
        "SELECT month, state, stored_at, sent_on, sent_note, recap -> 'total' -> 'closing' AS closing
         FROM recap_months WHERE state <> 'baseline' ORDER BY month"
    )
    .fetch_all(conn)
    .await
    .context("reading the stored months")?
    .into_iter()
    .map(|row| {
        let closing = row
            .closing
            .context("a month was stored without its recap")?;
        let month = Month::of(row.month);
        Ok(Stored {
            month,
            state: match row.state.as_str() {
                "closed" => MonthState::Closed,
                "sent" => MonthState::Sent,
                other => anyhow::bail!("unknown stored state of a month {other}"),
            },
            closed_at: row.stored_at,
            sent_on: row.sent_on,
            sent_note: row.sent_note,
            closing: from_stored(month, closing)?,
        })
    })
    .collect()
}

/// How many people `newest` closes with otherwise than they are recorded now. It
/// is logged, without telling who.
async fn difference(conn: &mut PgConnection, newest: &MonthRecap) -> anyhow::Result<Option<i64>> {
    let now = residents_now(conn).await?;
    let counted = newest.people.iter();
    let otherwise = counted.filter(|(id, one)| now.get(id) != Some(one));
    let missing = now.keys().filter(|id| !newest.people.contains_key(id));
    let difference = otherwise.count() + missing.count();
    if difference == 0 {
        return Ok(None);
    }
    tracing::error!(
        month = %newest.month,
        people = difference,
        "the recap does not agree with the residents"
    );
    Ok(Some(difference.try_into().context("counting people")?))
}

/// Every month from the first that is recapped to the current one, or to the last
/// one that counts something, the latest first. None before the lock. What is
/// stored is listed even when the open months cannot be computed; see
/// [`MonthLine::closing`].
///
/// # Errors
/// Fails when a query fails or a stored month cannot be read.
pub async fn list(db: &PgPool, today: Date) -> Result<Vec<MonthLine>, ApiError> {
    let mut tx = snapshot(db).await?;
    if !state::is_locked(&mut tx).await? {
        return Ok(Vec::new());
    }
    let stored = stored(&mut tx).await?;
    let mut lines: Vec<MonthLine> = stored.iter().map(|month| month.line(today)).collect();
    match Open::read(&mut tx, today).await {
        Ok(open) => lines.extend(open.lines(&stored, today)),
        // A query that failed tells nothing about what is recorded.
        Err(error) if error.is::<sqlx::Error>() => return Err(error.into()),
        Err(error) => {
            // On one line: it tells of ids and never of a name.
            let error = format!("{error:#}");
            tracing::error!(error, "the open months cannot be computed");
            lines.push(open_line(first_open(&mut tx).await?, None, today));
        }
    }
    lines.reverse();
    Ok(lines)
}

/// One month with its figures.
///
/// # Errors
/// 404 `month_not_found` for a month that [`list`] does not have. Fails for an
/// open month when what is recorded contradicts itself.
pub async fn get(db: &PgPool, month: Month, today: Date) -> Result<MonthDetail, ApiError> {
    let mut tx = snapshot(db).await?;
    let MonthRead {
        line,
        content,
        difference,
        closed_at,
        sent_note,
    } = read(&mut tx, month, today).await?;
    Ok(MonthDetail {
        line,
        rows: content.rows,
        total: content.total,
        difference,
        closed_at,
        sent_note,
    })
}

/// One month with all that its books tell: computed while it is open, and as it
/// was stored after that, whatever happened to what is recorded since.
///
/// # Errors
/// As [`get`].
pub(super) async fn read(
    conn: &mut PgConnection,
    month: Month,
    today: Date,
) -> Result<MonthRead, ApiError> {
    let stored = stored(conn).await?;
    if let Some(stored) = stored.iter().find(|stored| stored.month == month) {
        return Ok(MonthRead {
            line: stored.line(today),
            content: stored_content(conn, month).await?,
            difference: None,
            closed_at: Some(stored.closed_at),
            sent_note: stored.sent_note.clone(),
        });
    }
    let absent = ApiError::NotFound("month_not_found");
    if !state::is_locked(conn).await? {
        return Err(absent);
    }
    let open = Open::read(conn, today).await?;
    let lines = open.lines(&stored, today);
    let (recap, line) = open
        .months
        .iter()
        .zip(lines)
        .find(|(recap, _)| recap.month == month)
        .ok_or(absent)?;
    let is_newest = open.months.last().is_some_and(|last| last.month == month);
    Ok(MonthRead {
        line,
        content: content(conn, recap).await?,
        difference: open.difference.filter(|_| is_newest),
        closed_at: None,
        sent_note: None,
    })
}

/// What closing a month stores of it, beside its prints and public figures.
#[derive(PartialEq, Eq)]
struct Closing {
    recap: MonthRecap,
    content: MonthContent,
}

impl Closing {
    /// Compute `month`, which must be one that can be closed now.
    async fn read(conn: &mut PgConnection, month: Month, today: Date) -> Result<Self, ApiError> {
        if !state::is_locked(conn).await? {
            return Err(ApiError::Conflict("population_not_locked"));
        }
        let stored = stored(conn).await?;
        if let Some(stored) = stored.iter().find(|stored| stored.month == month) {
            return Err(if stored.state == MonthState::Sent {
                ApiError::Conflict("month_sent")
            } else {
                // Someone else closed it: it was open when the User looked.
                ApiError::Conflict("month_changed")
            });
        }
        let mut open = Open::read(conn, today).await?;
        let index = open.months.iter().position(|recap| recap.month == month);
        let index = index.ok_or(ApiError::NotFound("month_not_found"))?;
        if let Some(refusal) = open.obstacle(index, &stored, today) {
            return Err(refusal);
        }
        let recap = open.months.swap_remove(index);
        let content = content(conn, &recap).await?;
        Ok(Self { recap, content })
    }

    /// Store the month and stamp what it counted. The caller holds the lock.
    async fn store(
        &self,
        conn: &mut PgConnection,
        actor: UserId,
        clock: Now,
    ) -> anyhow::Result<()> {
        let Self { recap, content } = self;
        let month = recap.month.first_day();
        // As the recap calls them: a Hamlet can be renamed at any moment.
        let hamlets = content.rows.iter();
        let names = hamlets.map(|row| (row.id, row.name.clone())).collect();
        let figures = figures(conn, &recap.people, recap.month.last_day(), names).await?;
        sqlx::query!(
            "INSERT INTO recap_months (month, state, recap, figures, stored_at, stored_by)
             VALUES ($1, $2, $3, $4, $5, $6)",
            month,
            MonthState::Closed.as_str(),
            serde_json::to_value(content).context("serializing the recap")?,
            serde_json::to_value(figures).context("serializing the figures")?,
            clock.at,
            actor.0,
        )
        .execute(&mut *conn)
        .await
        .context("storing a month")?;
        store_people(conn, month, &recap.people).await?;

        let ids = |void| -> Vec<Uuid> {
            let counted = recap.changes.iter().filter(|change| change.void == void);
            counted.map(|change| change.id.0).collect()
        };
        let changes = sqlx::query!(
            "UPDATE population_changes SET counted_in = $1
             WHERE id = ANY($2) AND counted_in IS NULL",
            month,
            &ids(false),
        )
        .execute(&mut *conn)
        .await
        .context("stamping the changes")?;
        let voids = sqlx::query!(
            "UPDATE population_changes SET void_counted_in = $1
             WHERE id = ANY($2) AND void_counted_in IS NULL",
            month,
            &ids(true),
        )
        .execute(conn)
        .await
        .context("stamping the voids")?;
        let stamped = changes.rows_affected() + voids.rows_affected();
        anyhow::ensure!(
            usize::try_from(stamped)? == recap.changes.len(),
            "a change was counted before"
        );
        Ok(())
    }
}

/// Close a month: store what it counted, the public figures (D-89) and both
/// books, which are signed. The figures describe the people it closes with.
///
/// # Errors
/// 404 `month_not_found`; 409 `population_not_locked`, `month_not_ended`,
/// `earlier_month_not_sent`, `recap_does_not_add_up`, `month_sent`, or
/// `month_changed` when it is closed already or what it counts changed while its
/// books were laid out; 422 `signer_inactive`; 503 `print_busy`; 403
/// `resident_data_mode_mismatch`.
pub async fn close(
    db: &PgPool,
    printer: &Printer,
    mode: Mode,
    actor: UserId,
    month: Month,
    paper: &SignedPaper,
    clock: Now,
) -> Result<(), ApiError> {
    let mut tx = snapshot(db).await?;
    let laid_out = Closing::read(&mut tx, month, clock.today).await?;
    drop(tx);
    // Every other write waits for whoever holds the lock, so it is taken only once
    // the books are there.
    let content = &laid_out.content;
    let books = signed_books(db, printer, mode, clock.today, month, content, paper).await?;

    let mut tx = db.begin().await.context("starting transaction")?;
    state::begin_locked(&mut tx, mode).await?;
    let closing = Closing::read(&mut tx, month, clock.today).await?;
    if closing != laid_out {
        return Err(ApiError::Conflict("month_changed"));
    }
    closing.store(&mut tx, actor, clock).await?;
    store_books(&mut tx, month, &books).await?;
    let change = became(MonthState::Open, MonthState::Closed);
    record(&mut tx, actor, month, CLOSED_MONTH, vec![change]).await?;
    tx.commit().await.context("committing the closing")?;
    Ok(())
}

/// Reopen a closed month, as if it had never been closed.
///
/// # Errors
/// 404 `month_not_found`; 409 `population_not_locked`, `month_not_closed` or
/// `month_sent`; 403 `resident_data_mode_mismatch`.
pub async fn reopen(
    db: &PgPool,
    mode: Mode,
    actor: UserId,
    month: Month,
    today: Date,
) -> Result<(), ApiError> {
    let mut tx = db.begin().await.context("starting transaction")?;
    state::begin_locked(&mut tx, mode).await?;
    check_closed(&mut tx, month, today).await?;
    let day = month.first_day();
    sqlx::query!(
        "UPDATE population_changes
         SET counted_in = NULLIF(counted_in, $1), void_counted_in = NULLIF(void_counted_in, $1)
         WHERE $1 IN (counted_in, void_counted_in)",
        day
    )
    .execute(&mut *tx)
    .await
    .context("clearing the stamps of a month")?;
    sqlx::query!("DELETE FROM recap_people WHERE month = $1", day)
        .execute(&mut *tx)
        .await
        .context("deleting the people of a month")?;
    sqlx::query!("DELETE FROM recap_prints WHERE month = $1", day)
        .execute(&mut *tx)
        .await
        .context("deleting the prints of a month")?;
    sqlx::query!("DELETE FROM recap_months WHERE month = $1", day)
        .execute(&mut *tx)
        .await
        .context("deleting a month")?;
    let change = became(MonthState::Closed, MonthState::Open);
    record(&mut tx, actor, month, REOPENED_MONTH, vec![change]).await?;
    tx.commit().await.context("committing the reopening")?;
    Ok(())
}

/// Mark a closed month as Sent to the district, which is final. It has to be the
/// one that the User looked at, by the moment it was closed. The public shows its
/// figures from then on, so this returns the queued cache purge.
///
/// # Errors
/// 404 `month_not_found`; 409 `population_not_locked`, `month_not_closed`,
/// `month_sent`, or `month_changed` when it was closed again since; 422
/// `sent_date_invalid` or `validation_failed` (`note`); 403
/// `resident_data_mode_mismatch`.
pub async fn send(
    db: &PgPool,
    mode: Mode,
    actor: UserId,
    month: Month,
    input: SendInput,
    clock: Now,
) -> Result<i64, ApiError> {
    let mut errors = Vec::new();
    let note = free_text("note", input.note, NOTE_MAX, &mut errors);
    let mut tx = db.begin().await.context("starting transaction")?;
    state::begin_locked(&mut tx, mode).await?;
    if check_closed(&mut tx, month, clock.today).await? != input.closed_at {
        return Err(ApiError::Conflict("month_changed"));
    }
    valid(errors)?;
    // It is closed only after its last day.
    if input.sent_on <= month.last_day() || input.sent_on > clock.today {
        return Err(ApiError::Unprocessable("sent_date_invalid"));
    }
    sqlx::query!(
        "UPDATE recap_months
         SET state = $2, sent_on = $3, sent_note = $4, sent_at = $5, sent_by = $6
         WHERE month = $1",
        month.first_day(),
        MonthState::Sent.as_str(),
        input.sent_on,
        note,
        clock.at,
        actor.0,
    )
    .execute(&mut *tx)
    .await
    .context("marking a month as sent")?;
    // The note is free text, so the entry leaves it out.
    let changes = vec![
        became(MonthState::Closed, MonthState::Sent),
        FieldChange::plain("sent_on", Value::Null, input.sent_on.to_string().into()),
    ];
    record(&mut tx, actor, month, SENT_MONTH, changes).await?;
    let purge = writes::enqueue_purge(&mut tx).await?;
    tx.commit().await.context("committing the sending")?;
    Ok(purge)
}

/// Since when `month` is closed, which only then can be reopened or sent.
async fn check_closed(
    conn: &mut PgConnection,
    month: Month,
    today: Date,
) -> Result<OffsetDateTime, ApiError> {
    let stored = stored(conn).await?;
    match stored.iter().find(|stored| stored.month == month) {
        Some(stored) if stored.state == MonthState::Sent => Err(ApiError::Conflict("month_sent")),
        Some(stored) => Ok(stored.closed_at),
        None => {
            // It is open, or there is no such month.
            read(conn, month, today).await?;
            Err(ApiError::Conflict("month_not_closed"))
        }
    }
}

fn became(before: MonthState, after: MonthState) -> FieldChange {
    FieldChange::plain("state", before.as_str().into(), after.as_str().into())
}

/// Append an entry about a month. It concerns everyone, so it names nobody. The
/// Audit Log shows what changed but not the id, so the month is there too, as in
/// the entry of a print.
async fn record(
    conn: &mut PgConnection,
    actor: UserId,
    month: Month,
    summary: Summary,
    more: Vec<FieldChange>,
) -> anyhow::Result<()> {
    let day = month.first_day().to_string();
    let mut changes = vec![FieldChange::plain("month", Value::Null, day.into())];
    changes.extend(more);
    summaries::record(
        conn,
        summaries::Entry {
            actor,
            action: AuditAction::Update,
            object_type: "recap_month",
            object_id: month.to_string(),
            summary,
            changes,
            residents: &[],
        },
    )
    .await?;
    Ok(())
}
