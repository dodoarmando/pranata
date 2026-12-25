//! What a large print costs (D-87): the seconds it takes and the memory it
//! adds. Linux only. On one core, as on the small server:
//!
//! ```text
//! taskset -c 0 cargo run --release --example print_measure 2000
//! ```
//!
//! Every row is invented.

use std::time::Instant;

use anyhow::Context;
use pranata::print::{Layout, PART_ROWS, Paper, Print, PrintHead, Printer};
use serde_json::json;
use time::{Date, Month};

/// A row as long as a real one of book B.1.
fn row(number: usize) -> [String; 16] {
    let identity = format!("9999990101{number:06}");
    [
        number.to_string(),
        format!("WARGA CONTOH NOMOR {number}"),
        "L".to_owned(),
        "BK".to_owned(),
        "Sukamaju Contoh".to_owned(),
        "12-03-1980".to_owned(),
        "Islam".to_owned(),
        "SLTA/Sederajat".to_owned(),
        "Karyawan Swasta".to_owned(),
        "L".to_owned(),
        "WNI".to_owned(),
        "Jl. Melati 7 RT 003 RW 001".to_owned(),
        "AK".to_owned(),
        identity.clone(),
        identity,
        "-".to_owned(),
    ]
}

/// A line of `/proc/self/status`, in MB.
fn memory(field: &str) -> anyhow::Result<u64> {
    let status = std::fs::read_to_string("/proc/self/status")?;
    let kilobytes: u64 = status
        .lines()
        .find_map(|line| line.strip_prefix(field)?.split_whitespace().next())
        .with_context(|| format!("no {field} in /proc/self/status"))?
        .parse()?;
    Ok(kilobytes / 1024)
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let count: usize = std::env::args()
        .nth(1)
        .context("usage: print_measure <rows>")?
        .parse()?;
    let rows: Vec<_> = (1..=count).map(row).collect();
    let print = Print {
        layout: Layout::Sample,
        paper: Paper::default(),
        head: PrintHead {
            title: "Contoh Buku Induk Penduduk".to_owned(),
            subtitle: None,
            village: "Sukamaju Contoh".to_owned(),
            district: "Contoh Hilir".to_owned(),
            regency: "Kabupaten Contoh".to_owned(),
            printed_on: Date::from_calendar_date(2026, Month::December, 1)?,
            demo: true,
        },
        parts: rows
            .chunks(PART_ROWS)
            .map(|rows| json!({ "rows": rows }))
            .collect(),
    };
    let printer = Printer::new()?;
    let before = memory("VmRSS:")?;
    let start = Instant::now();
    let pdf = printer.render(print).await?;
    let seconds = start.elapsed().as_secs_f64();
    let added = memory("VmHWM:")?.saturating_sub(before);
    println!(
        "{count} rows: {seconds:.1} s, {added} MB added, {} KB of PDF",
        pdf.len() / 1024
    );
    Ok(())
}
