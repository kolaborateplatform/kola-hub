import { invoke } from "../../api.js";
import type {
  Block,
  DocChange,
  DocRow,
  DocSaved,
  DocSessionView,
  DocTemplate,
  Document,
  ExportReport,
  FindMatch,
  FindOptions,
  ImportReport,
  PictureData,
  PictureRow,
  ReplaceResult,
  SavedFile,
  TableFileRow,
  TableInsertBlock,
  TableSourceInfo,
} from "./types.js";

export const docsApi = {
  list: (projectId: string): Promise<DocRow[]> => invoke<DocRow[]>("docs_list", { projectId }),
  create: (projectId: string, name: string, template: DocTemplate = "blank"): Promise<SavedFile> =>
    invoke<SavedFile>("docs_create", { projectId, name, template }),
  open: (projectId: string, fileId: string): Promise<DocSessionView> =>
    invoke<DocSessionView>("docs_open", { projectId, fileId }),
  close: (sessionId: string): Promise<void> => invoke<void>("docs_close", { sessionId }),
  set: (sessionId: string, document: Document): Promise<DocChange> =>
    invoke<DocChange>("docs_set", { sessionId, document }),
  checkpoint: (sessionId: string): Promise<void> =>
    invoke<void>("docs_checkpoint", { sessionId }),
  undo: (sessionId: string): Promise<DocChange> => invoke<DocChange>("docs_undo", { sessionId }),
  redo: (sessionId: string): Promise<DocChange> => invoke<DocChange>("docs_redo", { sessionId }),
  discardChanges: (sessionId: string): Promise<DocChange> =>
    invoke<DocChange>("docs_discard_changes", { sessionId }),
  save: (sessionId: string): Promise<DocSaved> => invoke<DocSaved>("docs_save", { sessionId }),
  find: (sessionId: string, query: string, options: FindOptions): Promise<FindMatch[]> =>
    invoke<FindMatch[]>("docs_find", { sessionId, query, options }),
  replaceAll: (
    sessionId: string,
    query: string,
    withText: string,
    options: FindOptions,
  ): Promise<ReplaceResult> =>
    invoke<ReplaceResult>("docs_replace_all", { sessionId, query, with: withText, options }),
  replaceOne: (
    sessionId: string,
    query: string,
    withText: string,
    options: FindOptions,
    ordinal: number,
  ): Promise<ReplaceResult> =>
    invoke<ReplaceResult>("docs_replace_one", {
      sessionId,
      query,
      with: withText,
      options,
      ordinal,
    }),
  pictureFiles: (projectId: string): Promise<PictureRow[]> =>
    invoke<PictureRow[]>("docs_picture_files", { projectId }),
  picture: (sessionId: string, fileId: string, alt: string): Promise<Block> =>
    invoke<Block>("docs_picture", { sessionId, fileId, alt }),
  pictureData: (sessionId: string, name: string): Promise<PictureData> =>
    invoke<PictureData>("docs_picture_data", { sessionId, name }),
  tableFiles: (projectId: string): Promise<TableFileRow[]> =>
    invoke<TableFileRow[]>("docs_table_files", { projectId }),
  tableInfo: (projectId: string, fileId: string, sheet?: string): Promise<TableSourceInfo> =>
    invoke<TableSourceInfo>("docs_table_info", { projectId, fileId, sheet: sheet ?? null }),
  tableFromFile: (
    sessionId: string,
    fileId: string,
    sheet: string | null,
    columns: number[],
  ): Promise<TableInsertBlock> =>
    invoke<TableInsertBlock>("docs_table_from_file", { sessionId, fileId, sheet, columns }),
  importWord: (projectId: string, fileId: string): Promise<ImportReport> =>
    invoke<ImportReport>("docs_import_word", { projectId, fileId }),
  exportWord: (sessionId: string): Promise<ExportReport> =>
    invoke<ExportReport>("docs_export_word", { sessionId }),
};
