// Shapes of the Docs commands. The Rust types in kh-service/src/docs*.rs are the source; the contract
// check (scripts/check-contract.sh) compares real results with these.

import type { SavedFile } from "../../types.js";

export type { SavedFile };

export interface Span {
  text: string;
  bold?: boolean;
  italic?: boolean;
  link?: string;
}

export interface ListItem {
  spans: Span[];
  children?: Block[];
}

export type Block =
  | { type: "heading"; level: number; spans: Span[] }
  | { type: "paragraph"; spans: Span[] }
  | { type: "list"; ordered: boolean; start: number; items: ListItem[] }
  | { type: "table"; header: Span[][]; rows: Span[][][] }
  | { type: "picture"; name: string; alt: string }
  | { type: "pageBreak" };

export interface Document {
  blocks: Block[];
}

export interface OutlineEntry {
  block: number;
  level: number;
  text: string;
}

export interface DocState {
  canUndo: boolean;
  canRedo: boolean;
  dirty: boolean;
  /** True when the text came from a crash journal and not from the file. */
  recovered: boolean;
  /** True when the safety copy is behind the page; ask for a checkpoint soon. */
  journalBehind: boolean;
  wordCount: number;
  outline: OutlineEntry[];
}

export type MarkdownDroppedKind =
  | "blockQuotes"
  | "code"
  | "horizontalRules"
  | "strikethrough"
  | "rawHtml";

export interface MarkdownDropped {
  kind: MarkdownDroppedKind;
  count: number;
}

export interface DocSessionView {
  sessionId: string;
  fileName: string;
  document: Document;
  state: DocState;
  recoveryKeptAside?: boolean;
  droppedMarks?: MarkdownDropped[];
}

export interface DocChange {
  document: Document;
  state: DocState;
}

export interface DocSaved {
  file: SavedFile;
  state: DocState;
}

export interface DocRow {
  id: string;
  name: string;
  sizeBytes: number;
  kind: "markdown" | "word";
  hasRecovery: boolean;
}

export interface PictureRow {
  id: string;
  name: string;
  sizeBytes: number;
}

export interface PictureData {
  mime: "image/png" | "image/jpeg" | "image/gif";
  base64: string;
}

export interface FindOptions {
  matchCase?: boolean;
  wholeWord?: boolean;
}

export interface FindMatch {
  ordinal: number;
  block: number;
  context: string;
}

export interface ReplaceResult {
  replaced: number;
  change: DocChange;
}

export type LeftOutKind =
  | "trackedChanges"
  | "comments"
  | "footnotes"
  | "textBoxes"
  | "equations"
  | "drawings"
  | "pictures"
  | "objects"
  | "headersFooters"
  | "mergedCells"
  | "nestedTables"
  | "macros"
  | "links"
  | "tooLong";

export interface LeftOut {
  kind: LeftOutKind;
  count: number;
}

export interface ImportReport {
  file: SavedFile;
  pictures: number;
  leftOut: LeftOut[];
}

export interface ExportReport {
  file: SavedFile;
  skippedPictures: string[];
}

export type DocTemplate = "blank" | "report" | "minutes" | "letter";

export type TableFileKind = "csv" | "xlsx";

export interface TableFileRow {
  id: string;
  name: string;
  sizeBytes: number;
  kind: TableFileKind;
}

export interface TableSourceInfo {
  kind: TableFileKind;
  sheets: string[];
  sheet: string | null;
  columns: string[];
  rowCount: number;
  maxRows: number;
  maxColumns: number;
}

export interface TableInsertBlock {
  block: Block;
  totalRows: number;
  keptRows: number;
  totalColumns: number;
  keptColumns: number;
}
