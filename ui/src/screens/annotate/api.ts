// Annotate commands. File and folder choosing happens in Rust; commands that choose a file return null
// when the person cancels.
import { invoke } from "../../api.js";
import type {
  Agreement,
  AnnotateSession,
  Choice,
  Decision,
  DisagreementPage,
  ExportFormat,
  ExportOptions,
  ExportedFile,
  FileColumns,
  LabelsReport,
  QueueView,
  RecordView,
  ReviewInfo,
  SetInfo,
  SetSpec,
} from "./types.js";

export const annotateApi = {
  open: (projectId: string): Promise<AnnotateSession> =>
    invoke<AnnotateSession>("annotate_open", { projectId }),
  close: (sessionId: string): Promise<void> => invoke<void>("annotate_close", { sessionId }),
  sets: (sessionId: string): Promise<SetInfo[]> =>
    invoke<SetInfo[]>("annotate_sets", { sessionId }),
  fileColumns: (sessionId: string, fileId: string, sheet: string | null = null): Promise<FileColumns> =>
    invoke<FileColumns>("annotate_file_columns", { sessionId, fileId, sheet }),
  createSet: (
    sessionId: string,
    fileId: string,
    sheet: string | null,
    column: number,
    spec: SetSpec,
  ): Promise<SetInfo> =>
    invoke<SetInfo>("annotate_create_set", { sessionId, fileId, sheet, column, spec }),
  updateSet: (sessionId: string, setId: number, spec: SetSpec): Promise<SetInfo> =>
    invoke<SetInfo>("annotate_update_set", { sessionId, setId, spec }),
  deleteSet: (sessionId: string, setId: number): Promise<void> =>
    invoke<void>("annotate_delete_set", { sessionId, setId }),
  queue: (sessionId: string, setId: number): Promise<QueueView> =>
    invoke<QueueView>("annotate_queue", { sessionId, setId }),
  label: (sessionId: string, setId: number, key: number): Promise<QueueView> =>
    invoke<QueueView>("annotate_label", { sessionId, setId, key }),
  skip: (sessionId: string, setId: number): Promise<QueueView> =>
    invoke<QueueView>("annotate_skip", { sessionId, setId }),
  toggleFlag: (sessionId: string, setId: number): Promise<QueueView> =>
    invoke<QueueView>("annotate_toggle_flag", { sessionId, setId }),
  undo: (sessionId: string, setId: number): Promise<QueueView> =>
    invoke<QueueView>("annotate_undo", { sessionId, setId }),
  redo: (sessionId: string, setId: number): Promise<QueueView> =>
    invoke<QueueView>("annotate_redo", { sessionId, setId }),
  moveTo: (sessionId: string, setId: number, index: number): Promise<QueueView> =>
    invoke<QueueView>("annotate_move_to", { sessionId, setId, index }),
  moveBy: (sessionId: string, setId: number, delta: number): Promise<QueueView> =>
    invoke<QueueView>("annotate_move_by", { sessionId, setId, delta }),
  records: (
    sessionId: string,
    setId: number,
    start: number,
    count: number,
  ): Promise<RecordView[]> =>
    invoke<RecordView[]>("annotate_records", { sessionId, setId, start, count }),
  packMake: (sessionId: string, setId: number): Promise<ExportedFile | null> =>
    invoke<ExportedFile | null>("annotate_pack_make", { sessionId, setId }),
  packOpen: (sessionId: string, labeller: string): Promise<SetInfo | null> =>
    invoke<SetInfo | null>("annotate_pack_open", { sessionId, labeller }),
  labelsSave: (sessionId: string, setId: number): Promise<ExportedFile | null> =>
    invoke<ExportedFile | null>("annotate_labels_save", { sessionId, setId }),
  labelsLoad: (sessionId: string, setId: number): Promise<LabelsReport | null> =>
    invoke<LabelsReport | null>("annotate_labels_load", { sessionId, setId }),
  reviews: (sessionId: string, setId: number): Promise<ReviewInfo[]> =>
    invoke<ReviewInfo[]>("annotate_reviews", { sessionId, setId }),
  deleteReview: (sessionId: string, reviewId: number): Promise<void> =>
    invoke<void>("annotate_delete_review", { sessionId, reviewId }),
  agreement: (sessionId: string, reviewId: number): Promise<Agreement> =>
    invoke<Agreement>("annotate_agreement", { sessionId, reviewId }),
  disagreements: (
    sessionId: string,
    reviewId: number,
    offset: number,
    limit: number,
  ): Promise<DisagreementPage> =>
    invoke<DisagreementPage>("annotate_disagreements", { sessionId, reviewId, offset, limit }),
  decide: (
    sessionId: string,
    reviewId: number,
    index: number,
    choice: Choice,
    otherLabels: number[],
    decidedBy: string,
  ): Promise<Decision> =>
    invoke<Decision>("annotate_decide", {
      sessionId,
      reviewId,
      index,
      choice,
      otherLabels,
      decidedBy,
    }),
  clearDecision: (sessionId: string, reviewId: number, index: number): Promise<void> =>
    invoke<void>("annotate_clear_decision", { sessionId, reviewId, index }),
  export: (
    sessionId: string,
    setId: number,
    format: ExportFormat,
    options: ExportOptions,
  ): Promise<ExportedFile | null> =>
    invoke<ExportedFile | null>("annotate_export", { sessionId, setId, format, options }),
};
