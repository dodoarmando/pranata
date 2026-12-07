//! What follows from the amounts (D-27, D-39): totals, shares, overruns and
//! decreases. Pure; nothing here reads the database.

use serde::Serialize;
use utoipa::ToSchema;

use super::amounts::Amounts;

/// The totals of one set of amounts, in rupiah.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
pub struct Totals {
    pub income: i64,
    pub spending: i64,
    /// Income minus spending; negative for a deficit.
    pub surplus: i64,
    /// Receipts minus expenditures; may be negative.
    pub net_financing: i64,
    /// Surplus plus net financing (`SiLPA`).
    pub remaining: i64,
}

/// The totals of `a`.
///
/// # Panics
/// Never for amounts within `MAX_AMOUNT`: fourteen of them sum far inside `i64`.
#[must_use]
pub fn totals(a: &Amounts) -> Totals {
    const BOUND: &str = "amounts within MAX_AMOUNT sum inside i64";
    let (i, s, f) = (&a.income, &a.spending, &a.financing);
    let sum = |parts: &[i64]| {
        parts
            .iter()
            .try_fold(0_i64, |total, part| total.checked_add(*part))
            .expect(BOUND)
    };
    let income = sum(&[
        i.pad,
        i.dana_desa,
        i.tax_share,
        i.add,
        i.province_aid,
        i.regency_aid,
        i.other,
    ]);
    let spending = sum(&[
        s.governance,
        s.development,
        s.community,
        s.empowerment,
        s.emergency,
    ]);
    let surplus = income.checked_sub(spending).expect(BOUND);
    let net_financing = f.receipts.checked_sub(f.expenditures).expect(BOUND);
    Totals {
        income,
        spending,
        surplus,
        net_financing,
        remaining: surplus.checked_add(net_financing).expect(BOUND),
    }
}

/// `part` as basis points of `whole` (hundredths of a percent), rounded half
/// up; `None` when `whole` is zero or the result leaves `i64`. For amounts
/// from zero up, as every line is.
#[must_use]
pub fn basis_points(part: i64, whole: i64) -> Option<i64> {
    if whole == 0 {
        return None;
    }
    // 128 bits: an amount of 10^15 times 10 000 does not fit in 64.
    let (part, whole) = (i128::from(part), i128::from(whole));
    let value = (part * 20_000 + whole).div_euclid(whole * 2);
    i64::try_from(value).ok()
}

/// The keys of the lines where the realisation exceeds the budget.
#[must_use]
pub fn overruns(budget: &Amounts, real: &Amounts) -> Vec<&'static str> {
    lines_where(budget, real, |budget, real| real > budget)
}

/// The keys of the lines where cumulative Semester II is below Semester I.
#[must_use]
pub fn decreases(first: &Amounts, second: &Amounts) -> Vec<&'static str> {
    lines_where(first, second, |first, second| second < first)
}

/// The keys of the lines where `test(left, right)` holds.
fn lines_where(
    left: &Amounts,
    right: &Amounts,
    test: impl Fn(i64, i64) -> bool,
) -> Vec<&'static str> {
    left.lines()
        .into_iter()
        .zip(right.lines())
        .filter(|((_, l), (_, r))| test(*l, *r))
        .map(|((key, _), _)| key)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::super::amounts::{Financing, Income, MAX_AMOUNT, Spending};
    use super::*;

    fn prototype_year() -> Amounts {
        Amounts {
            income: Income {
                pad: 120_000_000,
                dana_desa: 1_200_000_000,
                add: 800_000_000,
                other: 300_000_000,
                ..Income::default()
            },
            spending: Spending {
                governance: 792_000_000,
                development: 1_000_000_000,
                community: 200_000_000,
                empowerment: 385_000_000,
                emergency: 0,
            },
            financing: Financing {
                receipts: 45_000_000,
                expenditures: 0,
            },
        }
    }

    #[test]
    fn totals_of_the_prototype_year() {
        let t = totals(&prototype_year());
        assert_eq!(t.income, 2_420_000_000);
        assert_eq!(t.spending, 2_377_000_000);
        assert_eq!(t.surplus, 43_000_000);
        assert_eq!(t.net_financing, 45_000_000);
        assert_eq!(t.remaining, 88_000_000);
    }

    #[test]
    fn deficit_is_negative() {
        let mut a = prototype_year();
        a.spending.emergency = 100_000_000;
        a.financing.expenditures = 50_000_000;
        let t = totals(&a);
        assert_eq!(t.surplus, -57_000_000);
        assert_eq!(t.net_financing, -5_000_000);
        assert_eq!(t.remaining, -62_000_000);
    }

    #[test]
    fn basis_points_round_half_up() {
        assert_eq!(basis_points(792, 2377), Some(3332));
        // 1/20 000 is half a basis point, 3/20 000 one and a half: halves go up.
        assert_eq!(basis_points(1, 20_000), Some(1));
        assert_eq!(basis_points(3, 20_000), Some(2));
        assert_eq!(basis_points(1, 30_000), Some(0));
        assert_eq!(basis_points(0, 5), Some(0));
        assert_eq!(basis_points(5, 5), Some(10_000));
    }

    #[test]
    fn basis_points_of_zero_whole_is_none() {
        assert_eq!(basis_points(10, 0), None);
        assert_eq!(basis_points(0, 0), None);
    }

    #[test]
    fn overrun_lists_the_line() {
        let budget = prototype_year();
        let mut real = prototype_year();
        real.income.pad += 1;
        real.spending.governance += 5;
        real.spending.community -= 5;
        assert_eq!(
            overruns(&budget, &real),
            ["income.pad", "spending.governance"]
        );
        assert_eq!(overruns(&budget, &budget), Vec::<&str>::new());
    }

    #[test]
    fn semester_two_below_one_is_a_decrease() {
        let first = prototype_year();
        let mut second = prototype_year();
        second.income.dana_desa -= 1;
        second.spending.governance += 10;
        assert_eq!(decreases(&first, &second), ["income.dana_desa"]);
        assert_eq!(decreases(&first, &first), Vec::<&str>::new());
    }

    #[test]
    fn max_amounts_do_not_overflow() {
        let a = Amounts::from_values([MAX_AMOUNT; 14]);
        let t = totals(&a);
        assert_eq!(t.income, 7 * MAX_AMOUNT);
        assert_eq!(t.spending, 5 * MAX_AMOUNT);
        assert_eq!(t.surplus, 2 * MAX_AMOUNT);
        assert_eq!(t.net_financing, 0);
        assert_eq!(t.remaining, 2 * MAX_AMOUNT);
        // The product inside the percentage needs more than 64 bits.
        assert_eq!(basis_points(MAX_AMOUNT, MAX_AMOUNT), Some(10_000));
        assert_eq!(basis_points(MAX_AMOUNT, 7 * MAX_AMOUNT), Some(1429));
    }
}
