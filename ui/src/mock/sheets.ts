// Browser mock of the Sheets commands, so a screen can be built without the app. Cells hold what was
// typed. Numbers, cell names, + - * / and SUM(range) are worked out; the rest of the rules (limits,
// number formats, structure edits, files beside) are only loosely followed.

import type {
  Block,
  CellView,
  Range,
  SheetFile,
  SheetsSaved,
  SheetsSession,
  SheetsState,
  WindowView,
} from "../screens/sheets/types.js";
import type { MockHandlers } from "./types.js";

type Cells = Map<string, string>;
interface MockSheet {
  name: string;
  cells: Cells;
}
interface MockBook {
  fileName: string;
  sheets: MockSheet[];
  undo: MockSheet[][];
  redo: MockSheet[][];
  dirty: boolean;
}

const MAX_OPEN = 2;
const DEFAULT_WIDTH = 8.43;
const open = new Map<string, MockBook>();
let nextId = 1;
let nextSaved = 1;

const files: SheetFile[] = [
  { id: "s-sales", name: "sales.csv", sizeBytes: 220, format: "csv", tooBig: false, hasRecovery: false },
  { id: "s-budget", name: "budget.xlsx", sizeBytes: 9120, format: "xlsx", tooBig: false, hasRecovery: true },
  { id: "s-huge", name: "all-visits.csv", sizeBytes: 90_000_000, format: "csv", tooBig: true, hasRecovery: false },
];

const key = (col: number, row: number) => `${col},${row}`;
const columnIndex = (name: string) => [...name].reduce((n, c) => n * 26 + c.charCodeAt(0) - 64, 0) - 1;

function seed(): MockSheet[] {
  const cells: Cells = new Map();
  const rows = [
    ["item", "quantity", "price"],
    ["Beans", "20", "100"],
    ["Maize", "18", "90"],
    ["Rice", "30", "210"],
    ["Total", "=SUM(B2:B4)", "=SUM(C2:C4)"],
  ];
  rows.forEach((r, row) => r.forEach((v, col) => cells.set(key(col, row), v)));
  return [{ name: "Sheet1", cells }];
}

function evaluate(sheet: MockSheet, expr: string, depth = 0): number {
  if (depth > 20) throw new Error("circular");
  const cellValue = (col: number, row: number): number => {
    const v = sheet.cells.get(key(col, row)) ?? "";
    const n = v.startsWith("=") ? evaluate(sheet, v.slice(1), depth + 1) : Number(v);
    return Number.isFinite(n) ? n : 0;
  };
  const text = expr.replace(/SUM\(([A-Z]+)(\d+):([A-Z]+)(\d+)\)/gi, (_m, c0, r0, c1, r1) => {
    let sum = 0;
    for (let c = columnIndex(c0.toUpperCase()); c <= columnIndex(c1.toUpperCase()); c++)
      for (let r = Number(r0) - 1; r <= Number(r1) - 1; r++) sum += cellValue(c, r);
    return String(sum);
  }).replace(/([A-Z]+)(\d+)/gi, (_m, c, r) => String(cellValue(columnIndex(c.toUpperCase()), Number(r) - 1)));
  if (!/^[0-9+\-*/().\s]*$/.test(text)) throw new Error("name");
  return Function(`"use strict"; return (${text || "0"});`)() as number;
}

function view(sheet: MockSheet, col: number, row: number): CellView {
  const input = sheet.cells.get(key(col, row)) ?? "";
  const base = { saved: false, format: { kind: "general" } as const };
  if (input === "") return { text: "", kind: "empty", formula: null, ...base };
  if (input.startsWith("=")) {
    try {
      const n = evaluate(sheet, input.slice(1));
      if (!Number.isFinite(n)) return { text: "#DIV/0!", kind: "error", formula: input, ...base };
      return { text: String(n), kind: "number", formula: input, ...base };
    } catch {
      return { text: "#NAME?", kind: "error", formula: input, ...base };
    }
  }
  const isNumber = input.trim() !== "" && Number.isFinite(Number(input));
  return { text: input, kind: isNumber ? "number" : "text", formula: null, ...base };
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
    sheets: book.sheets.map((s) => ({ name: s.name, ...extent(s), frozenRows: 0 })),
    canUndo: book.undo.length > 0,
    canRedo: book.redo.length > 0,
    dirty: book.dirty,
    recoveryOn: true,
    filledCells: book.sheets.reduce((n, s) => n + s.cells.size, 0),
  };
}

const snapshot = (book: MockBook): MockSheet[] =>
  book.sheets.map((s) => ({ name: s.name, cells: new Map(s.cells) }));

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
  if (!book) throw { code: "not-found", message: "That item could not be found." };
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
    notKept: ext === "csv" ? ["A CSV file holds values only: formulas are saved as their results."] : [],
    state: { ...state, dirty: false },
  };
}

export const sheetsHandlers: MockHandlers = {
  sheets_files: () => files.map((f) => ({ ...f })),
  sheets_open: (args) => {
    if (open.size >= MAX_OPEN) {
      throw { code: "too-many-open", message: "Two spreadsheets are already open. Close one first." };
    }
    const file = files.find((f) => f.id === args.fileId);
    if (!file) throw { code: "not-found", message: "That item could not be found." };
    if (file.tooBig) {
      throw {
        code: "too-big-for-sheets",
        message: "This spreadsheet is too big for Sheets. Open it in Clean instead, which handles large files.",
      };
    }
    const sessionId = `w${nextId++}`;
    const book: MockBook = { fileName: file.name, sheets: seed(), undo: [], redo: [], dirty: file.hasRecovery };
    open.set(sessionId, book);
    const session: SheetsSession = {
      sessionId,
      fileName: file.name,
      format: file.format,
      state: stateOf(book),
      notKept: file.format === "xlsx" ? ["Colours and fonts are not kept."] : [],
      notices: [],
      recoveredEdits: file.hasRecovery ? 3 : 0,
    };
    return session;
  },
  sheets_close: (args) => {
    open.delete(String(args.sessionId));
  },
  sheets_discard_changes: (args) => {
    const book = get(args);
    book.sheets = seed();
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
      frozenRows: 0,
      widths: Array.from({ length: cols }, () => DEFAULT_WIDTH),
    };
    return window;
  },
  sheets_set_cell: (args) => {
    const book = get(args);
    const sheet = sheetOf(book, args);
    return change(book, () => {
      const input = String(args.input);
      const k = key(Number(args.col), Number(args.row));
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
          const v = sheet.cells.get(key(r.col0 + j, r.row0 + i)) ?? "";
          return {
            value: v === "" ? { kind: "empty" as const } : v.startsWith("=") ? { kind: "formula" as const, value: v } : { kind: "text" as const, value: v },
            format: null,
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
    return change(book, () => {
      block.rows.forEach((row, i) =>
        row.forEach((cell, j) => {
          const k = key(Number(args.col) + j, Number(args.row) + i);
          if (cell.value.kind === "empty") sheet.cells.delete(k);
          else sheet.cells.set(k, String("value" in cell.value ? cell.value.value : ""));
        }),
      );
    });
  },
  sheets_paste_text: (args) => {
    const book = get(args);
    const sheet = sheetOf(book, args);
    return change(book, () => {
      (args.rows as string[][]).forEach((row, i) =>
        row.forEach((text, j) => {
          const k = key(Number(args.col) + j, Number(args.row) + i);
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
      for (let c = r.col0; c <= r.col1; c++) for (let w = r.row0; w <= r.row1; w++) sheet.cells.delete(key(c, w));
    });
  },
  sheets_fill: (args) => {
    const book = get(args);
    const sheet = sheetOf(book, args);
    const r = norm(args.range as Range);
    return change(book, () => {
      for (let c = r.col0; c <= r.col1; c++)
        for (let w = r.row0; w <= r.row1; w++) {
          const from = args.direction === "down" ? key(c, r.row0) : key(r.col0, w);
          const v = sheet.cells.get(from);
          if (v === undefined) sheet.cells.delete(key(c, w));
          else sheet.cells.set(key(c, w), v);
        }
    });
  },
  sheets_insert: (args) => structure(args, 1),
  sheets_delete: (args) => structure(args, -1),
  sheets_add_sheet: (args) => {
    const book = get(args);
    const name = String(args.name).trim();
    if (!name || book.sheets.some((s) => s.name.toLowerCase() === name.toLowerCase())) {
      throw { code: "bad-sheet-name", message: "Pick a different name for the sheet." };
    }
    return change(book, () => book.sheets.push({ name, cells: new Map() }));
  },
  sheets_set_format: (args) => change(get(args), () => undefined),
  sheets_set_width: (args) => change(get(args), () => undefined),
  sheets_set_frozen: (args) => change(get(args), () => undefined),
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

/** Moves cells for an inserted (+1) or deleted (-1) run of rows or columns. References are not rewritten. */
function structure(args: Record<string, unknown>, sign: 1 | -1): SheetsState {
  const book = get(args);
  const sheet = sheetOf(book, args);
  const at = Number(args.at);
  const count = Number(args.count);
  const rowAxis = args.axis === "row";
  return change(book, () => {
    const moved: Cells = new Map();
    for (const [k, v] of sheet.cells) {
      const [c, r] = k.split(",").map(Number);
      const index = rowAxis ? r : c;
      if (sign < 0 && index >= at && index < at + count) continue;
      const next = index >= at ? index + sign * count : index;
      moved.set(rowAxis ? key(c, next) : key(next, r), v);
    }
    sheet.cells = moved;
  });
}
