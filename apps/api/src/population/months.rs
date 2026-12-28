//! The months of the Monthly Recap (D-81, D-82) as the screens and the books
//! read them. An open month is computed from the facts as they stand; a stored
//! one is read as it was stored.

use anyhow::Context;
use serde::{Deserialize, Serialize};
use sqlx::{PgConnection, PgPool};
use time::Date;
use utoipa::ToSchema;

use super::{
    baseline::residents_now,
    families::snapshot,
    recap::{
        Balance, Month, MonthRecap,
        facts::{facts, first_open},
        recap,
        stored::{Counts, HamletRow, MonthContent, content, stored_content, total},
    },
    state,
};
use crate::{
    ApiError,
    content::{iso_date, iso_date_opt},
};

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

/// One month with its figures. It names nobody.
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
}

/// One month as it is read for a screen or a book.
pub(super) struct MonthRead {
    pub line: MonthLine,
    pub content: MonthContent,
    pub difference: Option<i64>,
}

/// A month that is closed or Sent.
struct Stored {
    month: Month,
    state: MonthState,
    sent_on: Option<Date>,
    closing: Balance,
}

impl Stored {
    fn line(&self, today: Date) -> MonthLine {
        MonthLine {
            month: self.month.first_day(),
            state: self.state,
            ended: self.month.last_day() < today,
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

    /// The first one can be closed once every one of `stored` is Sent. The
    /// Baseline is not among those and needs no sending.
    fn lines(&self, stored: &[Stored], today: Date) -> Vec<MonthLine> {
        let earlier_sent = stored.iter().all(|m| m.state == MonthState::Sent);
        let months = self.months.iter().enumerate();
        months
            .map(|(index, recap)| {
                let closing = total(recap.rows.values().map(Counts::from)).closing;
                let mut line = open_line(recap.month, Some(closing), today);
                if index == 0 && line.ended && earlier_sent && self.difference.is_none() {
                    line.can.push(MonthAction::Close);
                }
                line
            })
            .collect()
    }
}

/// An open month that allows nothing.
fn open_line(month: Month, closing: Option<Balance>, today: Date) -> MonthLine {
    MonthLine {
        month: month.first_day(),
        state: MonthState::Open,
        ended: month.last_day() < today,
        closing,
        sent_on: None,
        can: Vec::new(),
    }
}

/// The closed and Sent months, the earliest first.
async fn stored(conn: &mut PgConnection) -> anyhow::Result<Vec<Stored>> {
    sqlx::query!(
        "SELECT month, state, sent_on, recap -> 'total' -> 'closing' AS closing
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
        Ok(Stored {
            month: Month::of(row.month),
            state: match row.state.as_str() {
                "closed" => MonthState::Closed,
                "sent" => MonthState::Sent,
                other => anyhow::bail!("unknown stored state of a month {other}"),
            },
            sent_on: row.sent_on,
            closing: serde_json::from_value(closing).context("reading a stored closing")?,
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
    } = read(&mut tx, month, today).await?;
    Ok(MonthDetail {
        line,
        rows: content.rows,
        total: content.total,
        difference,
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
    })
}
