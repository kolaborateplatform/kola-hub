import { invoke } from "../../api.js";
import type {
  ChartAdded,
  ChartChoice,
  DashboardChoice,
  DeckOpened,
  DeckRow,
  DeckState,
  ExportView,
  PictureData,
  PictureRow,
  PptxImportView,
  SavedDeckFile,
  SlideCommand,
} from "./types.js";

export const slidesApi = {
  list: (projectId: string): Promise<DeckRow[]> =>
    invoke<DeckRow[]>("slides_list", { projectId }),
  listPictures: (projectId: string): Promise<PictureRow[]> =>
    invoke<PictureRow[]>("slides_list_pictures", { projectId }),
  listPowerpoint: (projectId: string): Promise<DeckRow[]> =>
    invoke<DeckRow[]>("slides_list_powerpoint", { projectId }),
  importPptx: (projectId: string, fileId: string): Promise<PptxImportView> =>
    invoke<PptxImportView>("slides_import_pptx", { projectId, fileId }),
  create: (projectId: string, title: string): Promise<SavedDeckFile> =>
    invoke<SavedDeckFile>("slides_create", { projectId, title }),
  open: (projectId: string, fileId: string): Promise<DeckOpened> =>
    invoke<DeckOpened>("slides_open", { projectId, fileId }),
  close: (sessionId: string): Promise<void> => invoke<void>("slides_close", { sessionId }),
  state: (sessionId: string): Promise<DeckState> =>
    invoke<DeckState>("slides_state", { sessionId }),
  apply: (sessionId: string, command: SlideCommand): Promise<DeckState> =>
    invoke<DeckState>("slides_apply", { sessionId, command }),
  undo: (sessionId: string): Promise<DeckState> => invoke<DeckState>("slides_undo", { sessionId }),
  redo: (sessionId: string): Promise<DeckState> => invoke<DeckState>("slides_redo", { sessionId }),
  addPicture: (
    sessionId: string,
    index: number,
    fileId: string,
    alt: string,
  ): Promise<DeckState> =>
    invoke<DeckState>("slides_add_picture", { sessionId, index, fileId, alt }),
  pictureData: (sessionId: string, pictureId: string): Promise<PictureData> =>
    invoke<PictureData>("slides_picture_data", { sessionId, pictureId }),
  dashboards: (projectId: string): Promise<DashboardChoice[]> =>
    invoke<{ dashboards: DashboardChoice[] }>("dash_files", { projectId }).then((f) =>
      f.dashboards.map(({ id, name }) => ({ id, name })),
    ),
  dashboardCharts: (projectId: string, fileId: string): Promise<ChartChoice[]> =>
    invoke<ChartChoice[]>("slides_dashboard_charts", { projectId, fileId }),
  addChart: (
    sessionId: string,
    projectId: string,
    fileId: string,
    chart: number,
    after: number,
  ): Promise<ChartAdded> =>
    invoke<ChartAdded>("slides_add_chart", { sessionId, projectId, fileId, chart, after }),
  save: (sessionId: string): Promise<SavedDeckFile> =>
    invoke<SavedDeckFile>("slides_save", { sessionId }),
  exportPptx: (sessionId: string): Promise<ExportView> =>
    invoke<ExportView>("slides_export", { sessionId }),
};
