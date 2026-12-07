//! The fourteen amounts of a budget or a realisation, in whole rupiah (D-27).

use serde::{Deserialize, Serialize};
use serde_json::Number;
use utoipa::ToSchema;

use crate::{FieldError, writes::invalid};

/// The largest amount accepted: 10^15 rupiah. Any sum of fourteen of them
/// stays far inside `i64`.
pub const MAX_AMOUNT: i64 = 1_000_000_000_000_000;

/// Income by source (Pendapatan), in rupiah.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct Income {
    /// Pendapatan Asli Desa.
    pub pad: i64,
    /// Dana Desa.
    pub dana_desa: i64,
    /// Bagi hasil pajak dan retribusi.
    pub tax_share: i64,
    /// Alokasi Dana Desa.
    pub add: i64,
    /// Bantuan keuangan provinsi.
    pub province_aid: i64,
    /// Bantuan keuangan kabupaten.
    pub regency_aid: i64,
    /// Pendapatan lain-lain.
    pub other: i64,
}

/// Spending by bidang (Belanja), in rupiah.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct Spending {
    /// Penyelenggaraan pemerintahan desa.
    pub governance: i64,
    /// Pelaksanaan pembangunan desa.
    pub development: i64,
    /// Pembinaan kemasyarakatan.
    pub community: i64,
    /// Pemberdayaan masyarakat.
    pub empowerment: i64,
    /// Penanggulangan bencana, darurat dan mendesak.
    pub emergency: i64,
}

/// Financing (Pembiayaan), in rupiah.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct Financing {
    /// Penerimaan pembiayaan.
    pub receipts: i64,
    /// Pengeluaran pembiayaan.
    pub expenditures: i64,
}

/// The amounts of one budget version or one realisation.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct Amounts {
    pub income: Income,
    pub spending: Spending,
    pub financing: Financing,
}

/// Number of amount lines.
pub const LINES: usize = 14;

impl Amounts {
    /// Every line with its key, in storage order. The keys name the lines in
    /// field errors, warnings and the audit diff.
    #[must_use]
    pub fn lines(&self) -> [(&'static str, i64); LINES] {
        let (i, s, f) = (&self.income, &self.spending, &self.financing);
        [
            ("income.pad", i.pad),
            ("income.dana_desa", i.dana_desa),
            ("income.tax_share", i.tax_share),
            ("income.add", i.add),
            ("income.province_aid", i.province_aid),
            ("income.regency_aid", i.regency_aid),
            ("income.other", i.other),
            ("spending.governance", s.governance),
            ("spending.development", s.development),
            ("spending.community", s.community),
            ("spending.empowerment", s.empowerment),
            ("spending.emergency", s.emergency),
            ("financing.receipts", f.receipts),
            ("financing.expenditures", f.expenditures),
        ]
    }

    /// The amounts in storage order.
    #[must_use]
    pub fn values(&self) -> [i64; LINES] {
        self.lines().map(|(_, value)| value)
    }

    /// Build from amounts in storage order.
    #[must_use]
    pub const fn from_values(v: [i64; LINES]) -> Self {
        Self {
            income: Income {
                pad: v[0],
                dana_desa: v[1],
                tax_share: v[2],
                add: v[3],
                province_aid: v[4],
                regency_aid: v[5],
                other: v[6],
            },
            spending: Spending {
                governance: v[7],
                development: v[8],
                community: v[9],
                empowerment: v[10],
                emergency: v[11],
            },
            financing: Financing {
                receipts: v[12],
                expenditures: v[13],
            },
        }
    }
}

/// Income as an Administrator submits it: every amount a JSON number, read
/// and checked by [`AmountsInput::validate`] so every bad line is reported.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct IncomeInput {
    #[schema(value_type = i64)]
    pub pad: Number,
    #[schema(value_type = i64)]
    pub dana_desa: Number,
    #[schema(value_type = i64)]
    pub tax_share: Number,
    #[schema(value_type = i64)]
    pub add: Number,
    #[schema(value_type = i64)]
    pub province_aid: Number,
    #[schema(value_type = i64)]
    pub regency_aid: Number,
    #[schema(value_type = i64)]
    pub other: Number,
}

/// Spending as submitted; see [`IncomeInput`].
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct SpendingInput {
    #[schema(value_type = i64)]
    pub governance: Number,
    #[schema(value_type = i64)]
    pub development: Number,
    #[schema(value_type = i64)]
    pub community: Number,
    #[schema(value_type = i64)]
    pub empowerment: Number,
    #[schema(value_type = i64)]
    pub emergency: Number,
}

/// Financing as submitted; see [`IncomeInput`].
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct FinancingInput {
    #[schema(value_type = i64)]
    pub receipts: Number,
    #[schema(value_type = i64)]
    pub expenditures: Number,
}

/// The amounts as submitted: whole rupiah from 0 to 10^15, each line.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct AmountsInput {
    pub income: IncomeInput,
    pub spending: SpendingInput,
    pub financing: FinancingInput,
}

/// Read one amount, or say why it is not one.
fn read(number: &Number) -> Result<i64, &'static str> {
    if let Some(value) = number.as_i64() {
        return check(value);
    }
    if number.as_u64().is_some() {
        return Err("amount_too_large");
    }
    // A float: whole values such as `1500.0` are fine, a fraction is not.
    let value = number.as_f64().ok_or("amount_not_whole")?;
    if value.fract() != 0.0 {
        return Err("amount_not_whole");
    }
    if value < 0.0 {
        return Err("amount_negative");
    }
    if value > 1.0e15 {
        return Err("amount_too_large");
    }
    #[allow(clippy::cast_possible_truncation)]
    check(value as i64)
}

fn check(value: i64) -> Result<i64, &'static str> {
    if value < 0 {
        Err("amount_negative")
    } else if value > MAX_AMOUNT {
        Err("amount_too_large")
    } else {
        Ok(value)
    }
}

impl AmountsInput {
    /// The checked amounts.
    ///
    /// # Errors
    /// Every bad line, as a field `{prefix}.{group}.{line}` with the code
    /// `amount_not_whole`, `amount_negative` or `amount_too_large`.
    pub fn validate(&self, prefix: &str) -> Result<Amounts, Vec<FieldError>> {
        let (i, s, f) = (&self.income, &self.spending, &self.financing);
        let numbers = [
            ("income.pad", &i.pad),
            ("income.dana_desa", &i.dana_desa),
            ("income.tax_share", &i.tax_share),
            ("income.add", &i.add),
            ("income.province_aid", &i.province_aid),
            ("income.regency_aid", &i.regency_aid),
            ("income.other", &i.other),
            ("spending.governance", &s.governance),
            ("spending.development", &s.development),
            ("spending.community", &s.community),
            ("spending.empowerment", &s.empowerment),
            ("spending.emergency", &s.emergency),
            ("financing.receipts", &f.receipts),
            ("financing.expenditures", &f.expenditures),
        ];
        let mut values = [0; LINES];
        let mut errors = Vec::new();
        for (slot, (key, number)) in values.iter_mut().zip(numbers) {
            match read(number) {
                Ok(value) => *slot = value,
                Err(code) => errors.push(invalid(&format!("{prefix}.{key}"), code)),
            }
        }
        if errors.is_empty() {
            Ok(Amounts::from_values(values))
        } else {
            Err(errors)
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn input(overrides: &[(&str, serde_json::Value)]) -> AmountsInput {
        let mut body = json!({
            "income": {"pad": 1, "dana_desa": 2, "tax_share": 3, "add": 4,
                       "province_aid": 5, "regency_aid": 6, "other": 7},
            "spending": {"governance": 8, "development": 9, "community": 10,
                         "empowerment": 11, "emergency": 12},
            "financing": {"receipts": 13, "expenditures": 14},
        });
        for (key, value) in overrides {
            let (group, line) = key.split_once('.').unwrap();
            body[group][line] = value.clone();
        }
        serde_json::from_value(body).unwrap()
    }

    #[test]
    fn lines_follow_storage_order() {
        let amounts = input(&[]).validate("amounts").unwrap();
        let values: Vec<i64> = (1..=14).collect();
        assert_eq!(amounts.values().to_vec(), values);
        assert_eq!(amounts.lines()[0].0, "income.pad");
        assert_eq!(Amounts::from_values(amounts.values()), amounts);
    }

    #[test]
    fn every_bad_line_is_reported_with_its_path() {
        let errors = input(&[
            ("income.pad", json!(1.5)),
            ("income.add", json!(-1)),
            ("spending.emergency", json!(1_000_000_000_000_001_i64)),
            ("financing.receipts", json!(1.0e30)),
            ("income.other", json!(-0.5)),
        ])
        .validate("amounts")
        .unwrap_err();
        let pairs: Vec<(&str, &str)> = errors
            .iter()
            .map(|e| (e.field.as_str(), e.code.as_str()))
            .collect();
        assert_eq!(
            pairs,
            [
                ("amounts.income.pad", "amount_not_whole"),
                ("amounts.income.add", "amount_negative"),
                ("amounts.income.other", "amount_not_whole"),
                ("amounts.spending.emergency", "amount_too_large"),
                ("amounts.financing.receipts", "amount_too_large"),
            ]
        );
    }

    #[test]
    fn the_bounds_are_inclusive_and_whole_floats_pass() {
        let amounts = input(&[
            ("income.pad", json!(0)),
            ("income.add", json!(1_000_000_000_000_000_i64)),
            ("income.other", json!(1500.0)),
        ])
        .validate("amounts")
        .unwrap();
        assert_eq!(amounts.income.add, MAX_AMOUNT);
        assert_eq!(amounts.income.other, 1500);
    }
}
