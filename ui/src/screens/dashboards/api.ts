import { invoke } from "../../api.js";
import type { SavedFile } from "../../types.js";
import type {
  Dashboard,
  DashFiles,
  DashSession,
  DashState,
  Evaluation,
  Problems,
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
  refresh: (sessionId: string): Promise<Evaluation> =>
    invoke<Evaluation>("dash_refresh", { sessionId }),
};
