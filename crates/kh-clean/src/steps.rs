//! The step list: typed steps, saved as versioned JSON, with undo and redo along the list.

use serde::{Deserialize, Serialize};

/// Version written into saved step lists. A file with a newer version is refused. Version 1 lists
/// (before the set-cell step) still load. The steps added later (split, join, find and replace, fill,
/// case, remove and move column, keep rows, flag range) did not change the version: an older app
/// refuses a list holding them as unreadable, and never reads one wrongly.
pub const STEP_LIST_VERSION: u32 = 2;
/// Longest value a cell fix may hold, the same as the longest cell the CSV reader opens.
const MAX_FIX_BYTES: usize = 1 << 20;

/// Most pieces one split may make. This keeps a split from creating an unbounded number of columns.
pub const MAX_SPLIT_PARTS: usize = 10;
/// Most columns one join may take.
pub const MAX_JOIN_COLUMNS: usize = 10;
/// Longest text to find, to match, or to use as a separator or a new name.
pub const MAX_TEXT_BYTES: usize = 200;
/// Longest replacement text.
pub const MAX_REPLACEMENT_BYTES: usize = 1000;

/// How letters are changed by the change-case step.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum CaseStyle {
    /// ALL CAPITALS.
    Upper,
    /// all small letters.
    Lower,
    /// The First Letter Of Each Word In Capitals.
    Title,
}

/// The test a "keep only rows that" step applies to one column. Rows that fail it are removed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum RowTest {
    /// The cell is exactly this text, ignoring spaces at its ends.
    Equals {
        /// The text to match.
        text: String,
        /// Capital and small letters count as different.
        match_case: bool,
    },
    /// The cell holds this text somewhere.
    Contains {
        /// The text to look for. Not empty.
        text: String,
        /// Capital and small letters count as different.
        match_case: bool,
    },
    /// The cell is empty or only spaces.
    IsEmpty,
    /// The cell is a number between two limits, both included. Cells that are not numbers do not match.
    NumberRange {
        /// Lowest number kept. Empty means no lower limit.
        min: String,
        /// Highest number kept. Empty means no upper limit.
        max: String,
    },
}

/// The type a column can be changed to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum TargetType {
    /// Plain text, with spaces trimmed.
    Text,
    /// A number: currency words and thousands commas are removed.
    Number,
    /// A real date, day first.
    Date,
}

/// One group of spellings the person chose to merge.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SpellingGroup {
    /// The spelling every variant becomes.
    pub canonical: String,
    /// The spellings that change. May include the canonical one.
    pub variants: Vec<String>,
}

/// One replayable operation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum Step {
    /// Remove spaces at the start and end of cells. `columns` of `None` means every column.
    TrimSpaces {
        /// Columns to trim, by name.
        columns: Option<Vec<String>>,
    },
    /// Turn dates in many shapes into `YYYY-MM-DD`. Unreadable dates are left and flagged.
    MakeDates {
        /// Column name.
        column: String,
        /// Read `12/11/2026` as 12 November. The default.
        day_first: bool,
    },
    /// Turn text such as `UGX 3,500` into the number `3500`. Empty and unreadable cells are flagged.
    TextToNumbers {
        /// Column name.
        column: String,
    },
    /// Give each group of spellings one spelling.
    MergeSpellings {
        /// Column name.
        column: String,
        /// The groups the person ticked.
        groups: Vec<SpellingGroup>,
    },
    /// Keep the first of any rows that are exactly the same.
    RemoveDuplicateRows,
    /// Remove rows where every cell is empty.
    RemoveEmptyRows,
    /// Give a column a new name.
    RenameColumn {
        /// Current name.
        from: String,
        /// New name.
        to: String,
    },
    /// Change what a column holds.
    ChangeType {
        /// Column name.
        column: String,
        /// New type.
        to: TargetType,
    },
    /// Put a typed value in one cell. The row is the row of the file the steps start from, so the fix
    /// stays with its row when other steps are added, moved or removed.
    SetCell {
        /// Row in the file the steps start from, counting from zero.
        source_row: usize,
        /// Column name when this step runs.
        column: String,
        /// The value to put there.
        value: String,
    },
    /// Cut a column at a separator into several new columns beside it. The column stays.
    SplitColumn {
        /// Column name.
        column: String,
        /// The text to cut at. Not empty.
        separator: String,
        /// How many new columns. Anything left over stays in the last one.
        parts: usize,
    },
    /// Put several columns into one new column. The columns stay. Empty cells are left out.
    JoinColumns {
        /// The columns to join, in order.
        columns: Vec<String>,
        /// Text put between the pieces.
        separator: String,
        /// Name of the new column.
        name: String,
    },
    /// Replace every place a piece of text appears. Plain text only.
    FindReplace {
        /// Column name.
        column: String,
        /// The text to find. Not empty.
        find: String,
        /// The text to put instead. May be empty, which removes the text.
        replace: String,
        /// Capital and small letters count as different.
        match_case: bool,
    },
    /// Put a value in every empty cell of a column.
    FillEmpty {
        /// Column name.
        column: String,
        /// The value to put in.
        value: String,
    },
    /// Change capital and small letters.
    ChangeCase {
        /// Column name.
        column: String,
        /// How to change them.
        style: CaseStyle,
    },
    /// Take a column out.
    RemoveColumn {
        /// Column name.
        column: String,
    },
    /// Move a column to stand before another one, or to the end.
    MoveColumn {
        /// Column name.
        column: String,
        /// The column to stand before. `None` means the end.
        before: Option<String>,
    },
    /// Keep only the rows that pass a test. The others are removed.
    KeepRows {
        /// Column name.
        column: String,
        /// The test.
        test: RowTest,
    },
    /// Mark numbers outside a range for a person. Nothing is changed.
    FlagOutsideRange {
        /// Column name.
        column: String,
        /// Lowest number allowed. Empty means no lower limit.
        min: String,
        /// Highest number allowed. Empty means no upper limit.
        max: String,
    },
}

impl Step {
    /// A short plain name for the step list.
    pub fn default_name(&self) -> String {
        match self {
            Step::TrimSpaces { .. } => "Trim spaces".into(),
            Step::MakeDates { column, .. } => format!("Make dates real in {column}"),
            Step::TextToNumbers { column } => format!("Turn {column} into numbers"),
            Step::MergeSpellings { column, .. } => format!("One spelling per name in {column}"),
            Step::RemoveDuplicateRows => "Remove duplicate rows".into(),
            Step::RemoveEmptyRows => "Remove empty rows".into(),
            Step::RenameColumn { from, to } => format!("Rename {from} to {to}"),
            Step::ChangeType { column, .. } => format!("Change type of {column}"),
            Step::SetCell { column, .. } => format!("Fix a cell in {column}"),
            Step::SplitColumn { column, .. } => format!("Split {column}"),
            Step::JoinColumns { name, .. } => format!("Join columns into {name}"),
            Step::FindReplace { column, .. } => format!("Find and replace in {column}"),
            Step::FillEmpty { column, .. } => format!("Fill empty cells in {column}"),
            Step::ChangeCase { column, .. } => format!("Change letters in {column}"),
            Step::RemoveColumn { column } => format!("Remove column {column}"),
            Step::MoveColumn { column, .. } => format!("Move column {column}"),
            Step::KeepRows { column, .. } => format!("Keep only some rows by {column}"),
            Step::FlagOutsideRange { column, .. } => {
                format!("Mark numbers outside a range in {column}")
            }
        }
    }

    /// Checks the sizes and limits of a step, so a step read from a file or sent by the interface
    /// cannot ask for something unbounded. Columns are not looked up here, because that needs a table.
    pub fn validate(&self) -> Result<(), String> {
        let too_long = |what: &str| format!("{what} is too long");
        match self {
            Step::SplitColumn {
                separator, parts, ..
            } => {
                if separator.is_empty() {
                    return Err("choose the text to split at".into());
                }
                if separator.len() > MAX_TEXT_BYTES {
                    return Err(too_long("the text to split at"));
                }
                if !(2..=MAX_SPLIT_PARTS).contains(parts) {
                    return Err(format!(
                        "choose between 2 and {MAX_SPLIT_PARTS} new columns"
                    ));
                }
            }
            Step::JoinColumns {
                columns,
                separator,
                name,
            } => {
                if !(2..=MAX_JOIN_COLUMNS).contains(&columns.len()) {
                    return Err(format!(
                        "choose between 2 and {MAX_JOIN_COLUMNS} columns to join"
                    ));
                }
                let mut seen: Vec<&String> = Vec::new();
                for c in columns {
                    if seen.contains(&c) {
                        return Err("each column can be joined only once".into());
                    }
                    seen.push(c);
                }
                if name.trim().is_empty() {
                    return Err("give the new column a name".into());
                }
                if name.len() > MAX_TEXT_BYTES || separator.len() > MAX_TEXT_BYTES {
                    return Err(too_long("the name or the text between pieces"));
                }
            }
            Step::FindReplace { find, replace, .. } => {
                if find.is_empty() {
                    return Err("choose the text to find".into());
                }
                if find.len() > MAX_TEXT_BYTES {
                    return Err(too_long("the text to find"));
                }
                if replace.len() > MAX_REPLACEMENT_BYTES {
                    return Err(too_long("the text to put instead"));
                }
            }
            Step::FillEmpty { value, .. } if value.len() > MAX_FIX_BYTES => {
                return Err(too_long("the value"));
            }
            Step::KeepRows { test, .. } => match test {
                RowTest::Equals { text, .. } if text.len() > MAX_TEXT_BYTES => {
                    return Err(too_long("the text to match"));
                }
                RowTest::Contains { text, .. } if text.is_empty() => {
                    return Err("choose the text to look for".into());
                }
                RowTest::Contains { text, .. } if text.len() > MAX_TEXT_BYTES => {
                    return Err(too_long("the text to look for"));
                }
                RowTest::NumberRange { min, max } => crate::rows::check_range(min, max)?,
                _ => {}
            },
            Step::FlagOutsideRange { min, max, .. } => crate::rows::check_range(min, max)?,
            _ => {}
        }
        Ok(())
    }
}

/// A step with its name and an on/off switch.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StepEntry {
    /// Name shown in the list.
    pub name: String,
    /// Disabled steps stay in the list but do nothing.
    pub enabled: bool,
    /// The operation.
    pub step: Step,
}

/// Why a saved step list could not be loaded.
#[derive(Debug, PartialEq, Eq)]
pub enum StepListError {
    /// The text is not a step list.
    Unreadable(String),
    /// Saved by a newer Kola Hub.
    TooNew(u32),
}

impl std::fmt::Display for StepListError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            StepListError::Unreadable(why) => write!(f, "these steps could not be read: {why}"),
            StepListError::TooNew(_) => {
                write!(
                    f,
                    "these steps were saved by a newer Kola Hub. Update to open them"
                )
            }
        }
    }
}

impl std::error::Error for StepListError {}

/// An ordered list of steps. Undo takes the last step off the list and keeps it for redo.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StepList {
    version: u32,
    /// The steps, in the order they run.
    pub steps: Vec<StepEntry>,
    #[serde(skip)]
    redo: Vec<StepEntry>,
}

impl Default for StepList {
    fn default() -> Self {
        Self {
            version: STEP_LIST_VERSION,
            steps: Vec::new(),
            redo: Vec::new(),
        }
    }
}

impl StepList {
    /// An empty list.
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds a step at the end. This clears anything that could have been redone.
    pub fn push(&mut self, step: Step) {
        self.redo.clear();
        self.steps.push(StepEntry {
            name: step.default_name(),
            enabled: true,
            step,
        });
    }

    /// Takes the last step off the list. Returns false when the list is empty.
    pub fn undo(&mut self) -> bool {
        match self.steps.pop() {
            Some(entry) => {
                self.redo.push(entry);
                true
            }
            None => false,
        }
    }

    /// Puts back the step that undo took off. Returns false when there is nothing to redo.
    pub fn redo(&mut self) -> bool {
        match self.redo.pop() {
            Some(entry) => {
                self.steps.push(entry);
                true
            }
            None => false,
        }
    }

    /// Moves a step to a new place. Returns false when an index is out of range.
    pub fn move_step(&mut self, from: usize, to: usize) -> bool {
        if from >= self.steps.len() || to >= self.steps.len() {
            return false;
        }
        self.redo.clear();
        let entry = self.steps.remove(from);
        self.steps.insert(to, entry);
        true
    }

    /// Turns a step on or off. Returns false when the index is out of range.
    pub fn set_enabled(&mut self, index: usize, enabled: bool) -> bool {
        self.redo.clear();
        self.steps
            .get_mut(index)
            .map(|e| e.enabled = enabled)
            .is_some()
    }

    /// Deletes a step. Returns false when the index is out of range.
    pub fn remove(&mut self, index: usize) -> bool {
        if index >= self.steps.len() {
            return false;
        }
        self.redo.clear();
        self.steps.remove(index);
        true
    }

    /// A copy without the typed cell fixes, for steps kept to run on another file, where a row number
    /// means a different row.
    pub fn without_cell_fixes(&self) -> StepList {
        StepList {
            version: STEP_LIST_VERSION,
            steps: self
                .steps
                .iter()
                .filter(|e| !matches!(e.step, Step::SetCell { .. }))
                .cloned()
                .collect(),
            redo: Vec::new(),
        }
    }

    /// The steps that will run.
    pub fn enabled_steps(&self) -> impl Iterator<Item = &Step> {
        self.steps.iter().filter(|e| e.enabled).map(|e| &e.step)
    }

    /// Saves the list as JSON.
    pub fn to_json(&self) -> String {
        // A list of plain strings and numbers always serialises.
        serde_json::to_string_pretty(self).unwrap_or_default()
    }

    /// Loads a list saved by [`StepList::to_json`].
    pub fn from_json(text: &str) -> Result<Self, StepListError> {
        let mut list: StepList =
            serde_json::from_str(text).map_err(|e| StepListError::Unreadable(e.to_string()))?;
        if list.version > STEP_LIST_VERSION {
            return Err(StepListError::TooNew(list.version));
        }
        let too_long = |e: &StepEntry| matches!(&e.step, Step::SetCell { value, .. } if value.len() > MAX_FIX_BYTES);
        if list.steps.iter().chain(&list.redo).any(too_long) {
            return Err(StepListError::Unreadable("a typed cell is too long".into()));
        }
        if let Some(why) = list
            .steps
            .iter()
            .chain(&list.redo)
            .find_map(|e| e.step.validate().err())
        {
            return Err(StepListError::Unreadable(why));
        }
        // Saved again, an older list may now hold steps that only this version reads.
        list.version = STEP_LIST_VERSION;
        Ok(list)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn list() -> StepList {
        let mut l = StepList::new();
        l.push(Step::TrimSpaces { columns: None });
        l.push(Step::RemoveDuplicateRows);
        l.push(Step::RemoveEmptyRows);
        l
    }

    #[test]
    fn undo_and_redo_walk_along_the_list() {
        let mut l = list();
        assert!(l.undo() && l.undo());
        assert_eq!(l.steps.len(), 1);
        assert!(l.redo());
        assert_eq!(l.steps[1].step, Step::RemoveDuplicateRows);
        l.push(Step::RemoveEmptyRows);
        assert!(!l.redo(), "a new step clears redo");
        assert!(!StepList::new().undo());
    }

    #[test]
    fn reorder_disable_delete() {
        let mut l = list();
        assert!(l.move_step(2, 0));
        assert_eq!(l.steps[0].step, Step::RemoveEmptyRows);
        assert!(l.set_enabled(0, false));
        assert_eq!(l.enabled_steps().count(), 2);
        assert!(l.remove(1));
        assert!(!l.remove(5) && !l.move_step(0, 9) && !l.set_enabled(9, true));
    }

    #[test]
    fn a_version_1_list_still_loads_and_is_saved_as_the_current_version() {
        let old = r#"{"version":1,"steps":[{"name":"Trim spaces","enabled":true,
            "step":{"type":"trimSpaces","columns":null}}]}"#;
        let l = StepList::from_json(old).unwrap();
        assert_eq!(l.steps.len(), 1);
        assert!(
            l.to_json()
                .contains(&format!("\"version\": {STEP_LIST_VERSION}"))
        );
    }

    #[test]
    fn a_saved_list_with_an_oversized_cell_fix_is_refused() {
        let mut l = list();
        l.push(Step::SetCell {
            source_row: 0,
            column: "price".into(),
            value: "9".repeat(MAX_FIX_BYTES + 1),
        });
        assert!(matches!(
            StepList::from_json(&l.to_json()),
            Err(StepListError::Unreadable(_))
        ));
    }

    #[test]
    fn cell_fixes_can_be_left_out_of_a_reusable_list() {
        let mut l = list();
        l.push(Step::SetCell {
            source_row: 4,
            column: "price".into(),
            value: "900".into(),
        });
        let json = l.to_json();
        assert!(json.contains("\"sourceRow\": 4"));
        assert_eq!(StepList::from_json(&json).unwrap(), l);
        assert_eq!(l.without_cell_fixes().steps.len(), 3);
    }

    #[test]
    fn json_round_trip_and_version_gate() {
        let mut l = list();
        l.push(Step::MakeDates {
            column: "date".into(),
            day_first: true,
        });
        let back = StepList::from_json(&l.to_json()).unwrap();
        assert_eq!(back, l);
        assert!(l.to_json().contains("\"dayFirst\": true"));
        let newer = l.to_json().replace("\"version\": 2", "\"version\": 3");
        assert_eq!(StepList::from_json(&newer), Err(StepListError::TooNew(3)));
        assert!(matches!(
            StepList::from_json("nope"),
            Err(StepListError::Unreadable(_))
        ));
    }
}
