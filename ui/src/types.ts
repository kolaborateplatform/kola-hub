export type Route =
  | "home"
  | "files"
  | "clean"
  | "sheets"
  | "dashboards"
  | "annotate"
  | "docs"
  | "slides"
  | "posters"
  | "backup"
  | "settings"
  | "help";
export type CleanTab = "profile" | "fix" | "reuse";

export interface AppInfo {
  version: string;
}

export type MessageValue = string | { one: string; other: string };
export type StringCatalogue = Record<string, MessageValue>;

export type TextSize = "normal" | "large" | "larger";

export interface Settings {
  language: string;
  updateCheck: boolean;
  storageLimit: number;
  trashRetentionDays: number;
  labellerName: string | null;
  aiAccess: boolean;
  helperName: string | null;
  helperContact: string | null;
  textSize: TextSize;
  highContrast: boolean;
}

export interface RecentProject {
  id: string;
  name: string;
  lastOpened: number;
  available: boolean;
}

export interface RepairReport {
  finishedMoves: number;
  rolledBack: number;
  recovered: number;
  dropped: number;
}

export type BudgetStatus = "ok" | "warn" | "over";

export interface StorageBudget {
  usedBytes: number;
  limitBytes: number;
  status: BudgetStatus;
}

export interface ProjectView {
  id: string;
  name: string;
  recovered: RepairReport;
  budget: StorageBudget;
}

export type FileKind = "csv" | "xlsx" | "markdown" | "word" | "dashboard" | "slides" | "design" | "other";

export interface FileRow {
  id: string;
  name: string;
  sizeBytes: number;
  kind: FileKind;
  hasSteps: boolean;
}

export interface TrashItem {
  id: string;
  name: string;
  deletedAt: number;
  sizeBytes: number;
  recovered: boolean;
}

export interface BackupProgress {
  files: number;
  bytes: number;
}

export interface CreateReport {
  files: number;
  bytes: number;
  skipped: string[];
}

export interface RestoreReport {
  files: number;
  bytes: number;
}

export interface TestReport {
  files: number;
  bytes: number;
  sampled: number;
}

export type DetectedType = "empty" | "number" | "date" | "text";

export type IssueKind =
  | "duplicateRows"
  | "extraSpaces"
  | "datesNotReal"
  | "unreadableDates"
  | "numbersWithText"
  | "unreadableNumbers"
  | "emptyCells";

export interface CellRef {
  row: number;
  column: number;
}

export interface Issue {
  kind: IssueKind;
  column: string | null;
  count: number;
  cells: CellRef[];
}

export interface ColumnProfile {
  name: string;
  detectedType: DetectedType;
  shareNotFitting: number;
  notFitting: number;
  distinct: number;
  empty: number;
}

export interface Profile {
  rows: number;
  columns: ColumnProfile[];
  wrongCells: number;
  duplicateRows: number;
  issues: Issue[];
}

export type TargetType = "text" | "number" | "date";

export interface SpellingGroup {
  canonical: string;
  variants: string[];
}

export type Step =
  | { type: "trimSpaces"; columns: string[] | null }
  | { type: "makeDates"; column: string; dayFirst: boolean }
  | { type: "textToNumbers"; column: string }
  | { type: "mergeSpellings"; column: string; groups: SpellingGroup[] }
  | { type: "removeDuplicateRows" }
  | { type: "removeEmptyRows" }
  | { type: "renameColumn"; from: string; to: string }
  | { type: "changeType"; column: string; to: TargetType }
  | { type: "setCell"; sourceRow: number; column: string; value: string }
  | { type: "splitColumn"; column: string; separator: string; parts: number }
  | { type: "joinColumns"; columns: string[]; separator: string; name: string }
  | { type: "findReplace"; column: string; find: string; replace: string; matchCase: boolean }
  | { type: "fillEmpty"; column: string; value: string }
  | { type: "changeCase"; column: string; style: CaseStyle }
  | { type: "removeColumn"; column: string }
  | { type: "moveColumn"; column: string; before: string | null }
  | { type: "keepRows"; column: string; test: RowTest }
  | { type: "flagOutsideRange"; column: string; min: string; max: string };

export type CaseStyle = "upper" | "lower" | "title";

export type RowTest =
  | { kind: "equals"; text: string; matchCase: boolean }
  | { kind: "contains"; text: string; matchCase: boolean }
  | { kind: "isEmpty" }
  | { kind: "numberRange"; min: string; max: string };

export interface StepEntry {
  name: string;
  enabled: boolean;
  step: Step;
}

export type Reason = "emptyNumber" | "unreadableNumber" | "unreadableDate" | "outsideRange";

export interface NeedsPerson {
  row: number;
  column: number;
  sourceRow: number;
  columnName: string;
  value: string;
  reason: Reason;
}

export interface ReplaySummary {
  rowsIn: number;
  rowsOut: number;
  rowsNeedingPerson: number;
}

export interface CleanState {
  steps: StepEntry[];
  canUndo: boolean;
  canRedo: boolean;
  summary: ReplaySummary;
  needsPerson: NeedsPerson[];
  rowCount: number;
  columns: string[];
  /** Set when the saved steps cannot run on this file. */
  blocked: Blocked | null;
}

export interface Blocked {
  report: MatchReport;
  message: string;
}

export type CleanFormat = "csv" | "xlsx";

export interface CleanSession {
  sessionId: string;
  fileName: string;
  rowCount: number;
  columns: string[];
  state: CleanState;
  format: CleanFormat;
  /** Every sheet of an Excel file, in order. Empty for CSV. */
  sheets: string[];
  /** The sheet that is open, or null for CSV. */
  sheet: string | null;
  /** Things the cleaned copy will not hold, in plain words. */
  notKept: string[];
  /** How the file was read (renamed headers, skipped blank lines, Windows-1252), in plain words. */
  notices: string[];
}

export interface CleanWindow {
  start: number;
  columns: string[];
  rows: string[][];
}

export interface PreviewCell {
  old: string;
  new: string;
  changed: boolean;
  needsPerson: boolean;
}

export interface PreviewRow {
  sourceRow: number;
  removed: boolean;
  cells: PreviewCell[];
}

export interface Preview {
  columns: string[];
  newColumns: string[];
  rows: PreviewRow[];
}

export interface SavedFile {
  id: string;
  name: string;
}

/** What Save gives back: the new file, and a note when it is a CSV copy of an Excel file. */
export interface CleanSaved extends SavedFile {
  note: string | null;
}

export interface ColumnMatch {
  name: string;
  found: boolean;
  repeated: boolean;
}

export interface MatchReport {
  columns: ColumnMatch[];
}

export interface ReuseResult {
  report: MatchReport;
  state: CleanState | null;
}

export interface BenchMeta {
  columns: string[];
  rowCount: number;
  benchMode: boolean;
  error: string | null;
}

export interface BenchWindow {
  start: number;
  rows: string[][];
}

export interface UpdateOffer {
  version: string;
  notes: string;
  size: number;
  downloaded: boolean;
}

export interface UpdateStatus {
  supported: boolean;
  offer: UpdateOffer | null;
}
