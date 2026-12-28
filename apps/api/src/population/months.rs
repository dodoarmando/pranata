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
        facts::facts,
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
    /// How many there are at its end, or now.
    pub closing: Balance,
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

/// Every month since the lock, as they stand at one moment.
struct Months {
    today: Date,
    stored: Vec<Stored>,
    open: Vec<MonthRecap>,
    /// See [`MonthDetail::difference`].
    difference: Option<i64>,
}

impl Months {
    /// None before the lock.
    async fn read(conn: &mut PgConnection, today: Date) -> Result<Self, ApiError> {
        if !state::is_locked(conn).await? {
            return Ok(Self {
                today,
                stored: Vec::new(),
                open: Vec::new(),
                difference: None,
            });
        }
        let facts = facts(conn).await?;
        let open = recap(&facts, Month::of(today)).context("computing the open months")?;
        let difference = match open.last() {
            Some(newest) => difference(conn, newest).await?,
            None => None,
        };
        Ok(Self {
            today,
            stored: stored(conn).await?,
            open,
            difference,
        })
    }

    /// The latest first.
    fn lines(&self) -> Vec<MonthLine> {
        let ended = |month: Month| month.last_day() < self.today;
        let stored = self.stored.iter().map(|month| MonthLine {
            month: month.month.first_day(),
            state: month.state,
            ended: ended(month.month),
            closing: month.closing,
            sent_on: month.sent_on,
            can: match month.state {
                MonthState::Closed => vec![MonthAction::Reopen, MonthAction::Send],
                MonthState::Open | MonthState::Sent => Vec::new(),
            },
        });
        // The Baseline is not among the stored months and needs no sending.
        let earlier_sent = self.stored.iter().all(|m| m.state == MonthState::Sent);
        let open = self.open.iter().enumerate().map(|(index, recap)| {
            let closes =
                index == 0 && ended(recap.month) && earlier_sent && self.difference.is_none();
            MonthLine {
                month: recap.month.first_day(),
                state: MonthState::Open,
                ended: ended(recap.month),
                closing: total(recap.rows.values().map(Counts::from)).closing,
                sent_on: None,
                can: closes.then_some(MonthAction::Close).into_iter().collect(),
            }
        });
        let mut lines: Vec<MonthLine> = stored.chain(open).collect();
        lines.reverse();
        lines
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
/// one that counts something, the latest first. None before the lock.
///
/// # Errors
/// Fails when a query fails or the facts contradict each other.
pub async fn list(db: &PgPool, today: Date) -> Result<Vec<MonthLine>, ApiError> {
    let mut tx = snapshot(db).await?;
    Ok(Months::read(&mut tx, today).await?.lines())
}

/// One month with its figures.
///
/// # Errors
/// 404 `month_not_found` for a month that [`list`] does not have.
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
/// was stored after that.
///
/// # Errors
/// As [`get`].
pub(super) async fn read(
    conn: &mut PgConnection,
    month: Month,
    today: Date,
) -> Result<MonthRead, ApiError> {
    let months = Months::read(conn, today).await?;
    let line = months
        .lines()
        .into_iter()
        .find(|line| line.month == month.first_day())
        .ok_or(ApiError::NotFound("month_not_found"))?;
    let (content, difference) = match months.open.iter().find(|open| open.month == month) {
        Some(open) => {
            let is_newest = months.open.last().is_some_and(|last| last.month == month);
            let difference = months.difference.filter(|_| is_newest);
            (content(conn, open).await?, difference)
        }
        None => (stored_content(conn, month).await?, None),
    };
    Ok(MonthRead {
        line,
        content,
        difference,
    })
}
