// Everything the Docs screen remembers. The app redraws the whole screen often, so nothing lives in the page.

import type { Selected } from "./model.js";
import type {
  DocRow,
  DocState,
  DocTemplate,
  Document,
  FindMatch,
  ImportReport,
  MarkdownDropped,
  PictureRow,
  TableFileRow,
  TableSourceInfo,
} from "./types.js";

export type SideTab = "outline" | "find";
export type Tool = "link" | "table" | "tableFile" | "picture" | null;

export interface FindState {
  query: string;
  replace: string;
  matchCase: boolean;
  wholeWord: boolean;
  matches: FindMatch[];
  /** The query the matches belong to, so a stale list is never shown as current. */
  searched: string | null;
  selected: number;
  message: string | null;
}

export interface Session {
  sessionId: string;
  fileName: string;
}

export interface DocsStore {
  projectId: string | null;
  rows: DocRow[] | null;
  loadingRows: boolean;
  newName: string;
  newTemplate: DocTemplate;
  importReport: { name: string; report: ImportReport } | null;

  session: Session | null;
  state: DocState | null;
  doc: Document;
  /** The page element. It stays readable after a redraw removes it, which is how typed text survives. */
  editorEl: HTMLElement | null;
  domDirty: boolean;
  pendingSet: boolean;
  selection: Selected | null;
  scrollTop: number;
  sideTab: SideTab;
  tool: Tool;
  confirmDiscard: boolean;
  recoveryKeptAside: boolean;
  droppedMarks: MarkdownDropped[];
  dismissedDroppedNote: boolean;
  confirmDroppedSave: boolean;
  confirmedDroppedSave: boolean;
  skippedPictures: string[];

  find: FindState;
  linkUrl: string;
  linkError: string | null;
  tableRows: number;
  tableCols: number;
  tableFiles: TableFileRow[] | null;
  tableFileId: string | null;
  tableSheet: string | null;
  tableInfo: TableSourceInfo | null;
  tableColumns: number[];
  loadingTableInfo: boolean;
  pictures: PictureRow[] | null;
  pictureId: string | null;
  pictureAlt: string;
  toolError: string | null;
  scroll: Record<string, number>;
  focusKey: string | null;
  focusRange: [number, number];
  hitBlock: number | null;
}

export const store: DocsStore = {
  projectId: null,
  rows: null,
  loadingRows: false,
  newName: "",
  newTemplate: "blank",
  importReport: null,
  session: null,
  state: null,
  doc: { blocks: [] },
  editorEl: null,
  domDirty: false,
  pendingSet: false,
  selection: null,
  scrollTop: 0,
  sideTab: "outline",
  tool: null,
  confirmDiscard: false,
  recoveryKeptAside: false,
  droppedMarks: [],
  dismissedDroppedNote: false,
  confirmDroppedSave: false,
  confirmedDroppedSave: false,
  skippedPictures: [],
  find: {
    query: "",
    replace: "",
    matchCase: false,
    wholeWord: false,
    matches: [],
    searched: null,
    selected: -1,
    message: null,
  },
  linkUrl: "",
  linkError: null,
  tableRows: 3,
  tableCols: 3,
  tableFiles: null,
  tableFileId: null,
  tableSheet: null,
  tableInfo: null,
  tableColumns: [],
  loadingTableInfo: false,
  pictures: null,
  pictureId: null,
  pictureAlt: "",
  toolError: null,
  scroll: {},
  focusKey: null,
  focusRange: [0, 0],
  hitBlock: null,
};

/** Forget the open document. The caller closes the session first. */
export function resetDocument(): void {
  store.session = null;
  store.state = null;
  store.doc = { blocks: [] };
  store.editorEl = null;
  store.domDirty = false;
  store.pendingSet = false;
  store.selection = null;
  store.scrollTop = 0;
  store.tool = null;
  store.confirmDiscard = false;
  store.recoveryKeptAside = false;
  store.droppedMarks = [];
  store.dismissedDroppedNote = false;
  store.confirmDroppedSave = false;
  store.confirmedDroppedSave = false;
  store.skippedPictures = [];
  store.find.matches = [];
  store.find.searched = null;
  store.find.selected = -1;
  store.find.message = null;
  store.tableFiles = null;
  store.tableFileId = null;
  store.tableSheet = null;
  store.tableInfo = null;
  store.tableColumns = [];
  store.loadingTableInfo = false;
  store.pictures = null;
  store.pictureId = null;
  store.toolError = null;
  store.hitBlock = null;
  store.scroll = {};
}
