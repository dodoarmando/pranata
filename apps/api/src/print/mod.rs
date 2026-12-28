//! PDFs rendered by the API with an embedded Typst (D-85). A print is laid out
//! in parts and the parts are joined, because one long table needs more memory
//! than the small server has (D-87, ADR 0012).

mod join;
mod world;

use std::{sync::Arc, time::Duration};

use anyhow::Context;
use axum::{
    http::{HeaderValue, header},
    response::{IntoResponse, Response},
};
use bytes::Bytes;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sqlx::PgPool;
use time::Date;
use tokio::sync::Semaphore;
use typst_layout::PagedDocument;
use typst_pdf::PdfOptions;
use utoipa::ToSchema;

use crate::error::ApiError;
use world::{PrintWorld, Shelf};

/// The most table rows a part may hold.
pub const PART_ROWS: usize = 250;

/// How long a print waits for the one before it.
const TURN_WAIT: Duration = Duration::from_secs(60);

/// The data of a print of table rows, as `{"rows": [...]}` in parts of at most
/// [`PART_ROWS`]. An empty list is one part without rows, so that its print
/// still has a head.
pub fn parts_of<T: Serialize>(rows: &[T]) -> Vec<Value> {
    parts_of_at_most(PART_ROWS, rows)
}

/// As [`parts_of`], with fewer rows in a part, for a layout that adds some.
pub(crate) fn parts_of_at_most<T: Serialize>(most: usize, rows: &[T]) -> Vec<Value> {
    let part = |rows: &[T]| json!({ "rows": rows });
    if rows.is_empty() {
        return vec![part(rows)];
    }
    rows.chunks(most).map(part).collect()
}

/// The data of a print made of blocks that stay together, such as a Family
/// each, as `{"blocks": [...]}`, in the parts of [`blocks_in_parts`].
pub fn parts_of_blocks<T: Serialize>(blocks: &[T], rows: impl Fn(&T) -> usize) -> Vec<Value> {
    blocks_in_parts(PART_ROWS, blocks, rows)
        .into_iter()
        .map(|blocks| json!({ "blocks": blocks }))
        .collect()
}

/// Whole blocks fill a part until the next would pass `most` rows, counting what
/// `rows` says each holds. A block larger than that has a part to itself. As
/// with [`parts_of`], an empty list is one part.
pub(crate) fn blocks_in_parts<T>(
    most: usize,
    blocks: &[T],
    rows: impl Fn(&T) -> usize,
) -> Vec<&[T]> {
    let mut parts = Vec::new();
    let (mut start, mut held) = (0, 0);
    for (index, block) in blocks.iter().enumerate() {
        let more = rows(block);
        if index > start && held + more > most {
            parts.push(&blocks[start..index]);
            (start, held) = (index, 0);
        }
        held += more;
    }
    parts.push(&blocks[start..]);
    parts
}

/// Which file under `layouts/` draws the print.
#[derive(Debug, Clone, Copy)]
pub enum Layout {
    Sample,
    /// One RT's Families, for its head to check on paper.
    CheckList,
    /// The Residents a filter finds.
    ResidentList,
    /// One Resident's data and what was done with it.
    ResidentRecord,
    /// The Monthly Recap, B.3.
    Recap,
    /// The Mutation Register, B.2.
    Mutations,
    /// The Resident Register, B.1.
    Register,
    /// The Temporary Stay Register, B.4.
    Stays,
    /// Asks for a font that is not there.
    #[cfg(test)]
    Warns,
    /// Has one page more once the total is known.
    #[cfg(test)]
    Uneven,
}

impl Layout {
    fn source(self) -> &'static str {
        match self {
            Self::Sample => include_str!("layouts/sample.typ"),
            Self::CheckList => include_str!("layouts/check-list.typ"),
            Self::ResidentList => include_str!("layouts/resident-list.typ"),
            Self::ResidentRecord => include_str!("layouts/resident-record.typ"),
            Self::Recap => include_str!("layouts/recap.typ"),
            Self::Mutations => include_str!("layouts/mutations.typ"),
            Self::Register => include_str!("layouts/register.typ"),
            Self::Stays => include_str!("layouts/stays.typ"),
            #[cfg(test)]
            Self::Warns => r#"#text(font: "Rahasia")[a]"#,
            #[cfg(test)]
            Self::Uneven => r#"#if json("/head.json").total_pages > 0 [a #pagebreak() b] else [a]"#,
        }
    }
}

/// The size of the paper; each layout fixes its own orientation.
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum Paper {
    #[default]
    F4,
    A4,
}

impl Paper {
    /// The short and the long side in millimetres.
    fn sides(self) -> (u16, u16) {
        match self {
            Self::F4 => (215, 330),
            Self::A4 => (210, 297),
        }
    }
}

/// One document to print.
pub struct Print {
    pub layout: Layout,
    pub paper: Paper,
    /// Title, Village, district, regency, print date: the same on every page.
    pub head: PrintHead,
    /// The data of each part, at most [`PART_ROWS`] table rows in one; see
    /// [`parts_of`].
    pub parts: Vec<serde_json::Value>,
}

/// What a print says about itself.
#[derive(Debug, Clone)]
pub struct PrintHead {
    pub title: String,
    pub subtitle: Option<String>,
    pub village: String,
    pub district: String,
    pub regency: String,
    pub printed_on: Date,
    /// The Installation holds invented data, and every page says so.
    pub demo: bool,
    /// Its figures can still change, and every page says so.
    pub draft: bool,
}

/// The one print engine of the server. Clones share its one turn.
#[derive(Clone)]
pub struct Printer {
    turn: Arc<Semaphore>,
    shelf: Arc<Shelf>,
}

impl Printer {
    /// Read the bundled fonts.
    ///
    /// # Errors
    /// Fails when a bundled font does not load.
    pub fn new() -> anyhow::Result<Self> {
        Ok(Self {
            turn: Arc::new(Semaphore::new(1)),
            shelf: Arc::new(Shelf::new()?),
        })
    }

    /// The print as a PDF. One print is rendered at a time.
    ///
    /// # Errors
    /// `Unavailable` (`print_busy`) when the turn does not come within 60
    /// seconds, `Internal` when the layout does not accept the data.
    pub async fn render(&self, print: Print) -> Result<Bytes, ApiError> {
        let engine = Arc::clone(&self.shelf);
        let pdf = self.in_turn(move || typeset(&engine, &print)).await??;
        Ok(pdf.into())
    }

    /// Run `job` off the async threads once it is its turn.
    async fn in_turn<T: Send + 'static>(
        &self,
        job: impl FnOnce() -> T + Send + 'static,
    ) -> Result<T, ApiError> {
        let turn = tokio::time::timeout(TURN_WAIT, Arc::clone(&self.turn).acquire_owned())
            .await
            .map_err(|_| ApiError::Unavailable("print_busy"))?
            .context("waiting for the printer")?;
        // The job holds the turn, not the request: a client that goes away
        // must not let a second print start beside the first.
        let done = tokio::task::spawn_blocking(move || {
            let _turn = turn;
            job()
        })
        .await
        .context("running a print")?;
        Ok(done)
    }
}

/// Lay out every part twice, first to count the pages of the whole document,
/// then with the numbers on them, and join the parts.
fn typeset(shelf: &Shelf, print: &Print) -> anyhow::Result<Vec<u8>> {
    anyhow::ensure!(!print.parts.is_empty(), "a print without a part");
    let mut counted = Vec::with_capacity(print.parts.len());
    for (index, part) in print.parts.iter().enumerate() {
        let head = head_data(print, index, 1, 0);
        counted.push(compile(shelf, print.layout, &head, part)?.pages().len());
        comemo::evict(0);
    }
    let total_pages = counted.iter().sum();
    let mut first_page = 1;
    let mut pdfs = Vec::with_capacity(print.parts.len());
    for ((index, part), counted) in print.parts.iter().enumerate().zip(counted) {
        let head = head_data(print, index, first_page, total_pages);
        let document = compile(shelf, print.layout, &head, part)?;
        // Otherwise the numbers printed on the pages would be wrong.
        let pages = document.pages().len();
        anyhow::ensure!(
            pages == counted,
            "a part has {pages} pages where {counted} were counted"
        );
        first_page += pages;
        // Tags are the largest part of a long table's memory, and a print is
        // read on paper.
        let options = PdfOptions {
            tagged: false,
            ..PdfOptions::default()
        };
        pdfs.push(
            typst_pdf::pdf(&document, &options)
                .map_err(|errors| diagnosed("exporting", &errors))?,
        );
        drop(document);
        // Typst caches what it laid out; the next part shares none of it.
        comemo::evict(0);
    }
    join::join(&pdfs)
}

/// The `head.json` of the part `index`.
fn head_data(print: &Print, index: usize, first_page: usize, total_pages: usize) -> Value {
    let head = &print.head;
    let (short_mm, long_mm) = print.paper.sides();
    let date = head.printed_on;
    json!({
        "title": head.title,
        "subtitle": head.subtitle,
        "village": head.village,
        "district": head.district,
        "regency": head.regency,
        "printed_on": format!(
            "{:02}-{:02}-{}",
            date.day(),
            u8::from(date.month()),
            date.year()
        ),
        "demo": head.demo,
        "draft": head.draft,
        "short_mm": short_mm,
        "long_mm": long_mm,
        "first_part": index == 0,
        "first_page": first_page,
        "total_pages": total_pages,
    })
}

fn compile(
    shelf: &Shelf,
    layout: Layout,
    head: &Value,
    part: &Value,
) -> anyhow::Result<PagedDocument> {
    let world = PrintWorld::new(shelf, layout.source(), head, part)?;
    let compiled = typst::compile::<PagedDocument>(&world);
    // A font that is not there, say, is only a warning and changes the print. A
    // warning may quote the data, as an error may; see `diagnosed`.
    if !compiled.warnings.is_empty() {
        tracing::warn!(warnings = compiled.warnings.len(), "a print has warnings");
    }
    debug_assert!(compiled.warnings.is_empty(), "{:?}", compiled.warnings);
    compiled
        .output
        .map_err(|errors| diagnosed("laying out", &errors))
}

/// Typst's complaint may quote the data, and no log may hold a Resident's name
/// (D-70), so a release build says only that it failed.
fn diagnosed(doing: &str, errors: &[typst::diag::SourceDiagnostic]) -> anyhow::Error {
    if cfg!(debug_assertions) {
        let messages: Vec<&str> = errors.iter().map(|error| error.message.as_str()).collect();
        anyhow::anyhow!("{doing} a print failed: {}", messages.join("; "))
    } else {
        anyhow::anyhow!("{doing} a print failed")
    }
}

/// The head of a print, with the Village as it is now.
///
/// # Errors
/// Fails when the query fails or there is no Village yet.
pub async fn head(
    db: &PgPool,
    title: String,
    subtitle: Option<String>,
    demo: bool,
    today: Date,
) -> anyhow::Result<PrintHead> {
    let village = sqlx::query!("SELECT name, district, regency FROM village WHERE id = 1")
        .fetch_one(db)
        .await
        .context("reading the village")?;
    Ok(PrintHead {
        title,
        subtitle,
        village: village.name,
        district: village.district,
        regency: village.regency,
        printed_on: today,
        demo,
        draft: false,
    })
}

/// A print as a response: shown in the browser, and kept by no cache.
pub fn pdf_response(pdf: Bytes, file_name: &str) -> Response {
    let disposition = HeaderValue::try_from(format!("inline; filename=\"{file_name}\""))
        .unwrap_or_else(|_| HeaderValue::from_static("inline"));
    (
        [
            (
                header::CONTENT_TYPE,
                HeaderValue::from_static("application/pdf"),
            ),
            (header::CACHE_CONTROL, HeaderValue::from_static("no-store")),
            (header::CONTENT_DISPOSITION, disposition),
        ],
        pdf,
    )
        .into_response()
}

/// For a layout's tests: where its text runs over a rule or off the page.
#[cfg(test)]
pub(crate) mod overflow;

#[cfg(test)]
mod tests {
    use std::{
        io::Write,
        sync::{Mutex, mpsc},
    };

    use super::*;

    #[tokio::test]
    async fn a_print_whose_caller_left_keeps_the_turn_until_it_ends() {
        let printer = Printer::new().unwrap();
        let (started, has_started) = tokio::sync::oneshot::channel();
        let (release, released) = mpsc::channel::<()>();
        let first = tokio::spawn({
            let printer = printer.clone();
            async move {
                printer
                    .in_turn(move || {
                        started.send(()).unwrap();
                        released.recv().unwrap();
                    })
                    .await
            }
        });
        has_started.await.unwrap();
        first.abort();
        assert!(first.await.unwrap_err().is_cancelled());

        // Paused only now: the clock does not run by itself while a blocking
        // job is out, so the test moves it.
        tokio::time::pause();
        let second = tokio::spawn({
            let printer = printer.clone();
            async move { printer.render(one_row()).await }
        });
        tokio::task::yield_now().await;
        tokio::time::advance(Duration::from_secs(59)).await;
        tokio::task::yield_now().await;
        assert!(!second.is_finished(), "the second print did not wait");
        tokio::time::advance(Duration::from_secs(2)).await;
        let refused = second.await.unwrap();
        assert!(
            matches!(refused, Err(ApiError::Unavailable("print_busy"))),
            "{refused:?}"
        );

        release.send(()).unwrap();
        tokio::time::resume();
        assert!(printer.render(one_row()).await.is_ok());
    }

    #[tokio::test]
    async fn a_print_whose_pages_were_miscounted_is_refused() {
        let print = Print {
            layout: Layout::Uneven,
            ..one_row()
        };
        let refused = Printer::new().unwrap().render(print).await;
        assert!(matches!(refused, Err(ApiError::Internal(_))), "{refused:?}");
    }

    /// What was logged while it lives.
    #[derive(Clone, Default)]
    struct Log(Arc<Mutex<Vec<u8>>>);

    impl Write for Log {
        fn write(&mut self, line: &[u8]) -> std::io::Result<usize> {
            self.0.lock().unwrap().write(line)
        }

        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    #[test]
    fn warnings_are_logged_by_their_number() {
        let log = Log::default();
        let writer = log.clone();
        let subscriber = tracing_subscriber::fmt()
            .with_writer(move || writer.clone())
            .finish();
        let print = Print {
            layout: Layout::Warns,
            ..one_row()
        };
        let shelf = Shelf::new().unwrap();
        tracing::subscriber::with_default(subscriber, || {
            // A debug build also stops at them.
            let job = std::panic::AssertUnwindSafe(|| typeset(&shelf, &print));
            assert!(std::panic::catch_unwind(job).is_err());
        });
        let log = String::from_utf8(log.0.lock().unwrap().clone()).unwrap();
        assert!(log.contains("warnings"), "{log}");
        assert!(log.contains("a print has warnings"), "{log}");
        assert!(!log.to_lowercase().contains("rahasia"), "{log}");
    }

    #[test]
    fn a_pdf_is_shown_under_its_name_and_never_cached() {
        let response = pdf_response(Bytes::from_static(b"%PDF"), "buku-induk.pdf");
        assert_eq!(response.headers()[header::CONTENT_TYPE], "application/pdf");
        assert_eq!(response.headers()[header::CACHE_CONTROL], "no-store");
        assert_eq!(
            response.headers()[header::CONTENT_DISPOSITION],
            "inline; filename=\"buku-induk.pdf\""
        );
    }

    fn one_row() -> Print {
        Print {
            layout: Layout::Sample,
            paper: Paper::default(),
            head: PrintHead {
                title: "Contoh".to_owned(),
                subtitle: None,
                village: "Contoh".to_owned(),
                district: "Contoh".to_owned(),
                regency: "Kabupaten Contoh".to_owned(),
                printed_on: Date::MIN,
                demo: false,
                draft: false,
            },
            parts: parts_of(&[["1"]]),
        }
    }
}
