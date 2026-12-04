// Browser mock of the Docs commands, so a screen can be built without the app. It keeps documents in
// memory and follows the real rules loosely: undo, find and replace over plain text, new files beside.

import type {
  Block,
  DocChange,
  DocRow,
  DocState,
  Document,
  FindMatch,
  FindOptions,
  OutlineEntry,
  Span,
} from "../screens/docs/types.js";
import type { MockHandlers } from "./types.js";

interface MockDoc {
  fileName: string;
  fileId: string;
  recovered: boolean;
  doc: Document;
  undo: Document[];
  redo: Document[];
  dirty: boolean;
}

const MAX_OPEN = 3;
const open = new Map<string, MockDoc>();
let nextId = 1;

const rows: DocRow[] = [
  { id: "d-report", name: "report.md", sizeBytes: 420, kind: "markdown", hasRecovery: false },
  { id: "d-draft", name: "draft.md", sizeBytes: 310, kind: "markdown", hasRecovery: true },
  { id: "d-memo", name: "memo.docx", sizeBytes: 9120, kind: "word", hasRecovery: false },
  ...Array.from({ length: 60 }, (_, i) => ({
    id: `d-note-${i}`,
    name: `visit-note-${String(i + 1).padStart(2, "0")}.md`,
    sizeBytes: 200 + i * 7,
    kind: "markdown" as const,
    hasRecovery: false,
  })),
];

/// What each file holds. A file with no entry is empty.
const contents = new Map<string, Document>();

const sample = (): Document => ({
  blocks: [
    { type: "heading", level: 1, spans: [{ text: "Market visit report" }] },
    {
      type: "paragraph",
      spans: [
        { text: "Prices rose in " },
        { text: "three", bold: true },
        { text: " markets. " },
        { text: "The district table", italic: true },
        { text: " has the details; see " },
        { text: "the survey page", link: "https://example.org/survey" },
        { text: "." },
      ],
    },
    { type: "heading", level: 2, spans: [{ text: "What we saw" }] },
    {
      type: "list",
      ordered: false,
      start: 1,
      items: [
        { spans: [{ text: "Maize was dearer than last month" }] },
        {
          spans: [{ text: "Beans stayed steady" }],
          children: [
            {
              type: "list",
              ordered: true,
              start: 1,
              items: [{ spans: [{ text: "Fewer traders" }] }, { spans: [{ text: "Smaller bags" }] }],
            },
          ],
        },
      ],
    },
    {
      type: "table",
      header: [[{ text: "Market" }], [{ text: "Maize" }], [{ text: "Beans" }]],
      rows: [
        [[{ text: "North" }], [{ text: "1,200" }], [{ text: "900" }]],
        [[{ text: "East" }], [{ text: "1,350" }], [{ text: "950" }]],
      ],
    },
    { type: "picture", name: "logo.png", alt: "Our logo" },
    { type: "pageBreak" },
    { type: "heading", level: 2, spans: [{ text: "Next steps" }] },
    { type: "paragraph", spans: [{ text: "Visit the same markets again in March and compare prices." }] },
  ],
});

const PATTERN_CHARS = /[.*+?^${}()|[\]\\]/g;

function pattern(query: string, options: FindOptions): RegExp {
  const word = options.wholeWord ? "\\b" : "";
  return new RegExp(word + query.replace(PATTERN_CHARS, "\\$&") + word, options.matchCase ? "g" : "gi");
}

/** The shape the real engine gives back: empty blocks gone, equal neighbouring text joined. */
function canonical(doc: Document): Document {
  const join = (spans: Span[]): Span[] => {
    const out: Span[] = [];
    for (const s of spans) {
      const last = out[out.length - 1];
      if (s.text === "") continue;
      if (last && !!last.bold === !!s.bold && !!last.italic === !!s.italic && last.link === s.link) {
        last.text += s.text;
      } else out.push({ ...s });
    }
    return out;
  };
  const blocks: Block[] = [];
  for (const b of structuredClone(doc.blocks)) {
    if (b.type === "heading" || b.type === "paragraph") {
      b.spans = join(b.spans);
      if (b.spans.length === 0 || spansText(b.spans).trim() === "") continue;
    }
    blocks.push(b);
  }
  return { blocks };
}

const spansText = (spans: Span[]): string => spans.map((s) => s.text).join("");

function blockText(block: Block): string {
  switch (block.type) {
    case "heading":
    case "paragraph":
      return spansText(block.spans);
    case "list":
      return block.items.map((i) => spansText(i.spans)).join(" ");
    case "table":
      return [...block.header, ...block.rows.flat()].map(spansText).join(" ");
    default:
      return "";
  }
}

function stateOf(d: MockDoc): DocState {
  const outline: OutlineEntry[] = [];
  d.doc.blocks.forEach((b, block) => {
    if (b.type === "heading") outline.push({ block, level: b.level, text: spansText(b.spans) });
  });
  const words = d.doc.blocks
    .map(blockText)
    .join(" ")
    .split(/\s+/)
    .filter((w) => /[\p{L}\p{N}]/u.test(w)).length;
  return {
    canUndo: d.undo.length > 0,
    canRedo: d.redo.length > 0,
    dirty: d.dirty,
    recovered: d.recovered,
    journalBehind: false,
    wordCount: words,
    outline,
  };
}

function changeOf(d: MockDoc): DocChange {
  return { document: structuredClone(d.doc), state: stateOf(d) };
}

function session(args: Record<string, unknown>): MockDoc {
  const d = open.get(String(args.sessionId));
  if (!d) throw { code: "not-found", message: "That item could not be found." };
  return d;
}

function commit(d: MockDoc, next: Document): void {
  d.undo.push(d.doc);
  d.redo = [];
  d.doc = next;
  d.dirty = true;
}

function matches(d: MockDoc, query: string, options: FindOptions): FindMatch[] {
  if (query === "") return [];
  const found: FindMatch[] = [];
  d.doc.blocks.forEach((b, block) => {
    const text = blockText(b);
    for (const m of text.matchAll(pattern(query, options))) {
      const at = m.index ?? 0;
      found.push({ ordinal: found.length, block, context: text.slice(Math.max(0, at - 30), at + 30) });
    }
  });
  return found.slice(0, 10_000);
}

function allSpanLists(b: Block): Span[][] {
  switch (b.type) {
    case "heading":
    case "paragraph":
      return [b.spans];
    case "list":
      return b.items.flatMap((i) => [i.spans, ...(i.children ?? []).flatMap(allSpanLists)]);
    case "table":
      return [...b.header, ...b.rows.flat()];
    default:
      return [];
  }
}

function replaceText(d: MockDoc, query: string, withText: string, options: FindOptions, only?: number) {
  const next = structuredClone(d.doc);
  let seen = 0;
  let replaced = 0;
  for (const b of next.blocks) {
    for (const spans of allSpanLists(b)) {
      for (const s of spans) {
        s.text = s.text.replace(pattern(query, options), (m) => {
          const mine = seen++;
          if (only !== undefined && only !== mine) return m;
          replaced++;
          return withText;
        });
      }
    }
  }
  if (replaced > 0) commit(d, canonical(next));
  return { replaced, change: changeOf(d) };
}

function freeName(name: string): string {
  const dot = name.lastIndexOf(".");
  const stem = name.slice(0, dot);
  const ext = name.slice(dot);
  let candidate = name;
  for (let n = 2; rows.some((r) => r.name === candidate); n++) candidate = `${stem} ${n}${ext}`;
  return candidate;
}

function newFile(wanted: string, content?: Document): { id: string; name: string } {
  const name = freeName(wanted);
  const file = { id: `d-new-${nextId++}`, name };
  rows.push({
    id: file.id,
    name,
    sizeBytes: content ? 400 : name.endsWith(".docx") ? 8000 : 0,
    kind: name.endsWith(".docx") ? "word" : "markdown",
    hasRecovery: false,
  });
  if (content) contents.set(file.id, structuredClone(content));
  return file;
}

function saved(row: DocRow): Document {
  return structuredClone(contents.get(row.id) ?? (row.sizeBytes === 0 ? { blocks: [] } : sample()));
}

const mockTemplate = (kind: string): Document | undefined => {
  if (kind === "report") {
    return {
      blocks: [
        { type: "heading", level: 1, spans: [{ text: "Report title" }] },
        { type: "paragraph", spans: [{ text: "Prepared by: [Your name] | Date: [Date]" }] },
        { type: "heading", level: 2, spans: [{ text: "Summary" }] },
        { type: "paragraph", spans: [{ text: "Write two or three sentences that give the main result of this report." }] },
      ],
    };
  }
  if (kind === "minutes") {
    return {
      blocks: [
        { type: "heading", level: 1, spans: [{ text: "Meeting minutes" }] },
        { type: "paragraph", spans: [{ text: "Date: [Date] | Place: [Place]" }] },
        { type: "heading", level: 2, spans: [{ text: "Decisions" }] },
        { type: "list", ordered: false, start: 1, items: [{ spans: [{ text: "First decision agreed by the group" }] }] },
      ],
    };
  }
  if (kind === "letter") {
    return {
      blocks: [
        { type: "paragraph", spans: [{ text: "[Your name or group]" }] },
        { type: "paragraph", spans: [{ text: "Dear [Name]," }] },
        { type: "heading", level: 2, spans: [{ text: "Subject: [Short subject line]" }] },
        { type: "paragraph", spans: [{ text: "Write the main reason for your letter in the first paragraph." }] },
      ],
    };
  }
  return undefined;
};

export const docsHandlers: MockHandlers = {
  docs_list: () => rows.map((r) => ({ ...r })),
  docs_picture_files: () => [
    { id: "p-chart", name: "charts/monthly-sales.png", sizeBytes: 34_800 },
    { id: "p-logo", name: "logo.png", sizeBytes: 2048 },
    { id: "p-map", name: "district-map.png", sizeBytes: 48_200 },
    { id: "p-photo", name: "market-photo.jpg", sizeBytes: 310_000 },
  ],
  docs_create: (a) => newFile(`${String(a.name || "Untitled")}.md`, mockTemplate(String(a.template ?? "blank"))),
  docs_open: (a) => {
    if (open.size >= MAX_OPEN) {
      throw { code: "too-many-open-docs", message: "Too many documents are open. Close one first." };
    }
    const row = rows.find((r) => r.id === a.fileId);
    if (!row || row.kind !== "markdown") {
      throw { code: "not-a-document", message: "Docs opens Markdown files. For a Word file, import it first." };
    }
    const id = `ds${nextId++}`;
    const d: MockDoc = {
      fileName: row.name,
      fileId: row.id,
      recovered: row.hasRecovery,
      doc: saved(row),
      undo: [],
      redo: [],
      dirty: row.hasRecovery,
    };
    open.set(id, d);
    return {
      sessionId: id,
      fileName: d.fileName,
      document: structuredClone(d.doc),
      state: stateOf(d),
      droppedMarks: [],
    };
  },
  docs_close: (a) => void open.delete(String(a.sessionId)),
  docs_set: (a) => {
    const d = session(a);
    commit(d, canonical(a.document as Document));
    return changeOf(d);
  },
  docs_checkpoint: () => undefined,
  docs_undo: (a) => {
    const d = session(a);
    const before = d.undo.pop();
    if (before) {
      d.redo.push(d.doc);
      d.doc = before;
    }
    return changeOf(d);
  },
  docs_redo: (a) => {
    const d = session(a);
    const after = d.redo.pop();
    if (after) {
      d.undo.push(d.doc);
      d.doc = after;
    }
    return changeOf(d);
  },
  docs_discard_changes: (a) => {
    const d = session(a);
    d.doc = saved(rows.find((r) => r.id === d.fileId) ?? rows[0]);
    d.recovered = false;
    d.undo = [];
    d.redo = [];
    d.dirty = false;
    return changeOf(d);
  },
  docs_save: (a) => {
    const d = session(a);
    d.dirty = false;
    d.recovered = false;
    const file = newFile(d.fileName.replace(/( \(edited\))?\.md$/, " (edited).md"), d.doc);
    return { file, state: stateOf(d) };
  },
  docs_find: (a) => matches(session(a), String(a.query), (a.options ?? {}) as FindOptions),
  docs_replace_all: (a) =>
    replaceText(session(a), String(a.query), String(a.with), (a.options ?? {}) as FindOptions),
  docs_replace_one: (a) =>
    replaceText(session(a), String(a.query), String(a.with), (a.options ?? {}) as FindOptions, Number(a.ordinal)),
  docs_picture: (a) => {
    session(a);
    const names: Record<string, string> = {
      "p-chart": "charts/monthly-sales.png",
      "p-logo": "logo.png",
      "p-map": "district-map.png",
      "p-photo": "market-photo.jpg",
    };
    const name = names[String(a.fileId)];
    if (!name) throw { code: "not-a-picture", message: "That file is not a picture." };
    return { type: "picture", name, alt: String(a.alt ?? "") };
  },
  docs_picture_data: (a) => {
    session(a);
    if (String(a.name).includes("..")) throw { code: "picture-unavailable", message: "This picture is missing." };
    // A one pixel PNG.
    return {
      mime: "image/png",
      base64:
        "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNkYPhfDwAChwGA60e6kgAAAABJRU5ErkJggg==",
    };
  },
  docs_table_files: () => [
    { id: "t-prices", name: "market-prices.csv", sizeBytes: 1420, kind: "csv" },
    { id: "t-book", name: "monthly-summary.xlsx", sizeBytes: 18_400, kind: "xlsx" },
  ],
  docs_table_info: (a) => {
    if (a.fileId === "t-book") {
      const sheet = a.sheet === "Districts" ? "Districts" : "Totals";
      return {
        kind: "xlsx",
        sheets: ["Totals", "Districts"],
        sheet,
        columns: sheet === "Districts" ? ["District", "Trips", "Spent"] : ["Month", "Maize", "Beans", "Millet"],
        rowCount: sheet === "Districts" ? 12 : 4,
        maxRows: 200,
        maxColumns: 12,
      };
    }
    return {
      kind: "csv",
      sheets: [],
      sheet: null,
      columns: ["Market", "Maize", "Beans", "Notes"],
      rowCount: 3,
      maxRows: 200,
      maxColumns: 12,
    };
  },
  docs_table_from_file: (a) => {
    session(a);
    const cols = Array.isArray(a.columns) ? (a.columns as number[]) : [0, 1];
    const allCols =
      a.fileId === "t-book" && a.sheet === "Districts"
        ? ["District", "Trips", "Spent"]
        : a.fileId === "t-book"
          ? ["Month", "Maize", "Beans", "Millet"]
          : ["Market", "Maize", "Beans", "Notes"];
    const sampleRows = [
      ["North", "1,200", "900", "Steady"],
      ["East", "1,350", "950", "Higher"],
      ["West", "1,100", "880", "Lower"],
    ];
    const picked = cols.filter((c) => c >= 0 && c < allCols.length).slice(0, 12);
    return {
      block: {
        type: "table",
        header: picked.map((c) => [{ text: allCols[c] }]),
        rows: sampleRows.map((r) => picked.map((c) => [{ text: r[c] ?? "" }])),
      },
      totalRows: sampleRows.length,
      keptRows: sampleRows.length,
      totalColumns: allCols.length,
      keptColumns: picked.length,
    };
  },
  docs_import_word: (a) => {
    if (!rows.some((r) => r.id === a.fileId && r.kind === "word")) {
      throw { code: "not-a-word-file", message: "Only Word files with the .docx ending can be imported." };
    }
    return {
      file: newFile("memo.md", sample()),
      pictures: 1,
      leftOut: [
        { kind: "comments", count: 2 },
        { kind: "trackedChanges", count: 1 },
        { kind: "headersFooters", count: 2 },
      ],
    };
  },
  docs_export_word: (a) => {
    const d = session(a);
    return { file: newFile(d.fileName.replace(/\.md$/, ".docx")), skippedPictures: [] };
  },
};
