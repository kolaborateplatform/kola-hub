import { invoke } from "../../api.js";
import type { SavedFile } from "../../types.js";
import type {
  Dashboard,
  DashFiles,
  DashSession,
  DashState,
  Evaluation,
  Problems,
  Reread,
} from "./types.js";

export const dashApi = {
  files: (projectId: string): Promise<DashFiles> => invoke<DashFiles>("dash_files", { projectId }),
  sheets: (projectId: string, fileId: string): Promise<string[]> =>
    invoke<string[]>("dash_sheets", { projectId, fileId }),
  openSource: (projectId: string, fileId: string, sheet: string | null): Promise<DashSession> =>
    invoke<DashSession>("dash_open_source", { projectId, fileId, sheet }),
  close: (sessionId: string): Promise<void> => invoke<void>("dash_close", { sessionId }),
  state: (sessionId: string): Promise<DashState> => invoke<DashState>("dash_state", { sessionId }),
  columns: (sessionId: string): Promise<Problems> => invoke<Problems>("dash_columns", { sessionId }),
  newDashboard: (sessionId: string, name: string): Promise<DashState> =>
    invoke<DashState>("dash_new", { sessionId, name }),
  load: (sessionId: string, fileId: string): Promise<DashState> =>
    invoke<DashState>("dash_load", { sessionId, fileId }),
  set: (sessionId: string, dashboard: Dashboard): Promise<DashState> =>
    invoke<DashState>("dash_set", { sessionId, dashboard }),
  save: (sessionId: string): Promise<SavedFile> =>
    invoke<SavedFile>("dash_save", { sessionId }),
  /** Saves the numbers and charts as a new Excel file beside the project files. */
  exportExcel: (sessionId: string): Promise<SavedFile> =>
    invoke<SavedFile>("dash_export_xlsx", { sessionId }),
  refresh: (sessionId: string): Promise<Evaluation> =>
    invoke<Evaluation>("dash_refresh", { sessionId }),
  /** Opens a saved dashboard with the table and sheet it was made from. */
  openSaved: (projectId: string, fileId: string): Promise<DashSession> =>
    invoke<DashSession>("dash_open_saved", { projectId, fileId }),
  /** Reads the source file again. */
  reread: (sessionId: string): Promise<Reread> => invoke<Reread>("dash_reread", { sessionId }),
  /** Asks where to save a picture and writes it as a new file. Returns its name, or null when cancelled. */
  savePicture: (
    kind: "png" | "svg",
    suggestedName: string,
    dataBase64: string,
  ): Promise<string | null> =>
    invoke<string | null>("dash_save_picture", { kind, suggestedName, dataBase64 }),
};
