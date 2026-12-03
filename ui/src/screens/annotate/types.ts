// Shapes of the Annotate commands. They match the Rust types; scripts/check-contract.sh compares them.

export interface LabelDef {
  key: number;
  name: string;
  description: string;
  colour: string;
}

export interface SetSpec {
  name: string;
  multi: boolean;
  notes: string;
  labeller: string;
  labels: LabelDef[];
}

export interface SetInfo extends SetSpec {
  id: number;
  packId: string;
  recordCount: number;
}

export interface AnnotateSession {
  sessionId: string;
  sets: SetInfo[];
}

export interface FileColumns {
  fileName: string;
  sheets: string[];
  sheet: string | null;
  columns: string[];
  rowCount: number;
}

export interface ExportedFile {
  name: string;
}

export type ExportFormat = "csv" | "jsonl";

export interface Progress {
  total: number;
  labelled: number;
  skipped: number;
  flagged: number;
  cursor: number;
  done: boolean;
}

export interface RecordView {
  index: number;
  text: string;
  labels: number[];
  skipped: boolean;
  flagged: boolean;
}

export interface RecentItem {
  index: number;
  snippet: string;
  labels: number[];
  skipped: boolean;
}

export interface QueueView {
  current: RecordView | null;
  progress: Progress;
  canUndo: boolean;
  canRedo: boolean;
  recent: RecentItem[];
}

export type RejectReason =
  | "outOfRange"
  | "hashMismatch"
  | "unknownLabel"
  | "badLabels"
  | "duplicate";

export interface Rejected {
  index: number;
  reason: RejectReason;
}

export interface LabelsReport {
  reviewId: number;
  labeller: string;
  accepted: number;
  rejectedCount: number;
  rejected: Rejected[];
}

export interface ReviewInfo {
  id: number;
  labeller: string;
}

export interface Agreement {
  compared: number;
  agreed: number;
  percent: number | null;
  kappa: number | null;
  onlyA: number;
  onlyB: number;
  disagreements: number;
  decided: number;
}

export type Choice = "labellerA" | "labellerB" | "other";

export interface Decision {
  choice: Choice;
  labels: number[];
  decidedBy: string;
}

export interface Disagreement {
  index: number;
  text: string;
  labelsA: number[];
  labelsB: number[];
  decision: Decision | null;
}

export interface DisagreementPage {
  total: number;
  items: Disagreement[];
}

export interface ExportOptions {
  review?: number | null;
  keepLabeller?: boolean;
  onlyAgreed?: boolean;
}
