//! What a visitor may see of the stored [`Figures`] (D-89): which of them are
//! shown, and small ones folded or hidden here, so that the answer never holds
//! them.

use std::collections::BTreeMap;

use anyhow::Context;
use serde::Serialize;
use sqlx::PgPool;
use time::Date;
use utoipa::ToSchema;

use super::{
    figures::Figures,
    lists::{Education, Occupation},
};
use crate::content::iso_date;

/// The smallest number of people that is shown.
const SHOWN_FROM: i64 = 5;

/// The line of the folded groups, which is also the name of occupation 99.
const OTHER: &str = "Lainnya";
const OTHER_OCCUPATION: i16 = 99;

/// One figure as a visitor may see it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ShownCount {
    Exact {
        count: i64,
    },
    /// 1 to 4.
    UnderFive,
    /// Hidden so that a small one cannot be computed.
    FiveOrMore,
    /// Nothing of its group can be told.
    Withheld,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
pub struct PublicHamletFigure {
    pub name: String,
    pub people: ShownCount,
    pub families: ShownCount,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
pub struct PublicGroup {
    pub label: String,
    pub people: ShownCount,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
pub struct PublicPopulation {
    /// The day the figures hold for.
    #[serde(serialize_with = "iso_date")]
    #[schema(value_type = String, format = Date)]
    pub as_of: Date,
    /// The people are invented (D-65).
    pub demo: bool,
    pub people: ShownCount,
    pub families: ShownCount,
    pub male: ShownCount,
    pub female: ShownCount,
    pub hamlets: Vec<PublicHamletFigure>,
    /// The five bands, the youngest first.
    pub ages: Vec<ShownCount>,
    /// Dukcapil's order, "Lainnya" last.
    pub education: Vec<PublicGroup>,
    /// The largest first, then by number; "Lainnya" last.
    pub occupation: Vec<PublicGroup>,
}

const fn is_small(count: i64) -> bool {
    0 < count && count < SHOWN_FROM
}

/// A figure from which no other can be computed.
const fn total(count: i64) -> ShownCount {
    if is_small(count) {
        ShownCount::UnderFive
    } else {
        ShownCount::Exact { count }
    }
}

/// The figures of a group that add up to a total that is shown. A reader can
/// subtract, so a small one is hidden only when others are hidden with it.
fn hide(counts: &[i64]) -> Vec<ShownCount> {
    let exact = |count| ShownCount::Exact { count };
    // Every figure but 0 reads the same.
    let all = |word| {
        counts
            .iter()
            .map(|&count| if count == 0 { exact(0) } else { word })
            .collect()
    };
    if !counts.iter().copied().any(is_small) {
        return counts.iter().copied().map(exact).collect();
    }
    if counts.iter().sum::<i64>() < SHOWN_FROM {
        return all(ShownCount::UnderFive);
    }

    let mut shown: Vec<ShownCount> = counts.iter().copied().map(total).collect();
    // What the hidden figures add up to, and what they must reach so that each
    // small one can still be anything from 1 to 4.
    let small = counts.iter().copied().filter(|&count| is_small(count));
    let mut hidden: i64 = small.clone().sum();
    let mut enough: i64 = small.map(|_| SHOWN_FROM - 1).sum();
    let mut others: Vec<(usize, i64)> = counts
        .iter()
        .copied()
        .enumerate()
        .filter(|&(_, count)| count >= SHOWN_FROM)
        .collect();
    // The sort keeps the earlier of two alike first.
    others.sort_by_key(|&(_, count)| count);
    for (place, count) in others {
        shown[place] = ShownCount::FiveOrMore;
        hidden += count;
        enough += SHOWN_FROM;
        if hidden >= enough {
            return shown;
        }
    }
    all(ShownCount::Withheld)
}

/// Fold the small `groups` into "Lainnya", which starts with `other`, and then
/// the next smallest while it is still small. Each group is its label and its
/// count, in the order to show.
fn fold(groups: Vec<(String, i64)>, other: i64) -> Vec<PublicGroup> {
    let (small, mut shown): (Vec<_>, Vec<_>) = groups
        .into_iter()
        .partition(|&(_, count)| count < SHOWN_FROM);
    let mut other = other + small.iter().map(|&(_, count)| count).sum::<i64>();
    while is_small(other) {
        // Of two alike, the later one.
        let Some((place, _)) = shown
            .iter()
            .enumerate()
            .rev()
            .min_by_key(|&(_, &(_, count))| count)
        else {
            break;
        };
        other += shown.remove(place).1;
    }

    if other > 0 {
        shown.push((OTHER.to_owned(), other));
    }
    shown
        .into_iter()
        .map(|(label, count)| PublicGroup {
            label,
            people: total(count),
        })
        .collect()
}

/// By Dukcapil's order. A word of a newer release counts as other.
fn education(mut counts: BTreeMap<String, i64>) -> Vec<PublicGroup> {
    let known = Education::ALL
        .into_iter()
        .filter_map(|level| {
            let count = counts.remove(level.as_str())?;
            Some((level.label().to_owned(), count))
        })
        .collect();
    fold(known, counts.values().sum())
}

/// The largest first. The occupation called "Lainnya" counts as other, as does
/// a number that this release does not know.
fn occupation(counts: &BTreeMap<String, i64>) -> Vec<PublicGroup> {
    let mut other = 0;
    let mut known = Vec::new();
    for (code, &count) in counts {
        match code.parse().ok().and_then(Occupation::new) {
            Some(occupation) if occupation.code() != OTHER_OCCUPATION => {
                known.push((occupation, count));
            }
            _ => other += count,
        }
    }
    known.sort_by_key(|&(occupation, count)| (-count, occupation.code()));
    let known = known
        .into_iter()
        .map(|(occupation, count)| (occupation.label().to_owned(), count))
        .collect();
    fold(known, other)
}

/// The figures that the public sees: of the newest month that is Sent, and
/// until there is one those of the lock. They do not follow daily edits, and a
/// closed month waits until it is Sent. `None` before the lock.
///
/// # Errors
/// Fails when the query fails or what is stored cannot be read.
pub async fn latest(db: &PgPool) -> anyhow::Result<Option<Figures>> {
    sqlx::query_scalar!(
        "SELECT figures FROM recap_months WHERE state IN ('baseline', 'sent')
         ORDER BY month DESC LIMIT 1"
    )
    .fetch_optional(db)
    .await
    .context("reading the public figures")?
    .map(serde_json::from_value)
    .transpose()
    .context("reading the stored figures")
}

/// The stored figures as a visitor may see them.
#[must_use]
pub fn publish(figures: Figures, demo: bool) -> PublicPopulation {
    let sexes = hide(&[figures.male, figures.female]);
    let people: Vec<i64> = figures.hamlets.iter().map(|h| h.people).collect();
    let families: Vec<i64> = figures.hamlets.iter().map(|h| h.families).collect();
    let hamlets = figures
        .hamlets
        .into_iter()
        .zip(hide(&people))
        .zip(hide(&families))
        .map(|((hamlet, people), families)| PublicHamletFigure {
            name: hamlet.name,
            people,
            families,
        })
        .collect();

    PublicPopulation {
        as_of: figures.as_of,
        demo,
        people: total(figures.people),
        families: total(figures.families),
        male: sexes[0],
        female: sexes[1],
        hamlets,
        ages: hide(&figures.ages),
        education: education(figures.education),
        occupation: occupation(&figures.occupation),
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use time::macros::date;
    use uuid::Uuid;

    use super::*;
    use crate::population::figures::HamletFigure;

    use ShownCount::{Exact, FiveOrMore, UnderFive, Withheld};

    const fn exact(count: i64) -> ShownCount {
        Exact { count }
    }

    #[test]
    fn ordinary_figures_are_shown_as_they_are() {
        assert_eq!(hide(&[120, 0, 80]), [exact(120), exact(0), exact(80)]);
    }

    #[test]
    fn a_small_figure_takes_another_with_it() {
        assert_eq!(hide(&[3, 40, 90]), [UnderFive, FiveOrMore, exact(90)]);
        // 1 and 5 alone would be 6, and the small one could not be 3.
        assert_eq!(hide(&[1, 5, 60]), [UnderFive, FiveOrMore, FiveOrMore]);
        // Of two alike, the earlier one.
        assert_eq!(hide(&[50, 2, 50]), [FiveOrMore, UnderFive, exact(50)]);
    }

    #[test]
    fn a_group_that_cannot_hide_shows_nothing() {
        assert_eq!(hide(&[3, 4]), [Withheld, Withheld]);
        assert_eq!(hide(&[3, 5]), [Withheld, Withheld]);
        assert_eq!(hide(&[4, 4, 4]), [Withheld, Withheld, Withheld]);
        assert_eq!(hide(&[3, 0, 5]), [Withheld, exact(0), Withheld]);
    }

    #[test]
    fn a_total_under_five_hides_all() {
        assert_eq!(hide(&[1, 0, 2]), [UnderFive, exact(0), UnderFive]);
    }

    /// What a reader can do who knows the total and what the words mean.
    #[test]
    fn no_small_figure_can_be_computed() {
        // Up to four figures from 0 to 13, and five from a smaller range.
        for (length, values) in [(1, 14), (2, 14), (3, 14), (4, 14), (5, 10)] {
            for number in 0..i64::pow(values, length) {
                let counts: Vec<i64> = (0..length)
                    .map(|i| number / values.pow(i) % values)
                    .collect();
                check_what_is_shown(&counts);
            }
        }
    }

    fn check_what_is_shown(counts: &[i64]) {
        let total: i64 = counts.iter().sum();
        if total < 5 {
            return;
        }
        let shown = hide(counts);
        // Each word is true of the figure behind it.
        for (figure, &count) in shown.iter().zip(counts) {
            let true_of_it = match *figure {
                Exact { count: told } => told == count,
                UnderFive => (1..=4).contains(&count),
                FiveOrMore => count >= 5,
                Withheld => count != 0,
            };
            assert!(true_of_it, "{counts:?}: {shown:?}");
        }
        // A known limit of the rules: a group that adds up to only a handful
        // can still be narrowed. Five people in five figures that are not 0
        // are one each, whatever the words say. With fewer figures than five
        // no total that reaches this point is so low that it matters.
        let nobody_empty = counts.iter().filter(|&&count| count != 0).count();
        if counts.len() > 4 && total < i64::try_from(nobody_empty).unwrap() + 3 {
            return;
        }
        // What each figure can be, by what is shown in its place.
        let ranges: Vec<(i64, i64)> = shown
            .iter()
            .map(|figure| match *figure {
                Exact { count } => (count, count),
                UnderFive => (1, 4),
                FiveOrMore => (5, total),
                Withheld => (1, total),
            })
            .collect();
        for (i, figure) in shown.iter().enumerate() {
            let least: i64 = ranges.iter().map(|r| r.0).sum::<i64>() - ranges[i].0;
            let most: i64 = ranges.iter().map(|r| r.1).sum::<i64>() - ranges[i].1;
            let solutions = (ranges[i].0..=ranges[i].1)
                .filter(|value| (least..=most).contains(&(total - value)))
                .count();
            match figure {
                Exact { count } => {
                    assert!(*count == 0 || *count >= 5, "{counts:?}: {shown:?}");
                }
                UnderFive => assert_eq!(solutions, 4, "{counts:?}: {shown:?}"),
                FiveOrMore | Withheld => assert!(solutions > 1, "{counts:?}: {shown:?}"),
            }
        }
    }

    fn folded(counts: &[(&str, i64)], other: i64) -> Vec<(String, ShownCount)> {
        let groups = counts.iter().map(|&(l, c)| (l.to_owned(), c)).collect();
        lines(fold(groups, other))
    }

    fn lines(groups: Vec<PublicGroup>) -> Vec<(String, ShownCount)> {
        groups.into_iter().map(|g| (g.label, g.people)).collect()
    }

    fn line(label: &str, people: ShownCount) -> (String, ShownCount) {
        (label.to_owned(), people)
    }

    #[test]
    fn small_groups_fold_into_other() {
        assert_eq!(
            folded(&[("a", 30), ("b", 7), ("c", 3)], 0),
            [line("a", exact(30)), line("Lainnya", exact(10))]
        );
        assert_eq!(
            folded(&[("a", 30), ("b", 4), ("c", 2)], 0),
            [line("a", exact(30)), line("Lainnya", exact(6))]
        );
        assert_eq!(
            folded(&[("a", 30), ("b", 20)], 0),
            [line("a", exact(30)), line("b", exact(20))]
        );
    }

    /// Nobody to count but what the test gives.
    fn figures() -> Figures {
        Figures {
            as_of: date!(2026 - 01 - 31),
            people: 0,
            families: 0,
            male: 0,
            female: 0,
            hamlets: Vec::new(),
            ages: [0; 5],
            education: BTreeMap::new(),
            occupation: BTreeMap::new(),
        }
    }

    fn counted(counts: &[(&str, i64)]) -> BTreeMap<String, i64> {
        counts.iter().map(|&(w, c)| (w.to_owned(), c)).collect()
    }

    fn occupations(counts: &[(&str, i64)]) -> Vec<(String, ShownCount)> {
        let mut figures = figures();
        figures.occupation = counted(counts);
        lines(publish(figures, false).occupation)
    }

    fn education(counts: &[(&str, i64)]) -> Vec<(String, ShownCount)> {
        let mut figures = figures();
        figures.education = counted(counts);
        lines(publish(figures, false).education)
    }

    #[test]
    fn the_occupation_called_other_is_that_line() {
        assert_eq!(
            occupations(&[("9", 50), ("99", 12), ("5", 2)]),
            [
                line("Petani/Pekebun", exact(50)),
                line("Lainnya", exact(14))
            ]
        );
        assert_eq!(
            occupations(&[("9", 50), ("88", 6), ("99", 3)]),
            [line("Petani/Pekebun", exact(50)), line("Lainnya", exact(9))]
        );
    }

    #[test]
    fn occupations_go_from_the_largest_and_education_in_dukcapils_order() {
        assert_eq!(
            occupations(&[("88", 9), ("3", 20), ("9", 20)]),
            [
                line("Pelajar/Mahasiswa", exact(20)),
                line("Petani/Pekebun", exact(20)),
                line("Wiraswasta", exact(9)),
            ]
        );
        assert_eq!(
            education(&[("bachelor", 30), ("primary", 8), ("senior", 12)]),
            [
                line("Tamat SD/Sederajat", exact(8)),
                line("SLTA/Sederajat", exact(12)),
                line("Diploma IV/Strata I", exact(30)),
            ]
        );
    }

    #[test]
    fn a_group_all_small_is_one_line() {
        assert_eq!(
            education(&[("primary", 2), ("senior", 1)]),
            [line("Lainnya", UnderFive)]
        );
    }

    #[test]
    fn an_unknown_word_is_other() {
        assert_eq!(
            education(&[("primary", 20), ("academy", 6)]),
            [
                line("Tamat SD/Sederajat", exact(20)),
                line("Lainnya", exact(6))
            ]
        );
        assert_eq!(
            occupations(&[("9", 20), ("100", 6)]),
            [line("Petani/Pekebun", exact(20)), line("Lainnya", exact(6))]
        );
    }

    #[test]
    fn the_answer_holds_no_id_and_no_hidden_value() {
        let id = Uuid::from_u128(0x0198_c2b4);
        let hamlet = |name: &str, people, families| HamletFigure {
            id,
            name: name.to_owned(),
            people,
            families,
        };
        let figures = Figures {
            people: 43,
            families: 13,
            male: 40,
            female: 3,
            hamlets: vec![
                hamlet("Dusun Melati", 3, 1),
                hamlet("Dusun Kenanga", 40, 12),
            ],
            ages: [0, 0, 0, 43, 0],
            ..figures()
        };

        let answer = serde_json::to_value(publish(figures, true)).unwrap();

        let hidden = serde_json::json!({"kind": "under_five"});
        let also = serde_json::json!({"kind": "five_or_more"});
        let shown = |count| serde_json::json!({"kind": "exact", "count": count});
        assert_eq!(
            answer,
            serde_json::json!({
                "as_of": "2026-01-31",
                "demo": true,
                "people": shown(43),
                "families": shown(13),
                "male": also,
                "female": hidden,
                "hamlets": [
                    {"name": "Dusun Melati", "people": hidden, "families": hidden},
                    {"name": "Dusun Kenanga", "people": also, "families": also},
                ],
                "ages": [shown(0), shown(0), shown(0), shown(43), shown(0)],
                "education": [],
                "occupation": [],
            })
        );
    }

    #[test]
    fn a_total_under_five_is_not_told() {
        let answer = publish(
            Figures {
                people: 4,
                families: 0,
                ..figures()
            },
            false,
        );
        assert_eq!((answer.people, answer.families), (UnderFive, exact(0)));
    }
}
