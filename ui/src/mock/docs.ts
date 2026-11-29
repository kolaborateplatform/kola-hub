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
  { id: "d-memo", name: "memo.docx", sizeBytes: 9120, kind: "word", hasRecovery: false },
];

const sample = (): Document => ({
  blocks: [
    { type: "heading", level: 1, spans: [{ text: "Market visit report" }] },
    {
      type: "paragraph",
      spans: [{ text: "Prices rose in " }, { text: "three", bold: true }, { text: " markets." }],
    },
    { type: "pageBreak" },
  ],
});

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
    recovered: false,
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
  const flags = options.matchCase ? "g" : "gi";
  const pattern = new RegExp(
    (options.wholeWord ? "\\b" : "") + query.replace(/[.*+?^${}()|[\]\\]/g, "\\$&") + (options.wholeWord ? "\\b" : ""),
    flags,
  );
  d.doc.blocks.forEach((b, block) => {
    for (const m of blockText(b).matchAll(pattern)) {
      const at = m.index ?? 0;
      found.push({ ordinal: found.length, block, context: blockText(b).slice(Math.max(0, at - 30), at + 30) });
    }
  });
  return found;
}

function replaceText(d: MockDoc, query: string, withText: string, options: FindOptions, only?: number) {
  const pattern = new RegExp(query.replace(/[.*+?^${}()|[\]\\]/g, "\\$&"), options.matchCase ? "g" : "gi");
  const next = structuredClone(d.doc);
  let seen = 0;
  let replaced = 0;
  const swap = (spans: Span[]) => {
    for (const s of spans) {
      s.text = s.text.replace(pattern, (m) => {
        const mine = seen++;
        if (only !== undefined && only !== mine) return m;
        replaced++;
        return withText;
      });
    }
  };
  for (const b of next.blocks) {
    if (b.type === "heading" || b.type === "paragraph") swap(b.spans);
  }
  if (replaced > 0) commit(d, next);
  return { replaced, change: changeOf(d) };
}

function newFile(name: string): { id: string; name: string } {
  const file = { id: `d-new-${nextId++}`, name };
  rows.push({ id: file.id, name, sizeBytes: 0, kind: name.endsWith(".docx") ? "word" : "markdown", hasRecovery: false });
  return file;
}

export const docsHandlers: MockHandlers = {
  docs_list: () => rows.map((r) => ({ ...r })),
  docs_picture_files: () => [{ id: "p-logo", name: "logo.png", sizeBytes: 2048 }],
  docs_create: (a) => newFile(`${String(a.name || "Untitled")}.md`),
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
      doc: row.sizeBytes === 0 ? { blocks: [] } : sample(),
      undo: [],
      redo: [],
      dirty: false,
    };
    open.set(id, d);
    return { sessionId: id, fileName: d.fileName, document: structuredClone(d.doc), state: stateOf(d) };
  },
  docs_close: (a) => void open.delete(String(a.sessionId)),
  docs_set: (a) => {
    const d = session(a);
    commit(d, structuredClone(a.document as Document));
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
    d.doc = sample();
    d.undo = [];
    d.redo = [];
    d.dirty = false;
    return changeOf(d);
  },
  docs_save: (a) => {
    const d = session(a);
    d.dirty = false;
    return { file: newFile(d.fileName.replace(/\.md$/, " (edited).md")), state: stateOf(d) };
  },
  docs_find: (a) => matches(session(a), String(a.query), (a.options ?? {}) as FindOptions),
  docs_replace_all: (a) =>
    replaceText(session(a), String(a.query), String(a.with), (a.options ?? {}) as FindOptions),
  docs_replace_one: (a) =>
    replaceText(session(a), String(a.query), String(a.with), (a.options ?? {}) as FindOptions, Number(a.ordinal)),
  docs_picture: (a) => {
    session(a);
    return { type: "picture", name: "logo.png", alt: String(a.alt ?? "") };
  },
  docs_picture_data: (a) => {
    session(a);
    // A one pixel PNG.
    return {
      mime: "image/png",
      base64:
        "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNkYPhfDwAChwGA60e6kgAAAABJRU5ErkJggg==",
    };
  },
  docs_import_word: (a) => {
    if (!rows.some((r) => r.id === a.fileId && r.kind === "word")) {
      throw { code: "not-a-word-file", message: "Only Word files with the .docx ending can be imported." };
    }
    return { file: newFile("memo.md"), pictures: 1, leftOut: [{ kind: "comments", count: 2 }] };
  },
  docs_export_word: (a) => {
    const d = session(a);
    return { file: newFile(d.fileName.replace(/\.md$/, ".docx")), skippedPictures: [] };
  },
};
