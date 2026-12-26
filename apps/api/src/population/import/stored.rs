//! What is recorded already of the people in a file.

use std::collections::{HashMap, HashSet};

use anyhow::Context;
use sqlx::PgConnection;
use time::Date;
use uuid::Uuid;

use super::{judge::Found, sheet::RawPerson, words::normalise};
use crate::ApiError;

/// A head recorded in an RT.
pub(super) struct StoredHead {
    birth_date: Option<Date>,
    pub(super) has_nik: bool,
}

/// What is recorded already of the people in a file.
pub(super) struct Stored {
    pub(super) cards: HashSet<String>,
    /// The Family of each NIK.
    pub(super) niks: HashMap<String, Uuid>,
    /// By RT and normalised name.
    heads: HashMap<(Uuid, String), Vec<StoredHead>>,
}

impl Stored {
    /// `rts` are those where the file has Families.
    pub(super) async fn read(
        conn: &mut PgConnection,
        people: &[RawPerson],
        rts: &[Uuid],
    ) -> Result<Self, ApiError> {
        let cards: Vec<String> = people
            .iter()
            .filter_map(|p| p.card_number.clone())
            .collect();
        let cards = sqlx::query_scalar!(
            r#"SELECT card_number AS "card_number!" FROM families WHERE card_number = ANY($1)"#,
            &cards
        )
        .fetch_all(&mut *conn)
        .await
        .context("looking for the card numbers")?;
        let niks: Vec<String> = people.iter().filter_map(|p| p.nik.clone()).collect();
        let niks = sqlx::query!(
            r#"SELECT nik AS "nik!", family_id FROM residents WHERE nik = ANY($1)"#,
            &niks
        )
        .fetch_all(&mut *conn)
        .await
        .context("looking for the NIKs")?;
        let mut heads: HashMap<_, Vec<_>> = HashMap::new();
        for head in sqlx::query!(
            r#"SELECT f.rt_id, r.name, r.birth_date, r.nik IS NOT NULL AS "has_nik!"
               FROM residents r JOIN families f ON f.id = r.family_id
               WHERE r.relationship = 'head' AND r.state = 'active' AND f.rt_id = ANY($1)"#,
            rts
        )
        .fetch_all(conn)
        .await
        .context("reading the heads")?
        {
            heads
                .entry((head.rt_id, normalise(&head.name)))
                .or_default()
                .push(StoredHead {
                    birth_date: head.birth_date,
                    has_nik: head.has_nik,
                });
        }
        Ok(Self {
            cards: cards.into_iter().collect(),
            niks: niks
                .into_iter()
                .map(|row| (row.nik, row.family_id))
                .collect(),
            heads,
        })
    }

    /// The heads in `rt` with the name and the birth date of `person`. Two
    /// unknown birth dates are the same.
    pub(super) fn namesakes(&self, rt: Uuid, person: &Found) -> impl Iterator<Item = &StoredHead> {
        let name = normalise(person.draft.name.as_deref().unwrap_or_default());
        let birth_date = person.birth_date;
        self.heads
            .get(&(rt, name))
            .into_iter()
            .flatten()
            .filter(move |head| head.birth_date == birth_date)
    }
}
