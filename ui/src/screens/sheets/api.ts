import { invoke } from "../../api.js";
import type {
  Axis,
  Block,
  FillDirection,
  FilterPage,
  FilterQuery,
  FindOptions,
  NumberFormat,
  Range,
  SheetChartData,
  SheetChartKind,
  SheetFile,
  SheetsReplaced,
  SheetsSaved,
  SheetsSession,
  SheetsState,
  SortKey,
  WindowView,
} from "./types.js";

let queue: Promise<unknown> = Promise.resolve();

// Edits, copies, saves and close run one at a time, so replies arrive in the order they were asked for.
function inOrder<T>(command: string, args: Record<string, unknown>): Promise<T> {
  const next = queue.then(() => invoke<T>(command, args));
  queue = next.catch(() => undefined);
  return next;
}

export const sheetsApi = {
  files: (projectId: string): Promise<SheetFile[]> =>
    invoke<SheetFile[]>("sheets_files", { projectId }),
  open: (projectId: string, fileId: string): Promise<SheetsSession> =>
    invoke<SheetsSession>("sheets_open", { projectId, fileId }),
  close: (sessionId: string): Promise<void> => inOrder<void>("sheets_close", { sessionId }),
  discardChanges: (sessionId: string): Promise<SheetsState> =>
    inOrder<SheetsState>("sheets_discard_changes", { sessionId }),
  state: (sessionId: string): Promise<SheetsState> =>
    invoke<SheetsState>("sheets_state", { sessionId }),
  window: (
    sessionId: string,
    sheet: number,
    row0: number,
    col0: number,
    rows: number,
    cols: number,
  ): Promise<WindowView> =>
    invoke<WindowView>("sheets_window", { sessionId, sheet, row0, col0, rows, cols }),
  setCell: (
    sessionId: string,
    sheet: number,
    col: number,
    row: number,
    input: string,
  ): Promise<SheetsState> =>
    inOrder<SheetsState>("sheets_set_cell", { sessionId, sheet, col, row, input }),
  copy: (sessionId: string, sheet: number, range: Range): Promise<Block> =>
    inOrder<Block>("sheets_copy", { sessionId, sheet, range }),
  paste: (
    sessionId: string,
    sheet: number,
    col: number,
    row: number,
    block: Block,
  ): Promise<SheetsState> =>
    inOrder<SheetsState>("sheets_paste", { sessionId, sheet, col, row, block }),
  pasteText: (
    sessionId: string,
    sheet: number,
    col: number,
    row: number,
    rows: string[][],
  ): Promise<SheetsState> =>
    inOrder<SheetsState>("sheets_paste_text", { sessionId, sheet, col, row, rows }),
  clear: (sessionId: string, sheet: number, range: Range): Promise<SheetsState> =>
    inOrder<SheetsState>("sheets_clear", { sessionId, sheet, range }),
  fill: (
    sessionId: string,
    sheet: number,
    range: Range,
    direction: FillDirection,
  ): Promise<SheetsState> =>
    inOrder<SheetsState>("sheets_fill", { sessionId, sheet, range, direction }),
  replace: (
    sessionId: string,
    sheet: number,
    range: Range | null,
    find: string,
    withText: string,
    options: FindOptions,
  ): Promise<SheetsReplaced> =>
    inOrder<SheetsReplaced>("sheets_replace", {
      sessionId,
      sheet,
      range,
      find,
      with: withText,
      options,
    }),
  sort: (
    sessionId: string,
    sheet: number,
    range: Range,
    by: number,
    descending: boolean,
    header: boolean,
  ): Promise<SheetsState> =>
    inOrder<SheetsState>("sheets_sort", { sessionId, sheet, range, by, descending, header }),
  sortBy: (
    sessionId: string,
    sheet: number,
    range: Range,
    keys: SortKey[],
    header: boolean,
  ): Promise<SheetsState> =>
    inOrder<SheetsState>("sheets_sort_by", { sessionId, sheet, range, keys, header }),
  filterView: (sessionId: string, sheet: number, query: FilterQuery): Promise<FilterPage> =>
    invoke<FilterPage>("sheets_filter_view", { sessionId, sheet, query }),
  insert: (
    sessionId: string,
    sheet: number,
    axis: Axis,
    at: number,
    count: number,
  ): Promise<SheetsState> =>
    inOrder<SheetsState>("sheets_insert", { sessionId, sheet, axis, at, count }),
  remove: (
    sessionId: string,
    sheet: number,
    axis: Axis,
    at: number,
    count: number,
  ): Promise<SheetsState> =>
    inOrder<SheetsState>("sheets_delete", { sessionId, sheet, axis, at, count }),
  addSheet: (sessionId: string, name: string): Promise<SheetsState> =>
    inOrder<SheetsState>("sheets_add_sheet", { sessionId, name }),
  renameSheet: (sessionId: string, sheet: number, name: string): Promise<SheetsState> =>
    inOrder<SheetsState>("sheets_rename_sheet", { sessionId, sheet, name }),
  deleteSheet: (sessionId: string, sheet: number): Promise<SheetsState> =>
    inOrder<SheetsState>("sheets_delete_sheet", { sessionId, sheet }),
  moveSheet: (sessionId: string, from: number, to: number): Promise<SheetsState> =>
    inOrder<SheetsState>("sheets_move_sheet", { sessionId, from, to }),
  setFormat: (
    sessionId: string,
    sheet: number,
    range: Range,
    format: NumberFormat,
  ): Promise<SheetsState> =>
    inOrder<SheetsState>("sheets_set_format", { sessionId, sheet, range, format }),
  setWidth: (sessionId: string, sheet: number, col: number, width: number): Promise<SheetsState> =>
    inOrder<SheetsState>("sheets_set_width", { sessionId, sheet, col, width }),
  setFrozen: (sessionId: string, sheet: number, rows: number): Promise<SheetsState> =>
    inOrder<SheetsState>("sheets_set_frozen", { sessionId, sheet, rows }),
  charts: (sessionId: string, sheet: number): Promise<SheetChartData[]> =>
    invoke<SheetChartData[]>("sheets_charts", { sessionId, sheet }),
  addChart: (
    sessionId: string,
    sheet: number,
    kind: SheetChartKind,
    range: Range,
    header: boolean,
    title: string,
  ): Promise<SheetsState> =>
    inOrder<SheetsState>("sheets_add_chart", { sessionId, sheet, kind, range, header, title }),
  removeChart: (sessionId: string, sheet: number, chartId: number): Promise<SheetsState> =>
    inOrder<SheetsState>("sheets_remove_chart", { sessionId, sheet, chartId }),
  undo: (sessionId: string): Promise<SheetsState> =>
    inOrder<SheetsState>("sheets_undo", { sessionId }),
  redo: (sessionId: string): Promise<SheetsState> =>
    inOrder<SheetsState>("sheets_redo", { sessionId }),
  saveXlsx: (sessionId: string): Promise<SheetsSaved> =>
    inOrder<SheetsSaved>("sheets_save_xlsx", { sessionId }),
  saveCsv: (sessionId: string, sheet: number): Promise<SheetsSaved> =>
    inOrder<SheetsSaved>("sheets_save_csv", { sessionId, sheet }),
};
