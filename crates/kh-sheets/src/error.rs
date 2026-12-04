//! Why an edit was refused, in plain words.

use std::fmt;

/// Cells one workbook may hold.
pub const MAX_FILLED_CELLS: usize = 1_000_000;
/// Longest text one cell may hold, as in Excel.
pub const MAX_CELL_CHARS: usize = 32_767;
/// Most sheets one workbook may hold.
pub const MAX_SHEETS: usize = 64;

/// Why something was refused. Nothing changes when an edit is refused.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SheetsError {
    /// The workbook would hold more than [`MAX_FILLED_CELLS`] cells.
    TooManyCells,
    /// A cell outside the grid.
    OutsideGrid,
    /// No sheet with that number.
    NoSuchSheet,
    /// The sheet name is empty, too long or already used.
    BadSheetName,
    /// The only sheet left cannot be deleted.
    LastSheet,
    /// Too many sheets.
    TooManySheets,
    /// A cell holds more text than [`MAX_CELL_CHARS`].
    TextTooLong,
    /// A number format that cannot be used.
    BadFormat,
    /// Nothing, or far too much, to look for.
    BadSearch,
    /// The rows to sort or the column to sort by do not make sense.
    BadSortRange,
    /// Sorting would change what a formula means.
    SortChangesFormulas,
    /// A filter view with too many tests, a column outside the sheet, or text too long.
    BadFilter,
    /// A chart selection or option that cannot be drawn.
    BadChart(String),
    /// The edit log was written by a newer version.
    JournalVersion(u32),
    /// The edit log is damaged before its last line.
    JournalDamaged(usize),
    /// The saved file could not be turned into a workbook.
    Load(String),
}

impl fmt::Display for SheetsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SheetsError::TooManyCells => f.write_str(
                "This spreadsheet is too big for Sheets. Open it in Clean instead, which handles large files.",
            ),
            SheetsError::OutsideGrid => f.write_str("That cell is outside the sheet."),
            SheetsError::NoSuchSheet => f.write_str("There is no such sheet."),
            SheetsError::BadSheetName => f.write_str("Pick a different name for the sheet."),
            SheetsError::LastSheet => f.write_str("A workbook needs at least one sheet."),
            SheetsError::TooManySheets => f.write_str("This workbook has too many sheets."),
            SheetsError::TextTooLong => f.write_str("That is too much text for one cell."),
            SheetsError::BadFormat => f.write_str("That number format cannot be used."),
            SheetsError::BadSearch => f.write_str("Type the text to look for, up to 255 letters."),
            SheetsError::BadSortRange => {
                f.write_str("Select at least two rows, and sort by a column inside the selection.")
            }
            SheetsError::SortChangesFormulas => f.write_str(
                "These rows were not sorted, because a formula would then read different cells. Change the formulas to use fixed ranges, or sort a copy.",
            ),
            SheetsError::BadFilter => f.write_str(
                "That filter cannot be used. Use up to 5 tests, with columns inside the sheet and short text.",
            ),
            SheetsError::BadChart(why) => f.write_str(why),
            SheetsError::JournalVersion(_) => {
                f.write_str("The saved edits come from a newer version of Kola Hub.")
            }
            SheetsError::JournalDamaged(_) => {
                f.write_str("The saved edits are damaged, so they cannot be restored.")
            }
            SheetsError::Load(why) => write!(f, "The file could not be opened: {why}"),
        }
    }
}

impl std::error::Error for SheetsError {}
