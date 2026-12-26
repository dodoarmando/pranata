//! Reading a spreadsheet, whatever its layout, in the process that
//! [`reader`](super::reader) starts for it. A small file can unpack into a huge
//! one, so every limit holds while it is read. No error says what a cell holds.

use std::io::{Cursor, Read, copy, sink};

use calamine::{Data, DataRef, Reader, Xls, XlsError, XlsOptions, Xlsx, XlsxError};
use serde::{Deserialize, Serialize};
use time::{Date, Month, format_description::well_known::Iso8601, macros::format_description};

use super::{
    ImportLayout, ImportLine, opensid::OpenSid, prodeskel::Prodeskel, siak::Siak, words::normalise,
};
use crate::{ApiError, writes::invalid};

/// More people than any Village has.
const ROWS_MAX: usize = 30_000;
/// No layout has as many. What stands further right is not read.
const COLUMNS_MAX: usize = 64;
/// The longest text a form takes has 500 characters. A longer one is cut here,
/// and is still too long.
const TEXT_MAX: usize = 501;
/// All the text of one sheet: 500 bytes for each row, several times what a
/// list of people has.
const TEXTS_MAX: usize = 15_000_000;
/// What an `.xlsx`, which is a ZIP archive, may unpack to.
const UNPACKED_MAX: u64 = 128 * 1024 * 1024;

/// How the two kinds of file start.
const OLE_START: &[u8] = &[0xD0, 0xCF, 0x11, 0xE0];
const ZIP_START: &[u8] = b"PK";

/// Why a whole file is refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum FileProblem {
    /// No spreadsheet that can be read.
    Unreadable,
    LayoutUnknown,
    ColumnsMissing,
    /// A spreadsheet's number keeps 15 digits, so the last ones are lost.
    NumberStoredAsNumber,
    TooManyRows,
    /// Reading it took more memory or time than any list of people does.
    TooComplex,
    /// A second sheet has people too, who would be left out without a word.
    SeveralSheets,
}

impl From<FileProblem> for ApiError {
    fn from(problem: FileProblem) -> Self {
        Self::Validation(vec![match problem {
            FileProblem::Unreadable => invalid("file", "file_unreadable"),
            FileProblem::LayoutUnknown => invalid("file", "layout_unknown"),
            FileProblem::ColumnsMissing => invalid("file", "columns_missing"),
            FileProblem::NumberStoredAsNumber => invalid("file", "number_stored_as_number"),
            FileProblem::TooManyRows => invalid("file", "too_many_rows"),
            FileProblem::TooComplex => invalid("file", "file_too_complex"),
            FileProblem::SeveralSheets => invalid("file", "several_sheets"),
        }])
    }
}

/// The format characters of Unicode, such as a zero-width space or a mark of
/// direction. They come with a copy from a page or a message, and make a number
/// that looks right wrong.
fn is_invisible(c: char) -> bool {
    matches!(
        c,
        '\u{ad}'
            | '\u{600}'..='\u{605}'
            | '\u{61c}'
            | '\u{6dd}'
            | '\u{70f}'
            | '\u{180e}'
            | '\u{200b}'..='\u{200f}'
            | '\u{202a}'..='\u{202e}'
            | '\u{2060}'..='\u{2064}'
            | '\u{2066}'..='\u{206f}'
            | '\u{feff}'
            | '\u{fff9}'..='\u{fffb}'
            | '\u{e0001}'
            | '\u{e0020}'..='\u{e007f}'
    )
}

/// What Pranata reads of a cell.
#[derive(Clone, PartialEq)]
pub enum Cell {
    Empty,
    Text(String),
    Number(f64),
    Date(Date),
    /// It holds something, but nothing to read: an error, a boolean or a date
    /// that no calendar has.
    Unreadable,
}

impl Cell {
    /// Its text on one line, without what cannot be seen. A date is written
    /// `YYYY-MM-DD`.
    #[must_use]
    pub fn text(&self) -> Option<String> {
        match self {
            Self::Empty | Self::Unreadable => None,
            Self::Text(text) => {
                let words = text
                    .chars()
                    .filter(|&c| !is_invisible(c))
                    .collect::<String>();
                let words: Vec<&str> = words
                    .split(|c: char| c.is_whitespace() || c.is_control())
                    .filter(|word| !word.is_empty())
                    .collect();
                (!words.is_empty()).then(|| words.join(" "))
            }
            Self::Number(number) => Some(number.to_string()),
            Self::Date(date) => Some(date.to_string()),
        }
    }

    /// Whether the file has lost what a long number ends with.
    fn is_number(&self) -> bool {
        matches!(self, Self::Number(_) | Self::Date(_))
    }

    /// A calendar date out of a spreadsheet's count of days.
    fn date((year, month, day, ..): (u16, u8, u8, u8, u8, u8, u16)) -> Self {
        Month::try_from(month)
            .and_then(|month| Date::from_calendar_date(year.into(), month, day))
            .map_or(Self::Unreadable, Self::Date)
    }

    fn short_text(text: &str) -> Self {
        Self::Text(text.chars().take(TEXT_MAX).collect())
    }
}

impl From<&Data> for Cell {
    fn from(data: &Data) -> Self {
        match data {
            #[allow(clippy::cast_precision_loss)] // a number that long is refused
            Data::Int(number) => Self::Number(*number as f64),
            Data::Float(number) => Self::Number(*number),
            Data::String(text) | Data::DateTimeIso(text) => Self::short_text(text),
            Data::DateTime(moment) => Self::date(moment.to_ymd_hms_milli()),
            Data::Bool(_) | Data::DurationIso(_) | Data::Error(_) => Self::Unreadable,
            Data::Empty => Self::Empty,
        }
    }
}

impl From<&DataRef<'_>> for Cell {
    fn from(data: &DataRef<'_>) -> Self {
        match data {
            // The texts of the workbook, which many cells can share.
            DataRef::SharedString(text) => Self::short_text(text),
            other => Self::from(&Data::from(other.clone())),
        }
    }
}

/// One row below the titles.
pub struct Row {
    /// As the spreadsheet shows it, from 1.
    pub number: u32,
    cells: Vec<Cell>,
}

impl Row {
    /// The text of a column that [`Sheet::column`] found.
    #[must_use]
    pub fn text(&self, column: usize) -> Option<String> {
        self.cells.get(column).and_then(Cell::text)
    }

    /// Whether one of these columns holds something that cannot be read.
    #[must_use]
    pub fn is_unreadable(&self, columns: &[usize]) -> bool {
        columns
            .iter()
            .any(|&column| self.cells.get(column) == Some(&Cell::Unreadable))
    }
}

/// A sheet whose first row with anything in it holds the titles.
#[derive(Default)]
pub struct Sheet {
    titles: Vec<String>,
    /// Those with anything in them.
    pub rows: Vec<Row>,
}

impl Sheet {
    /// The column with this title, whatever its place and spelling.
    ///
    /// # Errors
    /// [`FileProblem::ColumnsMissing`].
    pub fn column(&self, title: &str) -> Result<usize, FileProblem> {
        let title = normalise(title);
        self.titles
            .iter()
            .position(|found| normalise(found) == title)
            .ok_or(FileProblem::ColumnsMissing)
    }

    /// A column of NIKs or family card numbers, which must be text: with 16
    /// digits stored as a number the last one is already lost. A row without a
    /// name in the column `name` is nobody's, such as a line of totals, and may
    /// hold any number.
    ///
    /// # Errors
    /// [`FileProblem::ColumnsMissing`] or
    /// [`FileProblem::NumberStoredAsNumber`].
    pub fn number_column(&self, title: &str, name: usize) -> Result<usize, FileProblem> {
        let column = self.column(title)?;
        let lost = |row: &Row| {
            row.text(name).is_some() && row.cells.get(column).is_some_and(Cell::is_number)
        };
        if self.rows.iter().any(lost) {
            return Err(FileProblem::NumberStoredAsNumber);
        }
        Ok(column)
    }
}

/// Fills a [`Sheet`] cell by cell, row after row.
#[derive(Default)]
struct Filling {
    sheet: Sheet,
    /// The row of the titles, once found.
    titles_at: Option<u32>,
    text: usize,
}

impl Filling {
    /// `row` and `column` count from 0.
    ///
    /// # Errors
    /// [`FileProblem::TooManyRows`].
    fn add(&mut self, row: u32, column: u32, cell: Cell) -> Result<(), FileProblem> {
        let text = cell.text();
        let Some(column) = usize::try_from(column)
            .ok()
            .filter(|&column| column < COLUMNS_MAX && (text.is_some() || cell == Cell::Unreadable))
        else {
            return Ok(());
        };
        let text = text.unwrap_or_default();
        self.text += text.len();
        if self.text > TEXTS_MAX {
            return Err(FileProblem::TooManyRows);
        }
        if *self.titles_at.get_or_insert(row) == row {
            let titles = &mut self.sheet.titles;
            titles.resize(titles.len().max(column + 1), String::new());
            titles[column] = text;
            return Ok(());
        }
        let rows = &mut self.sheet.rows;
        let number = row + 1;
        if rows.last().is_none_or(|last| last.number != number) {
            if rows.len() == ROWS_MAX {
                return Err(FileProblem::TooManyRows);
            }
            rows.push(Row {
                number,
                cells: Vec::new(),
            });
        }
        if let Some(Row { cells, .. }) = rows.last_mut() {
            cells.resize(cells.len().max(column + 1), Cell::Empty);
            cells[column] = cell;
        }
        Ok(())
    }
}

/// One person as a row has them: every text as found, and nothing judged. The
/// layout that made it is the only one that knows where it stood.
#[derive(Default, Serialize, Deserialize)]
pub struct RawPerson {
    /// As the spreadsheet shows it.
    pub row: u32,
    pub place: RawPlace,
    pub address: Option<String>,
    /// Without what the layout puts in front of it. `None` when the file has
    /// none, which some write as zeros.
    pub card_number: Option<String>,
    /// Only groups the rows without a family card number. `None` when the
    /// layout does not name the head, which joins no rows; empty when the cell
    /// is.
    pub head_name: Option<String>,
    /// As `card_number`.
    pub nik: Option<String>,
    pub name: Option<String>,
    pub sex: Option<String>,
    pub relationship: Option<String>,
    pub birth_place: Option<String>,
    /// `YYYY-MM-DD` where the layout could read it, or else as the file has it.
    pub birth_date: Option<String>,
    pub marital_status: Option<String>,
    pub religion: Option<String>,
    pub citizenship: Option<String>,
    pub education: Option<String>,
    pub occupation: Option<String>,
    pub father_name: Option<String>,
    pub mother_name: Option<String>,
    pub notes: Option<String>,
    /// One of the cells above holds something that cannot be read, and is
    /// empty here.
    pub unreadable: bool,
}

/// Where a row says that its person lives.
#[derive(Default, Serialize, Deserialize)]
pub struct RawPlace {
    pub hamlet: Option<String>,
    pub rw: Option<String>,
    pub rt: Option<String>,
}

/// A NIK or family card number without the signs around it. Zeros alone stand
/// for a number that is not known.
#[must_use]
pub fn written_number(text: Option<String>) -> Option<String> {
    let number: String = text?
        .chars()
        .filter(|c| !c.is_whitespace() && !matches!(c, '_' | '\''))
        .collect();
    number
        .chars()
        .any(|c| c.is_alphanumeric() && c != '0')
        .then_some(number)
}

/// How one application writes its list of people.
pub trait SheetLayout {
    /// Whether a sheet with these titles and this name is one of its own. It
    /// may still lack a column.
    fn recognises(titles: &[String], sheet: &str) -> bool;

    /// Whether the list stops at this row, which is then not read, nor is what
    /// follows.
    fn ends_at(_row: &Row) -> bool {
        false
    }

    /// The people in it, in the order of the file.
    ///
    /// # Errors
    /// [`FileProblem::ColumnsMissing`] or
    /// [`FileProblem::NumberStoredAsNumber`].
    fn people(sheet: &Sheet) -> Result<Listing, FileProblem>;
}

/// What a layout understood of a sheet.
#[derive(Default, Serialize, Deserialize)]
pub struct Listing {
    pub people: Vec<RawPerson>,
    /// About rows that are not among them, and about the file as a whole.
    pub notes: Vec<ImportLine>,
}

/// Whether a titles row has one of these, however it is written.
#[must_use]
pub fn has_title(titles: &[String], wanted: &[&str]) -> bool {
    let wanted: Vec<String> = wanted.iter().map(|title| normalise(title)).collect();
    titles
        .iter()
        .any(|title| wanted.contains(&normalise(title)))
}

/// A birth date written `dd-mm-yyyy` as `YYYY-MM-DD`. Anything else stays as it
/// is: `YYYY-MM-DD` is read later, as a spreadsheet's own date is by now, and
/// the rest is unreadable.
#[must_use]
pub fn day_first_date(text: String) -> String {
    let written = format_description!("[day padding:none]-[month padding:none]-[year]");
    Date::parse(&text, &written)
        .ok()
        .and_then(|date| date.format(&Iso8601::DATE).ok())
        .unwrap_or(text)
}

/// Whether a list's living status says that the person lives in the Village:
/// *Hidup*, or `OpenSID`'s code for it.
#[must_use]
pub fn is_living(status: &str) -> bool {
    matches!(normalise(status).as_str(), "hidup" | "1")
}

/// The people of a file, and which layout it has.
///
/// # Errors
/// Any [`FileProblem`].
pub(super) fn read(file: &[u8]) -> Found {
    if file.starts_with(OLE_START) {
        read_xls(file)
    } else if file.starts_with(ZIP_START) {
        read_xlsx(file)
    } else {
        Err(FileProblem::Unreadable)
    }
}

/// The answer once the layout is known: its people, or what is wrong.
pub(super) type Found = Result<(ImportLayout, Listing), FileProblem>;

/// What the sheets looked at so far come to. The first that a layout reads with
/// people in it is the file's list; a second one of the same layout with people
/// refuses the file. A sheet that lacks columns, such as the codes beside `OpenSID`'s
/// template, is no list.
#[derive(Default)]
struct Sheets {
    list: Option<(ImportLayout, Listing)>,
    /// Why a sheet that was recognised could not be read.
    problem: Option<FileProblem>,
}

impl Sheets {
    /// # Errors
    /// Whatever refuses the file at once.
    fn add(&mut self, layout: ImportLayout, read: SheetRead) -> Result<(), FileProblem> {
        match (&self.list, read) {
            (_, Err(FileProblem::ColumnsMissing)) => {
                self.problem = Some(FileProblem::ColumnsMissing);
            }
            (None, Ok(listing)) => self.list = Some((layout, listing)),
            (None, Err(problem)) => return Err(problem),
            // A list without people, such as an unused template, gives way to
            // one with some.
            (Some((_, kept)), read) if kept.people.is_empty() => {
                let listing = read?;
                if !listing.people.is_empty() {
                    self.list = Some((layout, listing));
                }
            }
            (Some((first, _)), read) if *first == layout => match read {
                Ok(listing) if listing.people.is_empty() => {}
                // Its numbers are lost, but its people are there.
                Ok(_) | Err(FileProblem::NumberStoredAsNumber) => {
                    return Err(FileProblem::SeveralSheets);
                }
                Err(problem) => return Err(problem),
            },
            (Some(_), _) => {}
        }
        Ok(())
    }

    fn found(self) -> Found {
        self.list
            .ok_or_else(|| self.problem.unwrap_or(FileProblem::LayoutUnknown))
    }
}

/// What a layout makes of one of its sheets.
type SheetRead = Result<Listing, FileProblem>;

/// Fill a sheet from its cells, with the row and column of each from 0, and
/// read its people when a layout recognises it. A limit it breaks is told only
/// then: a sheet that nobody reads may be of any size.
fn people_of(
    name: &str,
    cells: impl Iterator<Item = Result<(u32, u32, Cell), FileProblem>>,
) -> Option<(ImportLayout, SheetRead)> {
    let mut filling = Filling::default();
    let mut filled = Ok(());
    for cell in cells {
        filled = cell.and_then(|(row, column, cell)| filling.add(row, column, cell));
        if filled.is_err() {
            break;
        }
    }
    let mut sheet = filling.sheet;
    read_as::<Prodeskel>(ImportLayout::Prodeskel, &mut sheet, name, filled)
        .or_else(|| read_as::<OpenSid>(ImportLayout::OpenSid, &mut sheet, name, filled))
        .or_else(|| read_as::<Siak>(ImportLayout::Siak, &mut sheet, name, filled))
}

/// The answer of one layout, or `None` when the sheet is not one of its own.
fn read_as<L: SheetLayout>(
    layout: ImportLayout,
    sheet: &mut Sheet,
    name: &str,
    filled: Result<(), FileProblem>,
) -> Option<(ImportLayout, SheetRead)> {
    L::recognises(&sheet.titles, name).then(|| {
        let read = filled.and_then(|()| {
            if let Some(end) = sheet.rows.iter().position(L::ends_at) {
                sheet.rows.truncate(end);
            }
            L::people(sheet)
        });
        (layout, read)
    })
}

fn read_xls(file: &[u8]) -> Found {
    let mut options = XlsOptions::default();
    // The library reads every sheet at once, so it has to hold the limit.
    options.max_cells = (ROWS_MAX + 1) * COLUMNS_MAX;
    let mut workbook =
        Xls::new_with_options(Cursor::new(file), options).map_err(|error| match error {
            XlsError::CellLimitExceeded { .. } => FileProblem::TooManyRows,
            _ => FileProblem::Unreadable,
        })?;
    let mut sheets = Sheets::default();
    for name in workbook.sheet_names() {
        let range = workbook
            .worksheet_range(&name)
            .map_err(|_| FileProblem::Unreadable)?;
        let (top, left) = range.start().unwrap_or_default();
        let cells = range.used_cells().map(|(row, column, data)| {
            let from = |start: u32, offset: usize| {
                u32::try_from(offset)
                    .map(|offset| start + offset)
                    .map_err(|_| FileProblem::TooManyRows)
            };
            Ok((from(top, row)?, from(left, column)?, data.into()))
        });
        if let Some((layout, read)) = people_of(&name, cells) {
            sheets.add(layout, read)?;
        }
    }
    sheets.found()
}

fn read_xlsx(file: &[u8]) -> Found {
    check_unpacked(file, UNPACKED_MAX)?;
    let mut workbook = Xlsx::new(Cursor::new(file)).map_err(|_| FileProblem::Unreadable)?;
    let mut sheets = Sheets::default();
    for name in workbook.sheet_names() {
        let mut reader = match workbook.worksheet_cells_reader(&name) {
            Ok(reader) => reader,
            // A chart on a sheet of its own.
            Err(XlsxError::NotAWorksheet(_)) => continue,
            Err(_) => return Err(FileProblem::Unreadable),
        };
        let cells = std::iter::from_fn(|| {
            reader
                .next_cell()
                .map(|cell| cell.map(|cell| (cell.get_position(), cell.get_value().into())))
                .map_err(|_| FileProblem::Unreadable)
                .transpose()
        })
        .map(|cell| cell.map(|((row, column), cell)| (row, column, cell)));
        if let Some((layout, read)) = people_of(&name, cells) {
            sheets.add(layout, read)?;
        }
    }
    sheets.found()
}

/// The library unpacks some parts of the archive as a whole, so what they add
/// up to is counted before. The archive's own word for it is not trusted.
fn check_unpacked(file: &[u8], max: u64) -> Result<(), FileProblem> {
    let mut archive =
        zip::ZipArchive::new(Cursor::new(file)).map_err(|_| FileProblem::Unreadable)?;
    let mut left = max;
    for index in 0..archive.len() {
        let part = archive
            .by_index(index)
            .map_err(|_| FileProblem::Unreadable)?;
        let size =
            copy(&mut part.take(left + 1), &mut sink()).map_err(|_| FileProblem::Unreadable)?;
        left = left.checked_sub(size).ok_or(FileProblem::TooManyRows)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::io::Write;

    use super::{super::ImportCode, *};

    fn text(length: usize) -> Cell {
        Cell::Text("a".repeat(length))
    }

    #[test]
    fn a_cell_is_one_line_of_text() {
        for (cell, text) in [
            (
                Cell::Text(" SITI\u{a0} \u{0}AMINAH\n".to_owned()),
                Some("SITI AMINAH"),
            ),
            (Cell::Text(" \t".to_owned()), None),
            (Cell::Number(3.0), Some("3")),
            (Cell::date((1980, 3, 12, 0, 0, 0, 0)), Some("1980-03-12")),
            (Cell::Empty, None),
            (Cell::date((1980, 2, 31, 0, 0, 0, 0)), None),
        ] {
            assert_eq!(cell.text().as_deref(), text);
        }
    }

    #[test]
    fn what_cannot_be_seen_is_no_part_of_a_cell() {
        let text = Cell::Text("\u{feff}99\u{200b}01\u{ad}\u{2060}23\u{200e}".to_owned());
        assert_eq!(text.text().as_deref(), Some("990123"));
        assert_eq!(Cell::Text("\u{200b}".to_owned()).text(), None);
    }

    #[test]
    fn a_number_is_read_without_the_signs_around_it() {
        let read = |text: &str| written_number(Some(text.to_owned()));
        assert_eq!(
            read("_9999991203800001").as_deref(),
            Some("9999991203800001")
        );
        assert_eq!(
            read("'9999 9912 0380 0001").as_deref(),
            Some("9999991203800001")
        );
        assert_eq!(read("_12").as_deref(), Some("12"));
        for unknown in ["_", "-", "0", "_0000000000000000"] {
            assert_eq!(read(unknown), None, "{unknown}");
        }
    }

    #[test]
    fn a_date_that_starts_with_its_day_is_turned_round() {
        for (text, read) in [
            ("12-03-1980", "1980-03-12"),
            ("1-9-1980", "1980-09-01"),
            ("1980-03-12", "1980-03-12"),
            ("31-02-1980", "31-02-1980"),
            ("12-03-80", "12-03-80"),
            ("12/03/1980", "12/03/1980"),
        ] {
            assert_eq!(day_first_date(text.to_owned()), read);
        }
    }

    #[test]
    fn only_hidup_is_living() {
        for living in ["Hidup", "HIDUP", "1"] {
            assert!(is_living(living), "{living}");
        }
        for gone in ["2", "MATI", "Pindah", "Hilang", "Tidak Valid", ""] {
            assert!(!is_living(gone), "{gone}");
        }
    }

    #[test]
    fn a_sheet_is_filled_up_to_its_limits() {
        let mut filling = Filling::default();
        filling.add(4, 1, text(3)).unwrap();
        // Empty cells and those far to the right make nothing grow.
        filling.add(9, 0, Cell::Empty).unwrap();
        filling.add(9, u32::MAX, text(3)).unwrap();
        assert_eq!(filling.sheet.titles, ["", "aaa"]);
        assert_eq!(filling.sheet.rows.len(), 0);

        for row in 0..30_000 {
            filling.add(5 + row, 1, text(1)).unwrap();
        }
        assert_eq!(filling.sheet.rows[0].number, 6);
        // Another cell of the last row, and then one row more.
        filling.add(30_004, 2, text(1)).unwrap();
        assert_eq!(
            filling.add(30_005, 1, text(1)),
            Err(FileProblem::TooManyRows)
        );
    }

    #[test]
    fn a_long_text_shared_by_many_cells_is_cut_and_counted() {
        let long = "a".repeat(5_000_000);
        let cell = Cell::from(&DataRef::SharedString(&long));
        assert_eq!(cell.text().unwrap().len(), TEXT_MAX);
        let mut filling = Filling::default();
        let filled = (0..30_000)
            .flat_map(|row| [(row, 0), (row, 1), (row, 2)])
            .try_for_each(|(row, column)| filling.add(row, column, cell.clone()));
        assert_eq!(filled, Err(FileProblem::TooManyRows));
    }

    #[test]
    fn a_list_without_people_gives_way_to_one_with_some() {
        let listing = |people: usize| Listing {
            people: (0..people).map(|_| RawPerson::default()).collect(),
            notes: Vec::new(),
        };
        let found = |sheets: Sheets| {
            let (layout, listing) = sheets.found().unwrap();
            (layout, listing.people.len())
        };
        for later in [ImportLayout::Prodeskel, ImportLayout::Siak] {
            let mut sheets = Sheets::default();
            sheets.add(ImportLayout::Prodeskel, Ok(listing(0))).unwrap();
            sheets.add(later, Ok(listing(2))).unwrap();
            // Another empty one changes nothing.
            sheets.add(later, Ok(listing(0))).unwrap();
            assert_eq!(found(sheets), (later, 2));
        }
        // Its people are there, so what is wrong with them is told.
        let mut sheets = Sheets::default();
        sheets.add(ImportLayout::Prodeskel, Ok(listing(0))).unwrap();
        assert_eq!(
            sheets.add(
                ImportLayout::Prodeskel,
                Err(FileProblem::NumberStoredAsNumber)
            ),
            Err(FileProblem::NumberStoredAsNumber)
        );
    }

    /// Such as "Kode Data" beside `OpenSID`'s template: recognised, but no
    /// list. It takes nothing from one that names nobody.
    #[test]
    fn a_sheet_without_its_columns_leaves_an_empty_list_as_it_is() {
        let left_out = |number: usize| {
            (0..number)
                .map(|_| ImportLine {
                    row: 2,
                    name: None,
                    code: ImportCode::NotLivingHere,
                })
                .collect()
        };
        // Nobody typed yet, and everybody left out.
        for notes in [0, 1] {
            for codes_first in [false, true] {
                let mut sheets = Sheets::default();
                let list = Listing {
                    people: Vec::new(),
                    notes: left_out(notes),
                };
                let mut read = [Ok(list), Err(FileProblem::ColumnsMissing)];
                if codes_first {
                    read.reverse();
                }
                for sheet in read {
                    sheets.add(ImportLayout::OpenSid, sheet).unwrap();
                }
                let (_, listing) = sheets.found().unwrap();
                assert!(listing.people.is_empty());
                assert_eq!(listing.notes.len(), notes, "{codes_first}");
            }
        }
    }

    #[test]
    fn an_archive_may_not_unpack_to_more_than_the_limit() {
        let mut file = zip::ZipWriter::new(Cursor::new(Vec::new()));
        for name in ["a", "b"] {
            file.start_file(name, zip::write::SimpleFileOptions::default())
                .unwrap();
            file.write_all(&vec![b' '; 50_000]).unwrap();
        }
        let file = file.finish().unwrap().into_inner();
        assert!(file.len() < 1_000);
        assert_eq!(check_unpacked(&file, 100_000), Ok(()));
        // Neither part alone is over it.
        assert_eq!(check_unpacked(&file, 99_999), Err(FileProblem::TooManyRows));
        assert_eq!(
            check_unpacked(&file[..100], 100_000),
            Err(FileProblem::Unreadable)
        );
    }
}
