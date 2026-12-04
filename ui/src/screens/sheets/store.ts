import { t } from "../../i18n.js";
import {
  clearSuccessNotice,
  refreshProjectData,
  registerProjectSwitchGuard,
  renderApp,
  setNotice,
  showError,
  state,
} from "../../state.js";
import { registerCloseFlusher } from "../../close.js";
import { sheetsApi } from "./api.js";
import type {
  Axis,
  Block,
  CellView,
  FillDirection,
  FilterPage,
  FilterQuery,
  FindOptions,
  NumberFormat,
  Range,
  SheetChartData,
  SheetChartKind,
  SheetFile,
  SheetsSaved,
  SheetsSession,
  SheetsState,
  SortKey,
} from "./types.js";

export const DEFAULT_COL_CHARS = 12;
export const MIN_COL_CHARS = 4;
export const MAX_COL_CHARS = 80;
export const MAX_GRID_ROWS = 1_048_576;
export const MAX_GRID_COLS = 16_384;

export interface SheetViewState {
  scrollTop: number;
  scrollLeft: number;
  anchorCol: number;
  anchorRow: number;
  focusCol: number;
  focusRow: number;
  colWidths: Map<number, number>;
}

export interface EditingState {
  col: number;
  row: number;
  value: string;
  source: "cell" | "formula";
  /** The sheet the typing belongs to. */
  sheet: number;
  /** What the editor started with, so an untouched value is never written back. */
  original: string;
}

export interface CopiedBlock {
  block: Block;
  tsv: string;
}

export interface SheetsStore {
  projectId: string | null;
  files: SheetFile[] | null;
  loadingFiles: boolean;
  openingFileId: string | null;
  session: SheetsSession | null;
  fileId: string | null;
  activeSheet: number;
  sheetViews: Map<number, SheetViewState>;
  activeCell: CellView | null;
  editing: EditingState | null;
  copied: CopiedBlock | null;
  notesOpen: Map<string, boolean>;
  addingSheet: boolean;
  newSheetName: string;
  renamingSheet: boolean;
  confirmingSheetDelete: boolean;
  saving: boolean;
  focusKey: string | null;
  lastSaved: SheetsSaved | null;
  /** Lightweight hook so mounted UI refreshes chrome + grid without a full DOM wipe. */
  onChange: ((reloadWindow: boolean) => void) | null;
}

export const sheetsStore: SheetsStore = {
  projectId: null,
  files: null,
  loadingFiles: false,
  openingFileId: null,
  session: null,
  fileId: null,
  activeSheet: 0,
  sheetViews: new Map(),
  activeCell: null,
  editing: null,
  copied: null,
  notesOpen: new Map(),
  addingSheet: false,
  newSheetName: "",
  renamingSheet: false,
  confirmingSheetDelete: false,
  saving: false,
  focusKey: null,
  lastSaved: null,
  onChange: null,
};

let fileListGen = 0;
let openGen = 0;

export function colToLetters(col: number): string {
  let n = col + 1;
  let out = "";
  while (n > 0) {
    const rem = (n - 1) % 26;
    out = String.fromCharCode(65 + rem) + out;
    n = Math.floor((n - 1) / 26);
  }
  return out;
}

export function cellRef(col: number, row: number): string {
  return `${colToLetters(col)}${row + 1}`;
}

export function normalizeRange(aCol: number, aRow: number, fCol: number, fRow: number): Range {
  return {
    col0: Math.min(aCol, fCol),
    row0: Math.min(aRow, fRow),
    col1: Math.max(aCol, fCol),
    row1: Math.max(aRow, fRow),
  };
}

export function rangeRef(r: Range): string {
  if (r.col0 === r.col1 && r.row0 === r.row1) return cellRef(r.col0, r.row0);
  return `${cellRef(r.col0, r.row0)}:${cellRef(r.col1, r.row1)}`;
}

export function charsToPx(chars: number): number {
  const clamped = Math.max(MIN_COL_CHARS, Math.min(MAX_COL_CHARS, chars));
  return Math.round(clamped * 8 + 20);
}

export function pxToChars(px: number): number {
  const chars = Math.round(((px - 20) / 8) * 10) / 10;
  return Math.max(MIN_COL_CHARS, Math.min(MAX_COL_CHARS, chars));
}

export function getSheetView(sheetIdx = sheetsStore.activeSheet): SheetViewState {
  let v = sheetsStore.sheetViews.get(sheetIdx);
  if (!v) {
    v = {
      scrollTop: 0,
      scrollLeft: 0,
      anchorCol: 0,
      anchorRow: 0,
      focusCol: 0,
      focusRow: 0,
      colWidths: new Map(),
    };
    sheetsStore.sheetViews.set(sheetIdx, v);
  }
  return v;
}

export function getSelectionRange(): Range {
  const v = getSheetView();
  return normalizeRange(v.anchorCol, v.anchorRow, v.focusCol, v.focusRow);
}

export function getColWidthChars(col: number, sheetIdx = sheetsStore.activeSheet): number {
  return getSheetView(sheetIdx).colWidths.get(col) ?? DEFAULT_COL_CHARS;
}

export function formatToPreset(fmt: NumberFormat | undefined): string {
  if (!fmt || fmt.kind === "general") return "general";
  if (fmt.kind === "number") return fmt.decimals === 0 ? "whole" : "number";
  if (fmt.kind === "percent") return "percent";
  if (fmt.kind === "currency") return fmt.code.toUpperCase() === "USD" ? "usd" : "ugx";
  if (fmt.kind === "date") return "date";
  return "general";
}

export function presetToFormat(preset: string): NumberFormat {
  switch (preset) {
    case "number":
      return { kind: "number", decimals: 2, thousands: true };
    case "whole":
      return { kind: "number", decimals: 0, thousands: true };
    case "percent":
      return { kind: "percent", decimals: 1 };
    case "ugx":
      return { kind: "currency", code: "UGX", decimals: 0 };
    case "usd":
      return { kind: "currency", code: "USD", decimals: 2 };
    case "date":
      return { kind: "date" };
    default:
      return { kind: "general" };
  }
}

export function blockToTsv(block: Block): string {
  return block.rows
    .map((row) =>
      row
        .map((cell) => {
          const v = cell.value;
          if (v.kind === "empty") return "";
          if (v.kind === "bool") return v.value ? "TRUE" : "FALSE";
          return String(v.value);
        })
        .join("\t"),
    )
    .join("\n");
}

export function parseTsv(raw: string): string[][] {
  const cleaned = raw.replace(/\r\n/g, "\n").replace(/\r/g, "\n");
  const lines = cleaned.endsWith("\n") ? cleaned.slice(0, -1).split("\n") : cleaned.split("\n");
  return lines.map((line) => line.split("\t"));
}

function resetSessionState(): void {
  sheetsStore.session = null;
  sheetsStore.fileId = null;
  sheetsStore.activeSheet = 0;
  sheetsStore.sheetViews.clear();
  sheetsStore.activeCell = null;
  sheetsStore.editing = null;
  sheetsStore.copied = null;
  sheetsStore.addingSheet = false;
  sheetsStore.newSheetName = "";
  sheetsStore.renamingSheet = false;
  sheetsStore.confirmingSheetDelete = false;
  sheetsStore.lastSaved = null;
}

export function followProject(): void {
  const currentId = state.activeProject?.id ?? null;
  if (sheetsStore.projectId === currentId) return;
  const oldSession = sheetsStore.session;
  sheetsStore.projectId = currentId;
  sheetsStore.files = null;
  sheetsStore.loadingFiles = false;
  sheetsStore.openingFileId = null;
  if (oldSession) {
    // Keep the workbook on screen until close succeeds; a journal-failed refusal must stay visible.
    void (async () => {
      if (sheetsStore.session !== oldSession) return;
      if (!(await commitDraft())) return;
      try {
        await sheetsApi.close(oldSession.sessionId);
        if (sheetsStore.session === oldSession) {
          resetSessionState();
          renderApp();
        }
      } catch (err) {
        showError(err);
      }
    })();
  }
}

export async function loadSheetFiles(): Promise<void> {
  const pid = state.activeProject?.id;
  if (!pid || sheetsStore.loadingFiles) return;
  const gen = ++fileListGen;
  sheetsStore.loadingFiles = true;
  renderApp();
  try {
    const files = await sheetsApi.files(pid);
    if (gen !== fileListGen || sheetsStore.projectId !== pid) return;
    sheetsStore.files = files;
  } catch (err) {
    if (gen === fileListGen) {
      sheetsStore.files = [];
      showError(err);
    }
  } finally {
    if (gen === fileListGen) {
      sheetsStore.loadingFiles = false;
      renderApp();
    }
  }
}

export async function openSheetFile(fileId: string): Promise<void> {
  const pid = state.activeProject?.id;
  if (!pid || !(await commitDraft())) return;
  clearSuccessNotice();
  const gen = ++openGen;
  const prev = sheetsStore.session;
  sheetsStore.openingFileId = fileId;
  renderApp();
  try {
    if (prev) {
      await sheetsApi.close(prev.sessionId);
      resetSessionState();
    }
    const session = await sheetsApi.open(pid, fileId);
    if (gen !== openGen || sheetsStore.projectId !== pid) {
      await sheetsApi.close(session.sessionId).catch(() => undefined);
      return;
    }
    sheetsStore.session = session;
    sheetsStore.fileId = fileId;
    sheetsStore.activeSheet = 0;
    sheetsStore.focusKey = "grid";
  } catch (err) {
    showError(err);
  } finally {
    if (gen === openGen) {
      sheetsStore.openingFileId = null;
      renderApp();
    }
  }
}

export async function closeSheetSession(): Promise<void> {
  if (!(await commitDraft())) return;
  const session = sheetsStore.session;
  if (session) {
    try {
      // Refused when the edits are only in memory; the workbook then stays on screen.
      await sheetsApi.close(session.sessionId);
    } catch (err) {
      showError(err);
      return;
    }
  }
  clearSuccessNotice();
  resetSessionState();
  sheetsStore.files = null;
  renderApp();
}

function applyState(next: SheetsState, fullRedraw = false): void {
  if (!sheetsStore.session) return;
  const prevSheetCount = sheetsStore.session.state.sheets.length;
  const prevNames = sheetsStore.session.state.sheets.map((s) => s.name).join("\u0000");
  const prevRecoveryOn = sheetsStore.session.state.recoveryOn;
  sheetsStore.session.state = next;
  // Undo, redo, delete and move can change which sheet sits at which place.
  if (prevNames !== next.sheets.map((s) => s.name).join("\u0000")) {
    sheetsStore.sheetViews.clear();
    sheetsStore.renamingSheet = false;
    sheetsStore.confirmingSheetDelete = false;
    fullRedraw = true;
  }
  // The restored-edits banner offers to throw away everything since opening, so it must not
  // stay once there is newer work it would also take.
  sheetsStore.session.recoveredEdits = 0;
  recoveryAsk.open = false;
  if (sheetsStore.activeSheet >= next.sheets.length) {
    sheetsStore.activeSheet = Math.max(0, next.sheets.length - 1);
  }
  if (fullRedraw || prevSheetCount !== next.sheets.length || prevRecoveryOn !== next.recoveryOn) {
    renderApp();
  } else if (sheetsStore.onChange) {
    sheetsStore.onChange(true);
  } else {
    renderApp();
  }
}

/** True while the screen is asking whether to discard the restored edits. */
export const recoveryAsk = { open: false };

export function askDiscardRecovered(): void {
  recoveryAsk.open = true;
  renderApp();
}

export function keepRecovered(): void {
  recoveryAsk.open = false;
  renderApp();
}

export async function discardRecoveredEdits(): Promise<void> {
  const session = sheetsStore.session;
  recoveryAsk.open = false;
  if (!session) return;
  try {
    const next = await sheetsApi.discardChanges(session.sessionId);
    if (sheetsStore.session?.sessionId !== session.sessionId) return;
    session.recoveredEdits = 0;
    session.state = next;
    sheetsStore.editing = null;
    setNotice("green", t("sheets.discardedOk"));
  } catch (err) {
    showError(err);
  }
}

export async function commitCellEdit(col: number, row: number, value: string): Promise<boolean> {
  const session = sheetsStore.session;
  if (!session) return false;
  const draft = sheetsStore.editing;
  const mine = draft !== null && draft.col === col && draft.row === row;
  if (mine && draft.original === value) {
    sheetsStore.editing = null;
    return true;
  }
  const sheet = mine ? draft.sheet : sheetsStore.activeSheet;
  try {
    const next = await sheetsApi.setCell(session.sessionId, sheet, col, row, value);
    if (sheetsStore.session?.sessionId !== session.sessionId) return false;
    // Anything typed since this was sent stays in the editor.
    if (sheetsStore.editing === draft && (!mine || draft.value === value)) sheetsStore.editing = null;
    applyState(next);
    return true;
  } catch (err) {
    // Keep sheetsStore.editing intact so the user never loses typed text on error.
    showError(err);
    return false;
  }
}

/** Writes whatever is being typed. False means it could not be written and is still in the editor. */
export async function commitDraft(): Promise<boolean> {
  const draft = sheetsStore.editing;
  return draft ? commitCellEdit(draft.col, draft.row, draft.value) : true;
}

export async function clearSelection(): Promise<void> {
  const session = sheetsStore.session;
  if (!session) return;
  // A half typed cell is written first, so it lands where it was typed before cells move or change.
  if (!(await commitDraft())) return;
  const range = getSelectionRange();
  try {
    const next = await sheetsApi.clear(session.sessionId, sheetsStore.activeSheet, range);
    if (sheetsStore.session?.sessionId !== session.sessionId) return;
    applyState(next);
  } catch (err) {
    showError(err);
  }
}

export async function copySelection(): Promise<void> {
  const session = sheetsStore.session;
  if (!session) return;
  const range = getSelectionRange();
  try {
    const block = await sheetsApi.copy(session.sessionId, sheetsStore.activeSheet, range);
    const tsv = blockToTsv(block);
    sheetsStore.copied = { block, tsv };
    if (navigator.clipboard?.writeText) {
      await navigator.clipboard.writeText(tsv).catch(() => undefined);
    }
    setNotice("green", t("sheets.copiedNotice", { range: rangeRef(range) }));
  } catch (err) {
    showError(err);
  }
}

interface PasteTarget {
  sessionId: string;
  sheet: number;
  col: number;
  row: number;
}

function pasteTarget(): PasteTarget | null {
  const session = sheetsStore.session;
  if (!session) return null;
  const view = getSheetView();
  return {
    sessionId: session.sessionId,
    sheet: sheetsStore.activeSheet,
    col: Math.min(view.anchorCol, view.focusCol),
    row: Math.min(view.anchorRow, view.focusRow),
  };
}

export async function pasteTextOrBlock(
  externalText: string | null,
  target: PasteTarget | null = pasteTarget(),
): Promise<void> {
  if (!target) return;
  // A half typed cell is written first, so it lands where it was typed before cells move or change.
  if (!(await commitDraft())) return;
  const { sessionId, sheet, col, row } = target;
  try {
    let next: SheetsState;
    if (
      sheetsStore.copied &&
      (externalText === null || externalText.replace(/\r\n/g, "\n") === sheetsStore.copied.tsv)
    ) {
      next = await sheetsApi.paste(sessionId, sheet, col, row, sheetsStore.copied.block);
    } else if (externalText !== null && externalText.length > 0) {
      next = await sheetsApi.pasteText(sessionId, sheet, col, row, parseTsv(externalText));
    } else {
      setNotice("amber", t("sheets.clipboardEmpty"));
      return;
    }
    if (sheetsStore.session?.sessionId !== sessionId) return;
    applyState(next);
  } catch (err) {
    showError(err);
  }
}

export async function pasteFromButton(): Promise<void> {
  const target = pasteTarget();
  let clipText: string | null = null;
  if (navigator.clipboard?.readText) {
    clipText = await navigator.clipboard.readText().catch(() => null);
  }
  await pasteTextOrBlock(clipText, target);
}

export async function fillSelection(direction: FillDirection): Promise<void> {
  const session = sheetsStore.session;
  if (!session) return;
  // A half typed cell is written first, so it lands where it was typed before cells move or change.
  if (!(await commitDraft())) return;
  const range = getSelectionRange();
  if (direction === "down" && range.row1 <= range.row0) {
    setNotice("amber", t("sheets.fillDownNeedRows"));
    return;
  }
  if (direction === "right" && range.col1 <= range.col0) {
    setNotice("amber", t("sheets.fillRightNeedCols"));
    return;
  }
  try {
    const next = await sheetsApi.fill(session.sessionId, sheetsStore.activeSheet, range, direction);
    if (sheetsStore.session?.sessionId !== session.sessionId) return;
    applyState(next);
  } catch (err) {
    showError(err);
  }
}

/** What the Find and replace and Sort controls hold, kept when the screen redraws. */
export const findState = {
  find: "",
  replaceWith: "",
  options: { matchCase: false, wholeCell: false, formulas: false } as FindOptions,
  inSelection: false,
  header: true,
};

export async function replaceAll(): Promise<void> {
  const session = sheetsStore.session;
  if (!session) return;
  // A half typed cell is written first, so it lands where it was typed before cells move or change.
  if (!(await commitDraft())) return;
  if (findState.find === "") {
    setNotice("amber", t("sheets.findNeedText"));
    return;
  }
  const range = findState.inSelection ? getSelectionRange() : null;
  try {
    const done = await sheetsApi.replace(
      session.sessionId,
      sheetsStore.activeSheet,
      range,
      findState.find,
      findState.replaceWith,
      findState.options,
    );
    if (sheetsStore.session?.sessionId !== session.sessionId) return;
    applyState(done.state);
    const tone = done.replaced > 0 ? "green" : "amber";
    let message = t("sheets.replacedCount", undefined, done.replaced);
    if (done.skipped > 0) message += " " + t("sheets.replaceSkipped", undefined, done.skipped);
    setNotice(tone, message);
  } catch (err) {
    showError(err);
  }
}

export async function sortSelection(descending: boolean): Promise<void> {
  const session = sheetsStore.session;
  if (!session) return;
  // A half typed cell is written first, so it lands where it was typed before cells move or change.
  if (!(await commitDraft())) return;
  const range = getSelectionRange();
  if (range.row1 <= range.row0) {
    setNotice("amber", t("sheets.sortNeedRows"));
    return;
  }
  const by = Math.min(Math.max(getSheetView().focusCol, range.col0), range.col1);
  try {
    const next = await sheetsApi.sort(
      session.sessionId,
      sheetsStore.activeSheet,
      range,
      by,
      descending,
      findState.header,
    );
    if (sheetsStore.session?.sessionId !== session.sessionId) return;
    applyState(next);
  } catch (err) {
    showError(err);
  }
}

export async function sortSelectionBy(keys: SortKey[]): Promise<boolean> {
  const session = sheetsStore.session;
  if (!session) return false;
  if (!(await commitDraft())) return false;
  const range = getSelectionRange();
  if (range.row1 <= range.row0) {
    setNotice("amber", t("sheets.sortNeedRows"));
    return false;
  }
  try {
    const next = await sheetsApi.sortBy(
      session.sessionId,
      sheetsStore.activeSheet,
      range,
      keys,
      findState.header,
    );
    if (sheetsStore.session?.sessionId !== session.sessionId) return false;
    applyState(next);
    return true;
  } catch (err) {
    showError(err);
    return false;
  }
}

export async function readFilterView(query: FilterQuery): Promise<FilterPage | null> {
  const session = sheetsStore.session;
  if (!session) return null;
  // The view reads the cells as they are, so a half typed cell is written first.
  if (!(await commitDraft())) return null;
  try {
    return await sheetsApi.filterView(session.sessionId, sheetsStore.activeSheet, query);
  } catch (err) {
    showError(err);
    return null;
  }
}

export async function insertAxis(axis: Axis): Promise<void> {
  const session = sheetsStore.session;
  if (!session) return;
  // A half typed cell is written first, so it lands where it was typed before cells move or change.
  if (!(await commitDraft())) return;
  const range = getSelectionRange();
  const at = axis === "row" ? range.row0 : range.col0;
  const count = axis === "row" ? range.row1 - range.row0 + 1 : range.col1 - range.col0 + 1;
  try {
    const next = await sheetsApi.insert(session.sessionId, sheetsStore.activeSheet, axis, at, count);
    if (sheetsStore.session?.sessionId !== session.sessionId) return;
    applyState(next);
  } catch (err) {
    showError(err);
  }
}

export async function deleteAxis(axis: Axis): Promise<void> {
  const session = sheetsStore.session;
  if (!session) return;
  // A half typed cell is written first, so it lands where it was typed before cells move or change.
  if (!(await commitDraft())) return;
  const range = getSelectionRange();
  const at = axis === "row" ? range.row0 : range.col0;
  const count = axis === "row" ? range.row1 - range.row0 + 1 : range.col1 - range.col0 + 1;
  try {
    const next = await sheetsApi.remove(session.sessionId, sheetsStore.activeSheet, axis, at, count);
    if (sheetsStore.session?.sessionId !== session.sessionId) return;
    applyState(next);
  } catch (err) {
    showError(err);
  }
}

export async function renameSheetTab(name: string): Promise<void> {
  const session = sheetsStore.session;
  if (!session) return;
  const trimmed = name.trim();
  if (!trimmed) return;
  try {
    const next = await sheetsApi.renameSheet(session.sessionId, sheetsStore.activeSheet, trimmed);
    if (sheetsStore.session?.sessionId !== session.sessionId) return;
    sheetsStore.renamingSheet = false;
    sheetsStore.focusKey = "grid";
    applyState(next, true);
  } catch (err) {
    showError(err);
  }
}

export async function deleteSheetTab(): Promise<void> {
  const session = sheetsStore.session;
  if (!session) return;
  if (!(await commitDraft())) return;
  try {
    const next = await sheetsApi.deleteSheet(session.sessionId, sheetsStore.activeSheet);
    if (sheetsStore.session?.sessionId !== session.sessionId) return;
    sheetsStore.confirmingSheetDelete = false;
    sheetsStore.activeCell = null;
    sheetsStore.editing = null;
    sheetsStore.focusKey = "grid";
    applyState(next, true);
  } catch (err) {
    showError(err);
  }
}

export async function moveSheetTab(step: -1 | 1): Promise<void> {
  const session = sheetsStore.session;
  if (!session) return;
  if (!(await commitDraft())) return;
  const from = sheetsStore.activeSheet;
  const to = from + step;
  if (to < 0 || to >= session.state.sheets.length) return;
  try {
    const next = await sheetsApi.moveSheet(session.sessionId, from, to);
    if (sheetsStore.session?.sessionId !== session.sessionId) return;
    sheetsStore.activeSheet = to;
    sheetsStore.activeCell = null;
    sheetsStore.editing = null;
    sheetsStore.focusKey = "grid";
    applyState(next, true);
  } catch (err) {
    showError(err);
  }
}

export async function addSheetTab(name: string): Promise<void> {
  const session = sheetsStore.session;
  if (!session) return;
  if (!(await commitDraft())) return;
  const trimmed = name.trim();
  if (!trimmed) return;
  try {
    const next = await sheetsApi.addSheet(session.sessionId, trimmed);
    if (sheetsStore.session?.sessionId !== session.sessionId) return;
    sheetsStore.addingSheet = false;
    sheetsStore.newSheetName = "";
    sheetsStore.activeSheet = next.sheets.length - 1;
    sheetsStore.editing = null;
    sheetsStore.focusKey = "grid";
    applyState(next, true);
  } catch (err) {
    showError(err);
  }
}

export async function applyFormat(format: NumberFormat): Promise<void> {
  const session = sheetsStore.session;
  if (!session) return;
  // A half typed cell is written first, so it lands where it was typed before cells move or change.
  if (!(await commitDraft())) return;
  const range = getSelectionRange();
  try {
    const next = await sheetsApi.setFormat(session.sessionId, sheetsStore.activeSheet, range, format);
    if (sheetsStore.session?.sessionId !== session.sessionId) return;
    applyState(next);
  } catch (err) {
    showError(err);
  }
}

export async function applyColWidth(col: number, widthChars: number): Promise<void> {
  const session = sheetsStore.session;
  if (!session) return;
  const clamped = Math.max(MIN_COL_CHARS, Math.min(MAX_COL_CHARS, Math.round(widthChars * 10) / 10));
  getSheetView().colWidths.set(col, clamped);
  try {
    const next = await sheetsApi.setWidth(session.sessionId, sheetsStore.activeSheet, col, clamped);
    if (sheetsStore.session?.sessionId !== session.sessionId) return;
    applyState(next);
  } catch (err) {
    showError(err);
  }
}

export async function applyFrozenRows(rows: number): Promise<void> {
  const session = sheetsStore.session;
  if (!session) return;
  try {
    const next = await sheetsApi.setFrozen(session.sessionId, sheetsStore.activeSheet, rows);
    if (sheetsStore.session?.sessionId !== session.sessionId) return;
    applyState(next);
  } catch (err) {
    showError(err);
  }
}

export async function loadSheetCharts(): Promise<SheetChartData[] | null> {
  const session = sheetsStore.session;
  if (!session) return null;
  try {
    const charts = await sheetsApi.charts(session.sessionId, sheetsStore.activeSheet);
    if (sheetsStore.session?.sessionId !== session.sessionId) return null;
    return charts;
  } catch (err) {
    showError(err);
    return null;
  }
}

export async function addChartFromSelection(
  kind: SheetChartKind,
  header: boolean,
  title: string,
): Promise<boolean> {
  const session = sheetsStore.session;
  if (!session) return false;
  if (!(await commitDraft())) return false;
  const range = getSelectionRange();
  try {
    const next = await sheetsApi.addChart(
      session.sessionId,
      sheetsStore.activeSheet,
      kind,
      range,
      header,
      title,
    );
    if (sheetsStore.session?.sessionId !== session.sessionId) return false;
    applyState(next);
    return true;
  } catch (err) {
    showError(err);
    return false;
  }
}

export async function removeSheetChart(chartId: number): Promise<boolean> {
  const session = sheetsStore.session;
  if (!session) return false;
  if (!(await commitDraft())) return false;
  try {
    const next = await sheetsApi.removeChart(session.sessionId, sheetsStore.activeSheet, chartId);
    if (sheetsStore.session?.sessionId !== session.sessionId) return false;
    applyState(next);
    return true;
  } catch (err) {
    showError(err);
    return false;
  }
}

export async function runSheetsUndo(): Promise<void> {
  const session = sheetsStore.session;
  if (!session?.state.canUndo) return;
  try {
    const next = await sheetsApi.undo(session.sessionId);
    if (sheetsStore.session?.sessionId !== session.sessionId) return;
    sheetsStore.editing = null;
    applyState(next);
  } catch (err) {
    showError(err);
  }
}

export async function runSheetsRedo(): Promise<void> {
  const session = sheetsStore.session;
  if (!session?.state.canRedo) return;
  try {
    const next = await sheetsApi.redo(session.sessionId);
    if (sheetsStore.session?.sessionId !== session.sessionId) return;
    sheetsStore.editing = null;
    applyState(next);
  } catch (err) {
    showError(err);
  }
}

function showSaveResult(res: SheetsSaved): void {
  const name = res.file.name;
  const notes = res.notKept.join(" ");
  const hasNotes = res.notKept.length > 0;
  const hasExternal = res.formulasKeptAsText > 0;
  if (hasNotes && hasExternal) {
    setNotice("amber", t("sheets.savedBoth", { name, count: res.formulasKeptAsText, notes }));
  } else if (hasNotes) {
    setNotice("amber", t("sheets.savedWithNotes", { name, notes }));
  } else if (hasExternal) {
    setNotice("amber", t("sheets.savedFormulasAsText", { name, count: res.formulasKeptAsText }));
  } else {
    setNotice("green", t("sheets.savedOk", { name }));
  }
}

export async function saveAsXlsx(): Promise<void> {
  if (!(await commitDraft())) return;
  const session = sheetsStore.session;
  if (!session || sheetsStore.saving) return;
  sheetsStore.saving = true;
  renderApp();
  try {
    const res = await sheetsApi.saveXlsx(session.sessionId);
    if (sheetsStore.session?.sessionId !== session.sessionId) return;
    session.state = res.state;
    sheetsStore.lastSaved = res;
    await refreshProjectData();
    showSaveResult(res);
  } catch (err) {
    showError(err);
  } finally {
    sheetsStore.saving = false;
    renderApp();
  }
}

export async function saveAsCsv(): Promise<void> {
  if (!(await commitDraft())) return;
  const session = sheetsStore.session;
  if (!session || sheetsStore.saving) return;
  sheetsStore.saving = true;
  renderApp();
  try {
    const res = await sheetsApi.saveCsv(session.sessionId, sheetsStore.activeSheet);
    if (sheetsStore.session?.sessionId !== session.sessionId) return;
    session.state = res.state;
    sheetsStore.lastSaved = res;
    await refreshProjectData();
    showSaveResult(res);
  } catch (err) {
    showError(err);
  } finally {
    sheetsStore.saving = false;
    renderApp();
  }
}

// Closing the window: a cell that is still being typed is sent to the engine, which journals it.
registerCloseFlusher(async () => {
  await commitDraft();
});

// Switching folders: block the switch if the open workbook cannot be closed safely.
registerProjectSwitchGuard(async (nextProjectId) => {
  if (sheetsStore.projectId === nextProjectId) return true;
  const session = sheetsStore.session;
  if (!session) return true;
  if (!(await commitDraft())) return false;
  try {
    await sheetsApi.close(session.sessionId);
    if (sheetsStore.session === session) {
      resetSessionState();
      sheetsStore.files = null;
    }
    return true;
  } catch (err) {
    showError(err);
    return false;
  }
});
