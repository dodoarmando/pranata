//! Taking Families over from a spreadsheet before the Baseline is locked
//! (D-79). [`sheet`] reads the file, and a layout, [`prodeskel`], [`opensid`]
//! or [`siak`], says where each field stands. [`region`] knows where a row leads and [`stored`]
//! what is recorded already; [`group`] tells who belongs together. With them
//! [`judge`] decides what happens to each Family, and [`take`] records those that are ready. The file is read and
//! forgotten, and nothing it holds goes to a log.
//!
//! The first two run in a process of their own, which [`reader`] starts.

use anyhow::Context;
use serde::{Deserialize, Serialize};
use sqlx::PgPool;
use time::Date;
use utoipa::ToSchema;

use super::{
    access::Mode,
    families::snapshot,
    lists::{Citizenship, Education, MaritalStatus, Reads, Relationship, Religion, Sex},
    state,
};
use crate::{ApiError, ids::RegionUnitId};

mod group;
mod judge;
mod opensid;
mod prodeskel;
mod reader;
mod region;
mod sheet;
mod siak;
mod stored;
mod take;
mod words;

use judge::Judged;
pub use reader::{SheetReader, read_sheet};
use region::{Choices, Region};
use sheet::Listing;
use stored::Stored;
pub use take::take;

/// Whose list a file is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum ImportLayout {
    Prodeskel,
    OpenSid,
    Siak,
}

impl ImportLayout {
    const fn as_str(self) -> &'static str {
        match self {
            Self::Prodeskel => "prodeskel",
            Self::OpenSid => "open_sid",
            Self::Siak => "siak",
        }
    }
}

/// The lists whose words a file may spell its own way.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, ToSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum WordList {
    Hamlet,
    Relationship,
    Religion,
    Education,
    Occupation,
    MaritalStatus,
    Citizenship,
}

/// A word that nobody matched yet, once, however many rows have it.
#[derive(Debug, Serialize, ToSchema)]
pub struct UnknownWord {
    pub list: WordList,
    /// As the first row with it spells it.
    pub text: String,
    /// How many people have it.
    pub people: u32,
    /// The value that is probably meant, for the User to confirm.
    pub suggested: Option<String>,
    /// The file names no Hamlet, and `text` is one of its RWs, not a word of
    /// it: the choice is the Hamlet of everyone in that RW of the file.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub names_rw: bool,
}

/// What a User says that a word means.
#[derive(Debug, Deserialize, ToSchema)]
#[schema(as = ImportChoice)]
#[serde(deny_unknown_fields)]
pub struct Choice {
    pub list: WordList,
    /// The `text` of an unknown word.
    pub text: String,
    /// A value of the list; an occupation's number, a Hamlet's id.
    pub value: String,
}

/// What an import has to say about a person or a Family.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum ImportCode {
    // These refuse the Family.
    HeadMissing,
    HeadTwice,
    /// One family card number at two places.
    TwoPlaces,
    RtUnknown,
    RtInactive,
    /// In a Village without RWs: nobody said which Hamlet is meant.
    HamletUnknown,
    /// The same, for a file that names no Hamlet: one is said for each of its
    /// RWs.
    HamletNeeded,
    NameMissing,
    SexUnknown,
    RelationshipUnknown,
    TooManyMembers,
    /// The NIK is recorded in another Family.
    NikRecorded,
    /// A head with this name is recorded, and neither the birth dates nor the
    /// NIKs say that it is someone else: in this RT, or in any RT for a Family
    /// without a usable number.
    HeadRecorded,
    /// The person stands in the file more than once, by NIK and name. Staff
    /// decide where they belong.
    PersonTwice,
    /// The file has a Family with the same head again.
    FamilyTwice,
    // With these a Family is taken over, and the field they are about is left
    // empty.
    NikDigits,
    NikTwice,
    NikIsCardNumber,
    CardNumberDigits,
    /// It starts with 0, which no province's code does, so it is a stand-in.
    NikTemporary,
    CardNumberTemporary,
    BirthDateUnreadable,
    BirthDateFuture,
    BirthDateMissing,
    /// A cell holds an error, a boolean or a date that no calendar has.
    CellUnreadable,
    /// This one and the next refuse the Family when it is a name.
    NumberInText,
    TextTooLong,
    // With these it is taken over as it stands.
    /// The NIK says another birth date.
    NikBirthDate,
    /// The NIK says another sex.
    NikSex,
    /// Someone with this name and birth date is recorded or stands in the file
    /// again, and no NIK tells whether it is the same person.
    SamePersonMaybe,
    /// This row was left out: its person has another one in the Family.
    RowRepeated,
    /// The RW does not lie in the Hamlet that the file names.
    HamletDiffers,
    // A layout says these, before anything is judged.
    /// This row was not read as a person: the file says that they have died,
    /// moved away or are otherwise not living here.
    NotLivingHere,
    /// About the whole file, which has no citizenship: everyone is WNI.
    CitizenshipAssumed,
}

#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct ImportLine {
    /// As the spreadsheet counts its rows; 0 when it is about the whole file.
    pub row: u32,
    /// The person in that row, which for a whole Family is its first.
    pub name: Option<String>,
    pub code: ImportCode,
}

/// A Family that is not taken over, to be typed.
#[derive(Debug, Serialize, ToSchema)]
pub struct RefusedFamily {
    /// Its first row.
    pub row: u32,
    pub head_name: Option<String>,
    /// As the file has it.
    pub place: String,
    /// What stops it, then what else is worth a look.
    pub problems: Vec<ImportLine>,
    pub draft: FamilyDraft,
}

/// What the file holds of a refused Family, for the family form: a
/// [`FamilyInput`](super::families::FamilyInput) of which every field may be
/// missing. Whoever opens it makes up the ids.
#[derive(Debug, Serialize, ToSchema)]
pub struct FamilyDraft {
    /// `null` unless it is an RT in use.
    #[schema(value_type = Option<Uuid>)]
    pub rt_id: Option<RegionUnitId>,
    /// As the file has it, also with too few digits.
    pub card_number: Option<String>,
    pub address: Option<String>,
    /// In the order of the file.
    pub members: Vec<DraftMember>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct DraftMember {
    /// As the file has it, also with too few digits; `null` when the file does
    /// not say whose it is.
    pub nik: Option<String>,
    pub name: Option<String>,
    pub sex: Option<Sex>,
    pub relationship: Option<Relationship>,
    /// `YYYY-MM-DD`, or as the file has it when it cannot be read.
    pub birth_date: Option<String>,
    pub birth_place: Option<String>,
    pub citizenship: Option<Citizenship>,
    pub religion: Option<Religion>,
    pub education: Option<Education>,
    pub occupation: Option<i16>,
    pub marital_status: Option<MaritalStatus>,
    pub reads: Option<Reads>,
    pub father_name: Option<String>,
    pub mother_name: Option<String>,
    pub notes: Option<String>,
}

/// What a file holds and what happens to it.
#[derive(Debug, Serialize, ToSchema)]
pub struct ImportReport {
    pub layout: ImportLayout,
    /// In the file, without the rows that repeat someone.
    pub people: u32,
    pub families: u32,
    /// Families that would be taken over; after the take-over, those that were.
    pub ready: u32,
    /// Families that are recorded already and left alone.
    pub already_recorded: u32,
    pub words: Vec<UnknownWord>,
    /// About Families that are taken over, where something is left empty or
    /// worth a look. Before them what concerns the file itself: the rows that
    /// are not read as people, and what is assumed of everyone.
    pub notes: Vec<ImportLine>,
    pub refused: Vec<RefusedFamily>,
}

fn count(items: usize) -> u32 {
    u32::try_from(items).unwrap_or(u32::MAX)
}

/// Whether the Baseline takes a file at all, asked before it is read.
async fn check_open(db: &PgPool, mode: Mode) -> Result<(), ApiError> {
    if state::status(db, mode).await?.locked {
        return Err(ApiError::Conflict("population_locked"));
    }
    Ok(())
}

/// `notes` are what the layout had to say about the file.
fn report(layout: ImportLayout, mut notes: Vec<ImportLine>, judged: Judged) -> ImportReport {
    let families = judged.ready.len() + judged.already_recorded + judged.refused.len();
    ImportReport {
        layout,
        people: count(judged.people),
        families: count(families),
        ready: count(judged.ready.len()),
        already_recorded: count(judged.already_recorded),
        words: judged.words,
        notes: {
            notes.extend(judged.notes);
            notes
        },
        refused: judged.refused,
    }
}

/// Say what [`take`] would do with a file. It writes nothing.
///
/// # Errors
/// 409 `population_locked`; 422 `validation_failed`; 503 `import_busy`.
pub async fn check(
    db: &PgPool,
    sheets: &SheetReader,
    mode: Mode,
    today: Date,
    file: &[u8],
    choices: Vec<Choice>,
) -> Result<ImportReport, ApiError> {
    check_open(db, mode).await?;
    let (layout, Listing { people, notes }) = sheets.read(file).await?;
    let mut tx = snapshot(db).await?;
    let region = Region::read(&mut tx).await?;
    let choices = Choices::new(choices, &region, &people)?;
    let stored = Stored::read(&mut tx, &people, &region.rts_of(&people, &choices)).await?;
    tx.commit().await.context("ending the check")?;
    let judged = judge::judge(&people, &region, &choices, &stored, today);
    Ok(report(layout, notes, judged))
}
