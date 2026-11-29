import { invoke } from "../../api.js";
import type {
  DeckOpened,
  DeckRow,
  DeckState,
  ExportView,
  PictureData,
  PictureRow,
  SavedDeckFile,
  SlideCommand,
} from "./types.js";

export const slidesApi = {
  list: (projectId: string): Promise<DeckRow[]> =>
    invoke<DeckRow[]>("slides_list", { projectId }),
  listPictures: (projectId: string): Promise<PictureRow[]> =>
    invoke<PictureRow[]>("slides_list_pictures", { projectId }),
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
  save: (sessionId: string): Promise<SavedDeckFile> =>
    invoke<SavedDeckFile>("slides_save", { sessionId }),
  exportPptx: (sessionId: string): Promise<ExportView> =>
    invoke<ExportView>("slides_export", { sessionId }),
};
