import { invoke } from "../../api.js";
import type {
  DesignCommand,
  DesignOpened,
  DesignRow,
  DesignSvgAdded,
  DesignState,
  DesignTable,
  PictureData,
  PictureRow,
  SavedDesignFile,
  Template,
  TraceMode,
} from "./types.js";

export const designApi = {
  list: (projectId: string): Promise<DesignRow[]> => invoke<DesignRow[]>("design_list", { projectId }),
  listPictures: (projectId: string): Promise<PictureRow[]> =>
    invoke<PictureRow[]>("design_list_pictures", { projectId }),
  listDrawings: (projectId: string): Promise<PictureRow[]> =>
    invoke<PictureRow[]>("design_list_drawings", { projectId }),
  create: (projectId: string, title: string, template: Template): Promise<SavedDesignFile> =>
    invoke<SavedDesignFile>("design_create", { projectId, title, template }),
  open: (projectId: string, fileId: string): Promise<DesignOpened> =>
    invoke<DesignOpened>("design_open", { projectId, fileId }),
  close: (sessionId: string): Promise<void> => invoke<void>("design_close", { sessionId }),
  state: (sessionId: string): Promise<DesignState> => invoke<DesignState>("design_state", { sessionId }),
  apply: (sessionId: string, command: DesignCommand): Promise<DesignState> =>
    invoke<DesignState>("design_apply", { sessionId, command }),
  selectPage: (sessionId: string, page: number): Promise<DesignState> =>
    invoke<DesignState>("design_select_page", { sessionId, page }),
  undo: (sessionId: string): Promise<DesignState> => invoke<DesignState>("design_undo", { sessionId }),
  redo: (sessionId: string): Promise<DesignState> => invoke<DesignState>("design_redo", { sessionId }),
  addPicture: (sessionId: string, fileId: string, alt: string): Promise<DesignState> =>
    invoke<DesignState>("design_add_picture", { sessionId, fileId, alt }),
  addSvg: (sessionId: string, fileId: string): Promise<DesignSvgAdded> =>
    invoke<DesignSvgAdded>("design_add_svg", { sessionId, fileId }),
  tracePicture: (sessionId: string, fileId: string, mode: TraceMode): Promise<DesignSvgAdded> =>
    invoke<DesignSvgAdded>("design_trace_picture", { sessionId, fileId, mode }),
  pictureData: (sessionId: string, pictureId: string): Promise<PictureData> =>
    invoke<PictureData>("design_picture_data", { sessionId, pictureId }),
  save: (sessionId: string): Promise<SavedDesignFile> => invoke<SavedDesignFile>("design_save", { sessionId }),
  savePicture: (sessionId: string, dataBase64: string): Promise<SavedDesignFile> =>
    invoke<SavedDesignFile>("design_save_picture", { sessionId, dataBase64 }),
  saveSvg: (sessionId: string, svg: string): Promise<SavedDesignFile> =>
    invoke<SavedDesignFile>("design_save_svg", { sessionId, svg }),
  pdfBegin: (sessionId: string, pages: number): Promise<void> =>
    invoke<void>("design_pdf_begin", { sessionId, pages }),
  pdfPage: (sessionId: string, svg: string, width: number, height: number): Promise<number> =>
    invoke<number>("design_pdf_page", { sessionId, svg, width, height }),
  pdfFinish: (sessionId: string): Promise<SavedDesignFile> =>
    invoke<SavedDesignFile>("design_pdf_finish", { sessionId }),
  pdfCancel: (sessionId: string): Promise<void> => invoke<void>("design_pdf_cancel", { sessionId }),
  table: (projectId: string, fileId: string, sheet: string | null): Promise<DesignTable> =>
    invoke<DesignTable>("design_table", { projectId, fileId, sheet }),
};
