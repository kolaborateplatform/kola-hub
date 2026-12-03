//! Plain data types the screens exchange with the engine. None of them holds a file path.

use serde::{Deserialize, Serialize};

/// Opaque id of a label set.
pub type SetId = i64;
/// Opaque id of a loaded labels file.
pub type ReviewId = i64;

/// One label a person can give.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LabelDef {
    /// Number key, 1 to 9.
    pub key: u8,
    /// Short name shown on the button and in exports.
    pub name: String,
    /// One line that tells a labeller when to use it.
    #[serde(default)]
    pub description: String,
    /// A colour name the window offers, a `#rrggbb` value, or empty for the default.
    #[serde(default)]
    pub colour: String,
}

/// What a person types when setting up (or editing) a set.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SetSpec {
    /// Name of the set.
    pub name: String,
    /// True when a record may carry more than one label.
    #[serde(default)]
    pub multi: bool,
    /// Notes shown beside every record.
    #[serde(default)]
    pub notes: String,
    /// Free text name of the person labelling. Never verified.
    pub labeller: String,
    /// The labels, at most nine.
    pub labels: Vec<LabelDef>,
}

/// A set as stored.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SetInfo {
    /// Opaque id.
    pub id: SetId,
    /// Name, notes, labeller and labels.
    #[serde(flatten)]
    pub spec: SetSpec,
    /// Identifies the exact records, so a labels file can be matched to them.
    pub pack_id: String,
    /// Number of records.
    pub record_count: u32,
}

/// Counts for the progress bar.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Progress {
    /// All records.
    pub total: u32,
    /// Records with at least one label.
    pub labelled: u32,
    /// Records skipped and not yet labelled.
    pub skipped: u32,
    /// Records flagged for review.
    pub flagged: u32,
    /// Zero based index of the record on screen.
    pub cursor: u32,
    /// True when every record is labelled or skipped.
    pub done: bool,
}

/// One record with its current state.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RecordView {
    /// Zero based index.
    pub index: u32,
    /// The text to label.
    pub text: String,
    /// Label keys given, sorted.
    pub labels: Vec<u8>,
    /// Skipped and not labelled.
    pub skipped: bool,
    /// Flagged for review.
    pub flagged: bool,
}

/// A line in the recent history list.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RecentItem {
    /// Zero based index.
    pub index: u32,
    /// First characters of the text.
    pub snippet: String,
    /// Label keys given.
    pub labels: Vec<u8>,
    /// Skipped.
    pub skipped: bool,
}

/// Everything the labelling screen needs after each action.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct QueueView {
    /// The record on screen, or none when the set has no records.
    pub current: Option<RecordView>,
    /// Counts.
    pub progress: Progress,
    /// True when Z would undo something.
    pub can_undo: bool,
    /// True when Y would redo something.
    pub can_redo: bool,
    /// Latest touched records, newest first.
    pub recent: Vec<RecentItem>,
}

/// Why one entry of a labels file was not used.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum RejectReason {
    /// The record number is outside the set.
    OutOfRange,
    /// The text at that number is not the text the labeller saw.
    HashMismatch,
    /// A label key that is not in the set.
    UnknownLabel,
    /// No label, repeated keys, or several labels in a single-label set.
    BadLabels,
    /// The same record appears twice.
    Duplicate,
}

/// One refused entry.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Rejected {
    /// Record number as written in the file.
    pub index: u64,
    /// Why.
    pub reason: RejectReason,
}

/// Result of loading another labeller's file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LabelsReport {
    /// Id to use for review calls.
    pub review_id: ReviewId,
    /// Name the other labeller gave.
    pub labeller: String,
    /// Entries used.
    pub accepted: u32,
    /// Entries refused.
    pub rejected_count: u32,
    /// The first refused entries, at most 100.
    pub rejected: Vec<Rejected>,
}

/// A loaded labels file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReviewInfo {
    /// Id.
    pub id: ReviewId,
    /// Name the other labeller gave.
    pub labeller: String,
}

/// Agreement between the person (A) and one loaded file (B).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Agreement {
    /// Records both labelled.
    pub compared: u32,
    /// Of those, records with the same labels.
    pub agreed: u32,
    /// Percent of compared records that agree, or none when nothing was compared.
    pub percent: Option<f64>,
    /// Cohen's kappa. Only for single-label sets, and none when it is undefined.
    pub kappa: Option<f64>,
    /// Records only A labelled.
    pub only_a: u32,
    /// Records only B labelled.
    pub only_b: u32,
    /// Records where the two differ.
    pub disagreements: u32,
    /// Of those, records with a recorded decision.
    pub decided: u32,
}

/// Who won a disagreement.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Choice {
    /// The person's own labels.
    LabellerA,
    /// The loaded file's labels.
    LabellerB,
    /// Labels picked by hand.
    Other,
}

impl Choice {
    pub(crate) fn code(self) -> &'static str {
        match self {
            Choice::LabellerA => "a",
            Choice::LabellerB => "b",
            Choice::Other => "other",
        }
    }

    pub(crate) fn from_code(code: &str) -> Option<Self> {
        match code {
            "a" => Some(Choice::LabellerA),
            "b" => Some(Choice::LabellerB),
            "other" => Some(Choice::Other),
            _ => None,
        }
    }
}

/// A recorded decision.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Decision {
    /// Who won.
    pub choice: Choice,
    /// The labels that stand.
    pub labels: Vec<u8>,
    /// Free text name of the person who decided.
    pub decided_by: String,
}

/// One record where the two labellers differ.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Disagreement {
    /// Zero based record index.
    pub index: u32,
    /// The text.
    pub text: String,
    /// Labels from A.
    pub labels_a: Vec<u8>,
    /// Labels from B.
    pub labels_b: Vec<u8>,
    /// The decision, if one was recorded.
    pub decision: Option<Decision>,
}

/// One page of disagreements.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DisagreementPage {
    /// All disagreements.
    pub total: u32,
    /// This page.
    pub items: Vec<Disagreement>,
}

/// Export choices (spec 7.2).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportOptions {
    /// Compare with this loaded file. Without it only the person's own labels are exported.
    #[serde(default)]
    pub review: Option<ReviewId>,
    /// Add who labelled each record.
    #[serde(default)]
    pub keep_labeller: bool,
    /// Write only records both labellers agree on. Needs `review`.
    #[serde(default)]
    pub only_agreed: bool,
}
