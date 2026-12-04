// Shapes of the Sheets commands. They follow the serde output of `kh-sheets` and
// `kh_service::sheets`; `scripts/check-contract.sh` compares them with real results.

import type { SavedFile } from "../../types.js";

export type NumberFormat =
  | { kind: "general" }
  | { kind: "number"; decimals: number; thousands: boolean }
  | { kind: "percent"; decimals: number }
  | { kind: "currency"; code: string; decimals: number }
  | { kind: "date" };

export type ValueKind = "empty" | "number" | "text" | "bool" | "error";

export interface CellView {
  text: string;
  kind: ValueKind;
  /** The formula with its `=`, for the edit bar. Null for a plain value. */
  formula: string | null;
  /** What the editor starts with: the formula, or the value without its number format. */
  input: string;
  /** True when the number is the one saved in the file because Sheets cannot calculate the formula. */
  saved: boolean;
  format: NumberFormat;
}

export interface WindowView {
  col0: number;
  row0: number;
  rows: CellView[][];
  /** Columns the sheet reaches, for the scroll bars. */
  columns: number;
  totalRows: number;
  frozenRows: number;
  /** Widths of the columns in this window, in characters. */
  widths: number[];
}

/** Both corners are inclusive and either may come first. Counted from zero. */
export interface Range {
  col0: number;
  row0: number;
  col1: number;
  row1: number;
}

export type Axis = "row" | "column";
export type FillDirection = "down" | "right";
export type SheetFormat = "csv" | "xlsx";

export type BlockValue =
  | { kind: "empty" }
  | { kind: "number"; value: number }
  | { kind: "text"; value: string }
  | { kind: "bool"; value: boolean }
  | { kind: "error"; value: string }
  | { kind: "formula"; value: string };

export interface BlockCell {
  value: BlockValue;
  format: NumberFormat | null;
}

/** Cells taken with `sheets_copy`, to be sent back to `sheets_paste`. */
export interface Block {
  /** Where the top left cell came from, as [column, row]. Null for text from outside. */
  origin: [number, number] | null;
  rows: BlockCell[][];
}

export interface SheetFile {
  id: string;
  name: string;
  sizeBytes: number;
  format: SheetFormat;
  /** Too big for Sheets: send the person to Clean. */
  tooBig: boolean;
  hasRecovery: boolean;
}

export interface SortKey {
  col: number;
  descending: boolean;
}

export type FilterTest =
  | { test: "contains"; text: string }
  | { test: "equals"; text: string }
  | { test: "greater"; number: number }
  | { test: "less"; number: number }
  | { test: "blank" }
  | { test: "notBlank" };

export interface FilterRule {
  col: number;
  test: FilterTest;
}

export interface FilterQuery {
  header: boolean;
  rules: FilterRule[];
  offset: number;
  count: number;
  col0: number;
  cols: number;
}

export interface FilterRow {
  row: number;
  cells: CellView[];
}

export interface FilterPage {
  col0: number;
  matching: number;
  scanned: number;
  offset: number;
  heading: FilterRow | null;
  rows: FilterRow[];
}

export interface SheetInfo {
  name: string;
  columns: number;
  rows: number;
  frozenRows: number;
  chartCount: number;
}

export type SheetChartKind =
  | "bar"
  | "stackedBar"
  | "line"
  | "area"
  | "pie"
  | "donut"
  | "scatter";

export interface SheetChartSeries {
  name: string;
  values: (number | null)[];
  points: [number, number][];
}

export interface SheetChartData {
  id: number;
  kind: SheetChartKind;
  range: Range;
  header: boolean;
  title: string;
  xLabel: string | null;
  yLabel: string | null;
  categories: string[];
  series: SheetChartSeries[];
  truncatedSeries: number;
  skippedNonNumbers: number;
  error: string | null;
}

export interface SheetsState {
  sheets: SheetInfo[];
  canUndo: boolean;
  canRedo: boolean;
  /** Edits that are not saved in a file. */
  dirty: boolean;
  /** False when edits can no longer be written to the recovery file. */
  recoveryOn: boolean;
  filledCells: number;
}

export interface SheetsSession {
  sessionId: string;
  fileName: string;
  format: SheetFormat;
  state: SheetsState;
  notKept: string[];
  notices: string[];
  /** Edits brought back from an earlier session that ended without saving. */
  recoveredEdits: number;
}

export interface SheetsSaved {
  file: SavedFile;
  formulasKeptAsText: number;
  notKept: string[];
  state: SheetsState;
}

export interface FindOptions {
  matchCase: boolean;
  wholeCell: boolean;
  /** Look inside formulas too. Off, formulas are never touched. */
  formulas: boolean;
}

export interface SheetsReplaced {
  state: SheetsState;
  replaced: number;
  /** Formulas left alone because the new text would not be a formula Sheets can calculate. */
  skipped: number;
}
