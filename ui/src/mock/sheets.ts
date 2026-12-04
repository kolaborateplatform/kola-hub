// Browser mock of the Sheets commands, so the screen can be tested in preview without the desktop app.
// Supports multiple sheets, number formats (including UGX), column widths, frozen rows, relative
// formula shifting on fill/paste, insert/delete row/column reference updates, and an uncalculated
// saved-value formula example.

import type {
  Block,
  CellView,
  NumberFormat,
  Range,
  SheetChartData,
  SheetChartKind,
  SheetFile,
  SheetsSaved,
  SheetsSession,
  SheetsState,
  WindowView,
} from "../screens/sheets/types.js";
import type { MockHandlers } from "./types.js";

type Cells = Map<string, string>;
type Formats = Map<string, NumberFormat>;
type Widths = Map<number, number>;

interface MockChart {
  id: number;
  kind: SheetChartKind;
  range: Range;
  header: boolean;
  title: string;
}

interface MockSheet {
  name: string;
  cells: Cells;
  formats: Formats;
  widths: Widths;
  frozenRows: number;
  /** Saved fallback values for formulas the mock marks as uncalculable. */
  savedValues: Map<string, string>;
  charts: MockChart[];
}

interface MockBook {
  fileId: string;
  fileName: string;
  sheets: MockSheet[];
  undo: MockSheet[][];
  redo: MockSheet[][];
  dirty: boolean;
}

const MAX_OPEN = 2;
const DEFAULT_WIDTH = 12;
const FORBIDDEN_SHEET_CHARS = /[\[\]:*?\/\\]/;
const open = new Map<string, MockBook>();
let nextId = 1;
let nextSaved = 1;
let nextChartId = 1;

const files: SheetFile[] = [
  { id: "s-sales", name: "sales.csv", sizeBytes: 220, format: "csv", tooBig: false, hasRecovery: false },
  { id: "s-budget", name: "budget.xlsx", sizeBytes: 9120, format: "xlsx", tooBig: false, hasRecovery: true },
  { id: "s-huge", name: "all-visits.csv", sizeBytes: 90_000_000, format: "csv", tooBig: true, hasRecovery: false },
];

const key = (col: number, row: number) => `${col},${row}`;
const columnIndex = (name: string) =>
  [...name].reduce((n, c) => n * 26 + c.charCodeAt(0) - 64, 0) - 1;

function indexToCol(col: number): string {
  let n = col + 1;
  let out = "";
  while (n > 0) {
    const rem = (n - 1) % 26;
    out = String.fromCharCode(65 + rem) + out;
    n = Math.floor((n - 1) / 26);
  }
  return out;
}

function makeSheet(name: string): MockSheet {
  return {
    name,
    cells: new Map(),
    formats: new Map(),
    widths: new Map(),
    frozenRows: 0,
    savedValues: new Map(),
    charts: [],
  };
}

function seedSales(): MockSheet[] {
  const s = makeSheet("Sheet1");
  s.frozenRows = 1;
  const rows = [
    ["Item", "Quantity", "Unit Price", "Total"],
    ["Beans", "20", "3500", "=B2*C2"],
    ["Maize", "18", "2200", "=B3*C3"],
    ["Rice", "30", "4800", "=B4*C4"],
    ["Total", "=SUM(B2:B4)", "", "=SUM(D2:D4)"],
  ];
  rows.forEach((r, row) =>
    r.forEach((v, col) => {
      if (v !== "") s.cells.set(key(col, row), v);
    }),
  );
  const ugx: NumberFormat = { kind: "currency", code: "UGX", decimals: 0 };
  for (let r = 1; r <= 4; r++) {
    s.formats.set(key(2, r), ugx);
    s.formats.set(key(3, r), ugx);
  }
  s.widths.set(0, 16);
  s.widths.set(2, 14);
  s.widths.set(3, 15);
  return [s];
}

function seedBudget(): MockSheet[] {
  const budget = makeSheet("Budget");
  budget.frozenRows = 1;
  const rows = [
    ["Category", "Planned", "Actual", "Difference", "Share"],
    ["Transport", "450000", "410000", "=B2-C2", "=C2/C6"],
    ["Supplies", "320000", "345000", "=B3-C3", "=C3/C6"],
    ["Training", "600000", "580000", "=B4-C4", "=C4/C6"],
    ["Printing", "150000", "140000", "=B5-C5", "=C5/C6"],
    ["Total", "=SUM(B2:B5)", "=SUM(C2:C5)", "=SUM(D2:D5)", "=SUM(E2:E5)"],
  ];
  rows.forEach((r, row) => r.forEach((v, col) => budget.cells.set(key(col, row), v)));
  const ugx: NumberFormat = { kind: "currency", code: "UGX", decimals: 0 };
  const pct: NumberFormat = { kind: "percent", decimals: 1 };
  for (let r = 1; r <= 5; r++) {
    budget.formats.set(key(1, r), ugx);
    budget.formats.set(key(2, r), ugx);
    budget.formats.set(key(3, r), ugx);
    budget.formats.set(key(4, r), pct);
  }
  budget.widths.set(0, 16);
  budget.widths.set(1, 16);
  budget.widths.set(2, 16);
  budget.widths.set(3, 16);

  const summary = makeSheet("Summary");
  summary.frozenRows = 1;
  summary.cells.set(key(0, 0), "Metric");
  summary.cells.set(key(1, 0), "Value");
  summary.cells.set(key(0, 1), "Regions covered");
  summary.cells.set(key(1, 1), "4");
  summary.cells.set(key(0, 2), "Lookup (unsupported)");
  summary.cells.set(key(1, 2), '=XLOOKUP("Training", A2:A5, C2:C5)');
  summary.savedValues.set(key(1, 2), "UGX 580,000");
  summary.widths.set(0, 22);
  summary.widths.set(1, 18);

  return [budget, summary];
}

function seedForFile(fileId: string): MockSheet[] {
  return fileId === "s-budget" ? seedBudget() : seedSales();
}

function shiftFormula(formula: string, dCol: number, dRow: number): string {
  if (!formula.startsWith("=")) return formula;
  return (
    "=" +
    formula.slice(1).replace(/(\$?)([A-Z]+)(\$?)(\d+)/gi, (_m, absC, c, absR, r) => {
      const col = columnIndex(c.toUpperCase());
      const row = Number(r) - 1;
      const nextCol = absC ? col : col + dCol;
      const nextRow = absR ? row : row + dRow;
      if (nextCol < 0 || nextRow < 0) return "#REF!";
      return `${absC}${indexToCol(nextCol)}${absR}${nextRow + 1}`;
    })
  );
}

function rewriteFormulaForStructure(
  formula: string,
  rowAxis: boolean,
  at: number,
  count: number,
  sign: 1 | -1,
): string {
  if (!formula.startsWith("=")) return formula;
  return (
    "=" +
    formula.slice(1).replace(/(\$?)([A-Z]+)(\$?)(\d+)/gi, (_m, absC, c, absR, r) => {
      let col = columnIndex(c.toUpperCase());
      let row = Number(r) - 1;
      const idx = rowAxis ? row : col;
      if (sign < 0 && idx >= at && idx < at + count) return "#REF!";
      if (idx >= at) {
        if (rowAxis) row += sign * count;
        else col += sign * count;
      }
      return `${absC}${indexToCol(col)}${absR}${row + 1}`;
    })
  );
}

function evaluate(sheet: MockSheet, expr: string, depth = 0): number {
  if (depth > 20) throw new Error("circular");
  if (expr.includes("#REF!")) throw new Error("#REF!");
  const cellValue = (col: number, row: number): number => {
    const v = sheet.cells.get(key(col, row)) ?? "";
    if (v === "") return 0;
    const n = v.startsWith("=") ? evaluate(sheet, v.slice(1), depth + 1) : Number(v);
    return Number.isFinite(n) ? n : 0;
  };
  const text = expr
    .replace(/SUM\(([A-Z]+)(\d+):([A-Z]+)(\d+)\)/gi, (_m, c0, r0, c1, r1) => {
      let sum = 0;
      const startC = Math.min(columnIndex(c0.toUpperCase()), columnIndex(c1.toUpperCase()));
      const endC = Math.max(columnIndex(c0.toUpperCase()), columnIndex(c1.toUpperCase()));
      const startR = Math.min(Number(r0) - 1, Number(r1) - 1);
      const endR = Math.max(Number(r0) - 1, Number(r1) - 1);
      for (let c = startC; c <= endC; c++) {
        for (let r = startR; r <= endR; r++) sum += cellValue(c, r);
      }
      return String(sum);
    })
    .replace(/AVERAGE\(([A-Z]+)(\d+):([A-Z]+)(\d+)\)/gi, (_m, c0, r0, c1, r1) => {
      let sum = 0;
      let count = 0;
      const startC = Math.min(columnIndex(c0.toUpperCase()), columnIndex(c1.toUpperCase()));
      const endC = Math.max(columnIndex(c0.toUpperCase()), columnIndex(c1.toUpperCase()));
      const startR = Math.min(Number(r0) - 1, Number(r1) - 1);
      const endR = Math.max(Number(r0) - 1, Number(r1) - 1);
      for (let c = startC; c <= endC; c++) {
        for (let r = startR; r <= endR; r++) {
          sum += cellValue(c, r);
          count++;
        }
      }
      return count > 0 ? String(sum / count) : "0";
    })
    .replace(/\$?([A-Z]+)\$?(\d+)/gi, (_m, c, r) =>
      String(cellValue(columnIndex(c.toUpperCase()), Number(r) - 1)),
    );
  if (!/^[0-9+\-*/().\s]*$/.test(text)) throw new Error("#NAME?");
  return Function(`"use strict"; return (${text || "0"});`)() as number;
}

function formatNumberValue(n: number, format: NumberFormat): string {
  switch (format.kind) {
    case "general":
      return Number.isInteger(n) ? String(n) : String(Number(n.toFixed(6)));
    case "number":
      return n.toLocaleString("en-US", {
        useGrouping: format.thousands,
        minimumFractionDigits: format.decimals,
        maximumFractionDigits: format.decimals,
      });
    case "percent":
      return `${(n * 100).toLocaleString("en-US", {
        minimumFractionDigits: format.decimals,
        maximumFractionDigits: format.decimals,
      })}%`;
    case "currency":
      return `${format.code} ${n.toLocaleString("en-US", {
        minimumFractionDigits: format.decimals,
        maximumFractionDigits: format.decimals,
      })}`;
    case "date": {
      const epoch = Date.UTC(1899, 11, 30);
      const dt = new Date(epoch + Math.round(n) * 86_400_000);
      if (Number.isNaN(dt.getTime())) return String(n);
      return dt.toISOString().slice(0, 10);
    }
  }
}

function view(sheet: MockSheet, col: number, row: number): CellView {
  const cell = shown(sheet, col, row);
  const plain = cell.formula ?? (cell.kind === "number" ? cell.text.replace(/[^0-9.-]/g, "") : cell.text);
  return { ...cell, input: plain };
}

function shown(sheet: MockSheet, col: number, row: number): Omit<CellView, "input"> {
  const k = key(col, row);
  const input = sheet.cells.get(k) ?? "";
  const format: NumberFormat = sheet.formats.get(k) ?? { kind: "general" };
  if (input === "") return { text: "", kind: "empty", formula: null, saved: false, format };
  if (input.startsWith("=")) {
    const savedVal = sheet.savedValues.get(k);
    if (savedVal !== undefined) {
      return { text: savedVal, kind: "text", formula: input, saved: true, format };
    }
    try {
      const n = evaluate(sheet, input.slice(1));
      if (!Number.isFinite(n)) {
        return { text: "#DIV/0!", kind: "error", formula: input, saved: false, format };
      }
      return {
        text: formatNumberValue(n, format),
        kind: "number",
        formula: input,
        saved: false,
        format,
      };
    } catch (err) {
      const code = err instanceof Error && err.message.startsWith("#") ? err.message : "#NAME?";
      return { text: code, kind: "error", formula: input, saved: false, format };
    }
  }
  const upper = input.trim().toUpperCase();
  if (upper === "TRUE" || upper === "FALSE") {
    return { text: upper, kind: "bool", formula: null, saved: false, format };
  }
  const num = Number(input);
  if (input.trim() !== "" && Number.isFinite(num)) {
    return {
      text: formatNumberValue(num, format),
      kind: "number",
      formula: null,
      saved: false,
      format,
    };
  }
  return { text: input, kind: "text", formula: null, saved: false, format };
}

function extent(sheet: MockSheet): { columns: number; rows: number } {
  let columns = 0;
  let rows = 0;
  for (const k of sheet.cells.keys()) {
    const [c, r] = k.split(",").map(Number);
    columns = Math.max(columns, c + 1);
    rows = Math.max(rows, r + 1);
  }
  return { columns, rows };
}

function stateOf(book: MockBook): SheetsState {
  return {
    sheets: book.sheets.map((s) => ({
      name: s.name,
      ...extent(s),
      frozenRows: s.frozenRows,
      chartCount: s.charts.length,
    })),
    canUndo: book.undo.length > 0,
    canRedo: book.redo.length > 0,
    dirty: book.dirty,
    recoveryOn: true,
    filledCells: book.sheets.reduce((n, s) => n + s.cells.size, 0),
  };
}

const snapshot = (book: MockBook): MockSheet[] =>
  book.sheets.map((s) => ({
    name: s.name,
    cells: new Map(s.cells),
    formats: new Map(s.formats),
    widths: new Map(s.widths),
    frozenRows: s.frozenRows,
    savedValues: new Map(s.savedValues),
    charts: s.charts.map((c) => ({ ...c, range: { ...c.range } })),
  }));

/** Points formulas that read from `oldName` at `newName`, or breaks them with #REF! when null. */
function rewriteSheetRefs(book: MockBook, oldName: string, newName: string | null): void {
  const escaped = oldName.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
  const re = new RegExp(`(?:'${escaped.replace(/'/g, "''")}'|${escaped})!\\$?[A-Z]+\\$?\\d+(?::\\$?[A-Z]+\\$?\\d+)?`, "gi");
  for (const sheet of book.sheets) {
    for (const [k, v] of sheet.cells) {
      if (!v.startsWith("=")) continue;
      const next = v.replace(re, (m) => (newName === null ? "#REF!" : newName + m.slice(m.indexOf("!"))));
      if (next !== v) sheet.cells.set(k, next);
    }
  }
}

function change(book: MockBook, edit: () => void): SheetsState {
  const before = snapshot(book);
  edit();
  book.undo.push(before);
  book.redo = [];
  book.dirty = true;
  return stateOf(book);
}

function get(args: Record<string, unknown>): MockBook {
  const book = open.get(String(args.sessionId));
  if (!book) throw { code: "not-found", message: "That spreadsheet is no longer open." };
  return book;
}

function sheetOf(book: MockBook, args: Record<string, unknown>): MockSheet {
  const sheet = book.sheets[Number(args.sheet)];
  if (!sheet) throw { code: "no-such-sheet", message: "There is no such sheet." };
  return sheet;
}

function norm(r: Range): Range {
  return {
    col0: Math.min(r.col0, r.col1),
    row0: Math.min(r.row0, r.row1),
    col1: Math.max(r.col0, r.col1),
    row1: Math.max(r.row0, r.row1),
  };
}

function saved(book: MockBook, ext: string, state: SheetsState): SheetsSaved {
  const stem = book.fileName.replace(/\.[^.]+$/, "");
  const n = nextSaved++;
  const name = `${stem} (edited${n > 1 ? ` ${n}` : ""}).${ext}`;
  book.dirty = false;
  return {
    file: { id: `s-saved-${n}`, name },
    formulasKeptAsText: 0,
    notKept:
      ext === "csv"
        ? ["A CSV file holds one sheet of values only: formulas are saved as their results."]
        : [],
    state: { ...state, dirty: false },
  };
}

export const sheetsHandlers: MockHandlers = {
  sheets_files: () => files.map((f) => ({ ...f })),
  sheets_open: (args) => {
    if (open.size >= MAX_OPEN) {
      throw {
        code: "too-many-open",
        message: "Two spreadsheets are already open. Close one first.",
      };
    }
    const file = files.find((f) => f.id === args.fileId);
    if (!file) throw { code: "not-found", message: "That item could not be found." };
    if (file.tooBig) {
      throw {
        code: "too-big-for-sheets",
        message:
          "This spreadsheet is too big for Sheets. Open it in Clean instead, which handles large files.",
      };
    }
    const sessionId = `w${nextId++}`;
    const book: MockBook = {
      fileId: file.id,
      fileName: file.name,
      sheets: seedForFile(file.id),
      undo: [],
      redo: [],
      dirty: file.hasRecovery,
    };
    open.set(sessionId, book);
    const session: SheetsSession = {
      sessionId,
      fileName: file.name,
      format: file.format,
      state: stateOf(book),
      notKept:
        file.format === "xlsx"
          ? ["Colours, fonts and comments from the original Excel file are not kept."]
          : [],
      notices:
        file.format === "xlsx"
          ? ["One formula on Summary uses a function Sheets cannot calculate; its saved value is shown."]
          : [],
      recoveredEdits: file.hasRecovery ? 3 : 0,
    };
    return session;
  },
  sheets_close: (args) => {
    open.delete(String(args.sessionId));
  },
  sheets_discard_changes: (args) => {
    const book = get(args);
    book.sheets = seedForFile(book.fileId);
    book.undo = [];
    book.redo = [];
    book.dirty = false;
    return stateOf(book);
  },
  sheets_state: (args) => stateOf(get(args)),
  sheets_window: (args) => {
    const book = get(args);
    const sheet = sheetOf(book, args);
    const row0 = Number(args.row0);
    const col0 = Number(args.col0);
    const rows = Math.min(Number(args.rows), 1000);
    const cols = Math.min(Number(args.cols), 256);
    const { columns, rows: totalRows } = extent(sheet);
    const window: WindowView = {
      col0,
      row0,
      rows: Array.from({ length: rows }, (_, r) =>
        Array.from({ length: cols }, (_, c) => view(sheet, col0 + c, row0 + r)),
      ),
      columns,
      totalRows,
      frozenRows: sheet.frozenRows,
      widths: Array.from({ length: cols }, (_, c) => sheet.widths.get(col0 + c) ?? DEFAULT_WIDTH),
    };
    return window;
  },
  sheets_set_cell: (args) => {
    const book = get(args);
    const sheet = sheetOf(book, args);
    return change(book, () => {
      const input = String(args.input);
      const k = key(Number(args.col), Number(args.row));
      sheet.savedValues.delete(k);
      if (input.trim() === "") sheet.cells.delete(k);
      else sheet.cells.set(k, input);
    });
  },
  sheets_copy: (args) => {
    const sheet = sheetOf(get(args), args);
    const r = norm(args.range as Range);
    const block: Block = {
      origin: [r.col0, r.row0],
      rows: Array.from({ length: r.row1 - r.row0 + 1 }, (_, i) =>
        Array.from({ length: r.col1 - r.col0 + 1 }, (_, j) => {
          const k = key(r.col0 + j, r.row0 + i);
          const v = sheet.cells.get(k) ?? "";
          const fmt = sheet.formats.get(k) ?? null;
          return {
            value:
              v === ""
                ? { kind: "empty" as const }
                : v.startsWith("=")
                  ? { kind: "formula" as const, value: v }
                  : { kind: "text" as const, value: v },
            format: fmt,
          };
        }),
      ),
    };
    return block;
  },
  sheets_paste: (args) => {
    const book = get(args);
    const sheet = sheetOf(book, args);
    const block = args.block as Block;
    const dstCol = Number(args.col);
    const dstRow = Number(args.row);
    const dCol = block.origin ? dstCol - block.origin[0] : 0;
    const dRow = block.origin ? dstRow - block.origin[1] : 0;
    return change(book, () => {
      block.rows.forEach((row, i) =>
        row.forEach((cell, j) => {
          const k = key(dstCol + j, dstRow + i);
          sheet.savedValues.delete(k);
          if (cell.value.kind === "empty") sheet.cells.delete(k);
          else if (cell.value.kind === "formula") {
            sheet.cells.set(k, shiftFormula(cell.value.value, dCol, dRow));
          } else {
            sheet.cells.set(k, String("value" in cell.value ? cell.value.value : ""));
          }
          if (cell.format) sheet.formats.set(k, cell.format);
        }),
      );
    });
  },
  sheets_paste_text: (args) => {
    const book = get(args);
    const sheet = sheetOf(book, args);
    const dstCol = Number(args.col);
    const dstRow = Number(args.row);
    return change(book, () => {
      (args.rows as string[][]).forEach((row, i) =>
        row.forEach((text, j) => {
          const k = key(dstCol + j, dstRow + i);
          sheet.savedValues.delete(k);
          if (text === "") sheet.cells.delete(k);
          else sheet.cells.set(k, text);
        }),
      );
    });
  },
  sheets_clear: (args) => {
    const book = get(args);
    const sheet = sheetOf(book, args);
    const r = norm(args.range as Range);
    return change(book, () => {
      for (let c = r.col0; c <= r.col1; c++) {
        for (let w = r.row0; w <= r.row1; w++) {
          const k = key(c, w);
          sheet.cells.delete(k);
          sheet.savedValues.delete(k);
        }
      }
    });
  },
  sheets_fill: (args) => {
    const book = get(args);
    const sheet = sheetOf(book, args);
    const r = norm(args.range as Range);
    const down = args.direction === "down";
    return change(book, () => {
      for (let c = r.col0; c <= r.col1; c++) {
        for (let w = r.row0; w <= r.row1; w++) {
          if (down && w === r.row0) continue;
          if (!down && c === r.col0) continue;
          const srcCol = down ? c : r.col0;
          const srcRow = down ? r.row0 : w;
          const from = key(srcCol, srcRow);
          const to = key(c, w);
          sheet.savedValues.delete(to);
          const v = sheet.cells.get(from);
          if (v === undefined) sheet.cells.delete(to);
          else sheet.cells.set(to, shiftFormula(v, c - srcCol, w - srcRow));
          const fmt = sheet.formats.get(from);
          if (fmt) sheet.formats.set(to, fmt);
        }
      }
    });
  },
  sheets_replace: (args) => {
    const book = get(args);
    const sheet = sheetOf(book, args);
    const find = String(args.find);
    if (find === "" || find.length > 255) {
      throw { code: "bad-search", message: "Type the text to look for, up to 255 letters." };
    }
    const opts = args.options as { matchCase: boolean; wholeCell: boolean; formulas: boolean };
    const r = args.range ? norm(args.range as Range) : null;
    const swap = (text: string): string | null => {
      const fold = (x: string) => (opts.matchCase ? x : x.toLowerCase());
      if (opts.wholeCell) return fold(text) === fold(find) ? String(args.with) : null;
      let out = "";
      let i = 0;
      let hit = false;
      while (i < text.length) {
        if (fold(text.slice(i, i + find.length)) === fold(find)) {
          out += String(args.with);
          i += find.length;
          hit = true;
        } else out += text[i++];
      }
      return hit ? out : null;
    };
    let replaced = 0;
    const state = change(book, () => {
      for (const [k, v] of [...sheet.cells]) {
        const [c, w] = k.split(",").map(Number);
        if (r && (c < r.col0 || c > r.col1 || w < r.row0 || w > r.row1)) continue;
        if (v.startsWith("=") && !opts.formulas) continue;
        const next = swap(v);
        if (next === null) continue;
        sheet.cells.set(k, next);
        sheet.savedValues.delete(k);
        replaced++;
      }
    });
    return { state, replaced, skipped: 0 };
  },
  sheets_filter_view: (args) => {
    const book = get(args);
    const sheet = sheetOf(book, args);
    const q = args.query as {
      header: boolean;
      rules: { col: number; test: { test: string; text?: string; number?: number } }[];
      offset: number;
      count: number;
      col0: number;
      cols: number;
    };
    const { rows: total } = extent(sheet);
    const first = q.header ? 1 : 0;
    const passes = (row: number) =>
      q.rules.every((r) => {
        const text = view(sheet, r.col, row).text;
        const low = text.toLowerCase();
        const n = Number(text);
        const isNum = text.trim() !== "" && Number.isFinite(n);
        switch (r.test.test) {
          case "contains":
            return low.includes((r.test.text ?? "").toLowerCase());
          case "equals":
            return low.trim() === (r.test.text ?? "").trim().toLowerCase();
          case "greater":
            return isNum && n > (r.test.number ?? 0);
          case "less":
            return isNum && n < (r.test.number ?? 0);
          case "blank":
            return text.trim() === "";
          default:
            return text.trim() !== "";
        }
      });
    const line = (row: number) => ({
      row,
      cells: Array.from({ length: Math.min(q.cols, 256) }, (_, c) => view(sheet, q.col0 + c, row)),
    });
    const hits: number[] = [];
    for (let row = first; row < total; row++) if (passes(row)) hits.push(row);
    return {
      col0: q.col0,
      matching: hits.length,
      scanned: Math.max(0, total - first),
      offset: q.offset,
      heading: q.header && total > 0 ? line(0) : null,
      rows: hits.slice(q.offset, q.offset + Math.min(q.count, 500)).map(line),
    };
  },
  sheets_sort_by: (args) => sheetsHandlers.sheets_sort({ ...args, keys: args.keys }),
  sheets_sort: (args) => {
    const keys = (args.keys as { col: number; descending: boolean }[] | undefined) ?? [
      { col: Number(args.by), descending: Boolean(args.descending) },
    ];
    if (keys.length === 0 || keys.length > 5) {
      throw { code: "bad-sort-range", message: "Pick between 1 and 5 columns to sort by." };
    }
    const book = get(args);
    const sheet = sheetOf(book, args);
    const r = norm(args.range as Range);
    const first = r.row0 + (args.header ? 1 : 0);
    if (keys.some((k) => k.col < r.col0 || k.col > r.col1) || first >= r.row1) {
      throw {
        code: "bad-sort-range",
        message: "Select at least two rows, and sort by a column inside the selection.",
      };
    }
    // The mock refuses whenever any formula is in the sheet; the real engine checks what each reads.
    if ([...sheet.cells.values()].some((v) => v.startsWith("="))) {
      throw {
        code: "sort-changes-formulas",
        message:
          "These rows were not sorted, because a formula would then read different cells. Change the formulas to use fixed ranges, or sort a copy.",
      };
    }
    const rows: number[] = [];
    for (let w = first; w <= r.row1; w++) rows.push(w);
    const compare = (col: number, descending: boolean, a: number, b: number) => {
      const text = (w: number) => sheet.cells.get(key(col, w)) ?? "";
      const rank = (w: number) => {
        const v = text(w);
        return v === "" ? 3 : Number.isFinite(Number(v)) ? 0 : 1;
      };
      const [ra, rb] = [rank(a), rank(b)];
      if (ra === 3 || rb === 3) return ra - rb;
      if (ra !== rb) return descending ? rb - ra : ra - rb;
      const cmp =
        ra === 0 ? Number(text(a)) - Number(text(b)) : text(a).toLowerCase().localeCompare(text(b).toLowerCase());
      return descending ? -cmp : cmp;
    };
    const sorted = [...rows].sort((a, b) => {
      for (const k of keys) {
        const c = compare(k.col, k.descending, a, b);
        if (c !== 0) return c;
      }
      return 0;
    });
    return change(book, () => {
      const old = new Map(sheet.cells);
      const oldFormats = new Map(sheet.formats);
      sorted.forEach((src, i) => {
        for (let c = r.col0; c <= r.col1; c++) {
          const to = key(c, first + i);
          const from = key(c, src);
          const v = old.get(from);
          if (v === undefined) sheet.cells.delete(to);
          else sheet.cells.set(to, v);
          const f = oldFormats.get(from);
          if (f) sheet.formats.set(to, f);
          else sheet.formats.delete(to);
          sheet.savedValues.delete(to);
        }
      });
    });
  },
  sheets_insert: (args) => structure(args, 1),
  sheets_delete: (args) => structure(args, -1),
  sheets_add_sheet: (args) => {
    const book = get(args);
    const name = String(args.name).trim();
    if (
      !name ||
      name.length > 31 ||
      FORBIDDEN_SHEET_CHARS.test(name) ||
      book.sheets.some((s) => s.name.toLowerCase() === name.toLowerCase())
    ) {
      throw {
        code: "bad-sheet-name",
        message: "Use a different sheet name up to 31 characters without [ ] : * ? / \\.",
      };
    }
    return change(book, () => book.sheets.push(makeSheet(name)));
  },
  sheets_rename_sheet: (args) => {
    const book = get(args);
    const sheet = sheetOf(book, args);
    const name = String(args.name).trim();
    if (
      !name ||
      name.length > 31 ||
      FORBIDDEN_SHEET_CHARS.test(name) ||
      book.sheets.some((s) => s !== sheet && s.name.toLowerCase() === name.toLowerCase())
    ) {
      throw { code: "bad-sheet-name", message: "Pick a different name for the sheet." };
    }
    const old = sheet.name;
    return change(book, () => {
      rewriteSheetRefs(book, old, /^[A-Za-z_]\w*$/.test(name) ? name : `'${name}'`);
      sheet.name = name;
    });
  },
  sheets_delete_sheet: (args) => {
    const book = get(args);
    const sheet = sheetOf(book, args);
    if (book.sheets.length === 1) {
      throw { code: "last-sheet", message: "A workbook needs at least one sheet." };
    }
    return change(book, () => {
      rewriteSheetRefs(book, sheet.name, null);
      book.sheets.splice(book.sheets.indexOf(sheet), 1);
    });
  },
  sheets_move_sheet: (args) => {
    const book = get(args);
    const sheet = book.sheets[Number(args.from)];
    const to = Number(args.to);
    if (!sheet || !book.sheets[to]) {
      throw { code: "no-such-sheet", message: "There is no such sheet." };
    }
    return change(book, () => {
      book.sheets.splice(book.sheets.indexOf(sheet), 1);
      book.sheets.splice(to, 0, sheet);
    });
  },
  sheets_set_format: (args) => {
    const book = get(args);
    const sheet = sheetOf(book, args);
    const r = norm(args.range as Range);
    const format = args.format as NumberFormat;
    return change(book, () => {
      for (let c = r.col0; c <= r.col1; c++) {
        for (let w = r.row0; w <= r.row1; w++) {
          const k = key(c, w);
          if (format.kind === "general") sheet.formats.delete(k);
          else sheet.formats.set(k, format);
        }
      }
    });
  },
  sheets_set_width: (args) => {
    const book = get(args);
    const sheet = sheetOf(book, args);
    const col = Number(args.col);
    const width = Math.max(4, Math.min(80, Number(args.width)));
    return change(book, () => {
      sheet.widths.set(col, width);
    });
  },
  sheets_set_frozen: (args) => {
    const book = get(args);
    const sheet = sheetOf(book, args);
    const rows = Math.max(0, Math.min(20, Number(args.rows)));
    return change(book, () => {
      sheet.frozenRows = rows;
    });
  },
  sheets_charts: (args) => {
    const book = get(args);
    const sheet = sheetOf(book, args);
    return sheet.charts.map((c) => evalMockChart(sheet, c));
  },
  sheets_add_chart: (args) => {
    const book = get(args);
    const sheet = sheetOf(book, args);
    const range = norm(args.range as Range);
    const kind = args.kind as SheetChartKind;
    const header = Boolean(args.header);
    const title = String(args.title ?? "").trim();
    const probe: MockChart = { id: 0, kind, range, header, title };
    const evaluated = evalMockChart(sheet, probe);
    if (evaluated.error) {
      throw { code: "bad-chart", message: evaluated.error };
    }
    return change(book, () => {
      sheet.charts.push({ id: nextChartId++, kind, range, header, title });
    });
  },
  sheets_remove_chart: (args) => {
    const book = get(args);
    const sheet = sheetOf(book, args);
    const chartId = Number(args.chartId);
    const idx = sheet.charts.findIndex((c) => c.id === chartId);
    if (idx === -1) throw { code: "bad-chart", message: "That chart is no longer on this sheet." };
    return change(book, () => {
      sheet.charts.splice(idx, 1);
    });
  },
  sheets_undo: (args) => {
    const book = get(args);
    const before = book.undo.pop();
    if (before) {
      book.redo.push(snapshot(book));
      book.sheets = before;
    }
    return stateOf(book);
  },
  sheets_redo: (args) => {
    const book = get(args);
    const after = book.redo.pop();
    if (after) {
      book.undo.push(snapshot(book));
      book.sheets = after;
    }
    return stateOf(book);
  },
  sheets_save_xlsx: (args) => {
    const book = get(args);
    return saved(book, "xlsx", stateOf(book));
  },
  sheets_save_csv: (args) => {
    const book = get(args);
    sheetOf(book, args);
    return saved(book, "csv", stateOf(book));
  },
};

function structure(args: Record<string, unknown>, sign: 1 | -1): SheetsState {
  const book = get(args);
  const sheet = sheetOf(book, args);
  const at = Number(args.at);
  const count = Number(args.count);
  const rowAxis = args.axis === "row";
  return change(book, () => {
    const movedCells: Cells = new Map();
    const movedFormats: Formats = new Map();
    const movedSaved: Map<string, string> = new Map();
    for (const [k, v] of sheet.cells) {
      const [c, r] = k.split(",").map(Number);
      const index = rowAxis ? r : c;
      if (sign < 0 && index >= at && index < at + count) continue;
      const next = index >= at ? index + sign * count : index;
      const nextKey = rowAxis ? key(c, next) : key(next, r);
      movedCells.set(nextKey, rewriteFormulaForStructure(v, rowAxis, at, count, sign));
    }
    for (const [k, fmt] of sheet.formats) {
      const [c, r] = k.split(",").map(Number);
      const index = rowAxis ? r : c;
      if (sign < 0 && index >= at && index < at + count) continue;
      const next = index >= at ? index + sign * count : index;
      movedFormats.set(rowAxis ? key(c, next) : key(next, r), fmt);
    }
    for (const [k, sv] of sheet.savedValues) {
      const [c, r] = k.split(",").map(Number);
      const index = rowAxis ? r : c;
      if (sign < 0 && index >= at && index < at + count) continue;
      const next = index >= at ? index + sign * count : index;
      movedSaved.set(rowAxis ? key(c, next) : key(next, r), sv);
    }
    if (!rowAxis) {
      const movedWidths: Widths = new Map();
      for (const [c, w] of sheet.widths) {
        if (sign < 0 && c >= at && c < at + count) continue;
        movedWidths.set(c >= at ? c + sign * count : c, w);
      }
      sheet.widths = movedWidths;
    }
    sheet.cells = movedCells;
    sheet.formats = movedFormats;
    sheet.savedValues = movedSaved;
  });
}

function mockNum(sheet: MockSheet, col: number, row: number): number | null {
  const c = view(sheet, col, row);
  if (c.kind !== "number") return null;
  const raw = c.text.replace(/[^0-9eE.+-]/g, "");
  const n = Number(raw);
  return Number.isFinite(n) ? n : null;
}

function evalMockChart(sheet: MockSheet, c: MockChart): SheetChartData {
  const r = norm(c.range);
  const totalCols = Math.max(0, r.col1 - r.col0);
  const maxSeries = c.kind === "pie" || c.kind === "donut" ? 1 : 5;
  const usedCols = Math.min(totalCols, maxSeries);
  const truncatedSeries = Math.max(0, totalCols - usedCols);
  const firstRow = c.header ? r.row0 + 1 : r.row0;
  const headerAt = (col: number): string | null => {
    if (!c.header) return null;
    const t = view(sheet, col, r.row0).text.trim();
    return t.length > 0 ? t : null;
  };
  const xLabel = headerAt(r.col0);
  const yLabel = usedCols === 1 ? headerAt(r.col0 + 1) : null;
  if (usedCols === 0 || firstRow > r.row1) {
    return {
      id: c.id,
      kind: c.kind,
      range: r,
      header: c.header,
      title: c.title,
      xLabel,
      yLabel,
      categories: [],
      series: [],
      truncatedSeries,
      skippedNonNumbers: 0,
      error: "Select at least two columns: labels on the left and numbers to the right.",
    };
  }
  let skippedNonNumbers = 0;
  if (c.kind === "scatter") {
    const series = Array.from({ length: usedCols }, (_, i) => {
      const col = r.col0 + 1 + i;
      const points: [number, number][] = [];
      for (let row = firstRow; row <= r.row1; row++) {
        const x = mockNum(sheet, r.col0, row);
        const y = mockNum(sheet, col, row);
        if (x !== null && y !== null) points.push([x, y]);
        else if (view(sheet, r.col0, row).kind !== "empty" || view(sheet, col, row).kind !== "empty") {
          skippedNonNumbers++;
        }
      }
      return { name: headerAt(col) ?? `Series ${i + 1}`, values: [], points };
    });
    const hasPoints = series.some((s) => s.points.length > 0);
    return {
      id: c.id,
      kind: c.kind,
      range: r,
      header: c.header,
      title: c.title,
      xLabel,
      yLabel,
      categories: [],
      series,
      truncatedSeries,
      skippedNonNumbers,
      error: hasPoints ? null : "A scatter chart needs numbers in both the left column and a value column.",
    };
  }
  const categories: string[] = [];
  for (let row = firstRow; row <= r.row1; row++) {
    categories.push(view(sheet, r.col0, row).text);
  }
  let hasAny = false;
  const series = Array.from({ length: usedCols }, (_, i) => {
    const col = r.col0 + 1 + i;
    const values: (number | null)[] = [];
    for (let row = firstRow; row <= r.row1; row++) {
      const n = mockNum(sheet, col, row);
      if (n !== null) hasAny = true;
      else if (view(sheet, col, row).kind !== "empty") skippedNonNumbers++;
      values.push(n);
    }
    return { name: headerAt(col) ?? `Series ${i + 1}`, values, points: [] };
  });
  let error: string | null = null;
  if (!hasAny) error = "The selected value columns hold no numbers.";
  else if ((c.kind === "pie" || c.kind === "donut") && !series[0].values.some((v) => v !== null && v > 0)) {
    error = "A pie or donut chart needs at least one positive number.";
  }
  return {
    id: c.id,
    kind: c.kind,
    range: r,
    header: c.header,
    title: c.title,
    xLabel,
    yLabel,
    categories,
    series,
    truncatedSeries,
    skippedNonNumbers,
    error,
  };
}
