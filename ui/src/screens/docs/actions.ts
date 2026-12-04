// What the Docs screen does. Calls to the engine run one after another, so an edit is never
// overtaken by the undo that follows it.

import { t } from "../../i18n.js";
import { printScreen } from "../../print.js";
import { refreshProjectData, renderApp, setNotice, showError, state } from "../../state.js";
import { registerCloseFlusher } from "../../close.js";
import { docsApi } from "./api.js";
import { currentBlock, isSafeLink, pageIndexOf } from "./model.js";
import { fillEditor, forgetPictures, goToPage, restoreSelection, syncFromDom } from "./page.js";
import { resetDocument, store } from "./store.js";
import type { Block, DocChange, DocTemplate, FindOptions } from "./types.js";

const FLUSH_DELAY_MS = 700;
const FIND_DELAY_MS = 300;
/** A little over the engine's two second gap between safety copies. */
const JOURNAL_RETRY_MS = 2100;
const MAX_TABLE_ROWS = 50;
const MAX_TABLE_COLS = 12;

/** Parts of the screen that can be refreshed without redrawing the page. Set on every draw. */
export const hooks = {
  chrome: (): void => undefined,
  outline: (): void => undefined,
  results: (): void => undefined,
  style: (): void => undefined,
};

let chain: Promise<unknown> = Promise.resolve();
let flushTimer: ReturnType<typeof setTimeout> | null = null;
let findTimer: ReturnType<typeof setTimeout> | null = null;
let journalTimer: ReturnType<typeof setTimeout> | null = null;

function enqueue<T>(job: () => Promise<T>): Promise<T | undefined> {
  const next = chain.then(job).catch((err: unknown) => {
    showError(err);
    return undefined;
  });
  chain = next;
  return next;
}

// ---- Documents and the list ----

export async function loadRows(): Promise<void> {
  const project = state.activeProject;
  if (!project) return;
  store.loadingRows = true;
  try {
    store.rows = await docsApi.list(project.id);
  } catch (err) {
    store.rows = [];
    showError(err);
  } finally {
    store.loadingRows = false;
  }
  if (state.route === "docs") renderApp();
}

/** Called on every draw: a different project means the open document must go. */
export function followProject(): void {
  const id = state.activeProject?.id ?? null;
  if (store.projectId === id) return;
  const old = store.session;
  store.projectId = id;
  store.rows = null;
  store.importReport = null;
  if (old) {
    // Drop the document only once its edits are safe; a refusal keeps it open and shows the reason.
    void enqueue(async () => {
      if (store.session !== old) return;
      await flushNow();
      await docsApi.checkpoint(old.sessionId);
      await docsApi.close(old.sessionId);
      forgetPictures();
      resetDocument();
      renderApp();
    });
  }
}

export function openDoc(fileId: string): Promise<void> {
  const project = state.activeProject;
  if (!project) return Promise.resolve();
  return enqueue(async () => {
    if (store.session) await closeNow();
    await openFresh(project.id, fileId);
  }).then(() => undefined);
}

export function createDoc(name: string, template: DocTemplate = "blank"): Promise<void> {
  const project = state.activeProject;
  if (!project) return Promise.resolve();
  const wanted = name.trim() === "" ? t("docs.newDefaultName") : name.trim();
  return enqueue(async () => {
    const file = await docsApi.create(project.id, wanted, template);
    store.newName = "";
    store.newTemplate = "blank";
    void refreshProjectData().catch(() => undefined);
    await loadRows();
    await openFresh(project.id, file.id);
  }).then(() => undefined);
}

async function openFresh(projectId: string, fileId: string): Promise<void> {
  const view = await docsApi.open(projectId, fileId);
  if (state.activeProject?.id !== projectId) {
    // The person changed project while this was opening.
    await docsApi.close(view.sessionId).catch(() => undefined);
    return;
  }
  resetDocument();
  forgetPictures();
  store.session = { sessionId: view.sessionId, fileName: view.fileName };
  store.state = view.state;
  store.doc = view.document;
  store.recoveryKeptAside = Boolean(view.recoveryKeptAside);
  store.droppedMarks = view.droppedMarks ?? [];
  store.sideTab = "outline";
  store.focusKey = "editor";
  renderApp();
}

async function closeNow(): Promise<void> {
  const session = store.session;
  if (!session) return;
  await flushNow();
  // A journal-failed refusal must reach the person: the document stays open and shown.
  await docsApi.close(session.sessionId);
  forgetPictures();
  resetDocument();
}

export function closeDoc(): Promise<void> {
  return enqueue(async () => {
    await closeNow();
    store.rows = null;
    renderApp();
  }).then(() => undefined);
}

// ---- Keeping the engine in step with the page ----

async function flushNow(): Promise<void> {
  const session = store.session;
  if (flushTimer !== null) {
    clearTimeout(flushTimer);
    flushTimer = null;
  }
  syncFromDom();
  if (!session || !store.pendingSet) return;
  store.pendingSet = false;
  try {
    const change = await docsApi.set(session.sessionId, store.doc);
    store.state = change.state;
    watchJournal();
  } catch (err) {
    store.pendingSet = true;
    throw err;
  }
  hooks.chrome();
  hooks.outline();
}

/** The engine skipped a safety copy to avoid writing too often: ask for it once the gap has passed. */
function watchJournal(): void {
  const session = store.session;
  if (!session || !store.state?.journalBehind || journalTimer !== null) return;
  journalTimer = setTimeout(() => {
    journalTimer = null;
    void enqueue(async () => {
      if (store.session?.sessionId !== session.sessionId) return;
      await docsApi.checkpoint(session.sessionId);
      if (store.state) store.state = { ...store.state, journalBehind: false };
    });
  }, JOURNAL_RETRY_MS);
}

export function flush(): Promise<void> {
  return enqueue(flushNow).then(() => undefined);
}

export function scheduleFlush(): void {
  if (flushTimer !== null) clearTimeout(flushTimer);
  flushTimer = setTimeout(() => void flush(), FLUSH_DELAY_MS);
}

/** The person typed or formatted: note it, and save to the engine when typing pauses. */
export function edited(): void {
  store.domDirty = true;
  if (store.state && !store.state.dirty) store.state = { ...store.state, dirty: true };
  hooks.chrome();
  scheduleFlush();
}

/** Leaving the screen: send what is typed and write the crash journal. */
export function leaveDocs(): void {
  const session = store.session;
  if (!session || (!store.domDirty && !store.pendingSet)) return;
  void flush().then(() => docsApi.checkpoint(session.sessionId)).catch(() => undefined);
}

// Closing the window: send what is typed and write the journal before the window goes.
registerCloseFlusher(async () => {
  const session = store.session;
  if (!session) return;
  await flush();
  await docsApi.checkpoint(session.sessionId);
});

function adopt(change: DocChange): void {
  store.doc = change.document;
  store.state = change.state;
  watchJournal();
  store.pendingSet = false;
  store.domDirty = false;
  store.hitBlock = null;
  fillEditor();
  hooks.chrome();
  hooks.outline();
}

export function undo(): Promise<void> {
  return enqueue(async () => {
    const session = store.session;
    if (!session) return;
    await flushNow();
    if (!store.state?.canUndo) return;
    adopt(await docsApi.undo(session.sessionId));
    await refind();
  }).then(() => undefined);
}

export function redo(): Promise<void> {
  return enqueue(async () => {
    const session = store.session;
    if (!session) return;
    await flushNow();
    if (!store.state?.canRedo) return;
    adopt(await docsApi.redo(session.sessionId));
    await refind();
  }).then(() => undefined);
}

export function save(force = false): Promise<void> {
  if (!force && store.droppedMarks.length > 0 && !store.confirmedDroppedSave) {
    store.confirmDroppedSave = true;
    renderApp();
    return Promise.resolve();
  }
  store.confirmDroppedSave = false;
  return enqueue(async () => {
    const session = store.session;
    if (!session) return;
    await flushNow();
    store.skippedPictures = [];
    const saved = await docsApi.save(session.sessionId);
    if (store.droppedMarks.length > 0) store.confirmedDroppedSave = true;
    store.state = saved.state;
    store.rows = null;
    void refreshProjectData().catch(() => undefined);
    setNotice("green", t("docs.saved", { name: saved.file.name }));
  }).then(() => undefined);
}

export function exportWord(): Promise<void> {
  return enqueue(async () => {
    const session = store.session;
    if (!session) return;
    await flushNow();
    const report = await docsApi.exportWord(session.sessionId);
    store.skippedPictures = report.skippedPictures;
    store.rows = null;
    void refreshProjectData().catch(() => undefined);
    setNotice("green", t("docs.exported", { name: report.file.name }));
  }).then(() => undefined);
}

export function discard(): Promise<void> {
  return enqueue(async () => {
    const session = store.session;
    if (!session) return;
    store.confirmDiscard = false;
    store.confirmDroppedSave = false;
    store.confirmedDroppedSave = false;
    adopt(await docsApi.discardChanges(session.sessionId));
    renderApp();
  }).then(() => undefined);
}

export function printDoc(): Promise<void> {
  return flush().then(() => printScreen(store.session?.fileName));
}

export function importWord(fileId: string): Promise<void> {
  const project = state.activeProject;
  if (!project) return Promise.resolve();
  return enqueue(async () => {
    const report = await docsApi.importWord(project.id, fileId);
    store.importReport = { name: report.file.name, report };
    void refreshProjectData().catch(() => undefined);
    await loadRows();
  }).then(() => undefined);
}

// ---- Formatting ----

export function format(command: string, value?: string): void {
  restoreSelection();
  // execCommand is old, but it is the one way a page of editable text turns words bold or into a list.
  document.execCommand(command, false, value);
  edited();
  hooks.style();
}

export function applyLink(address: string): boolean {
  const url = address.trim();
  if (!isSafeLink(url)) {
    store.toolError = t("docs.linkBad");
    return false;
  }
  restoreSelection();
  const sel = window.getSelection();
  if (!sel || sel.isCollapsed) {
    store.toolError = t("docs.linkNeedText");
    return false;
  }
  document.execCommand("createLink", false, url);
  store.toolError = null;
  edited();
  return true;
}

function emptyParagraph(): Block {
  return { type: "paragraph", spans: [] };
}

/** Put whole blocks (a table, a picture, a page break) after the one holding the caret. */
async function insertNow(blocks: Block[]): Promise<void> {
  const root = store.editorEl;
  if (!root) return;
  syncFromDom();
  const at = Math.min(store.doc.blocks.length, currentBlock(root, store.selection) + 1);
  const next = [...store.doc.blocks];
  next.splice(at, 0, ...blocks);
  if (at + blocks.length >= next.length) next.push(emptyParagraph());
  store.doc = { blocks: next };
  store.pendingSet = true;
  store.tool = null;
  store.selection = {
    anchor: { block: at + blocks.length, offset: 0 },
    focus: { block: at + blocks.length, offset: 0 },
  };
  fillEditor();
  restoreSelection();
  await flushNow();
  renderApp();
}

export function insertBlocks(blocks: Block[]): Promise<void> {
  return enqueue(() => insertNow(blocks)).then(() => undefined);
}

export function insertTable(rows: number, cols: number): Promise<void> {
  const r = Math.max(1, Math.min(MAX_TABLE_ROWS, Math.floor(rows) || 1));
  const c = Math.max(1, Math.min(MAX_TABLE_COLS, Math.floor(cols) || 1));
  const cell = () => [] as { text: string }[];
  const table: Block = {
    type: "table",
    header: Array.from({ length: c }, cell),
    rows: Array.from({ length: r }, () => Array.from({ length: c }, cell)),
  };
  return insertBlocks([table]);
}

export function insertPageBreak(): Promise<void> {
  return insertBlocks([{ type: "pageBreak" }]);
}

export async function loadTableFiles(): Promise<void> {
  const project = state.activeProject;
  if (!project) return;
  try {
    store.tableFiles = await docsApi.tableFiles(project.id);
    if (store.tableFileId && !store.tableFiles.some((f) => f.id === store.tableFileId)) {
      store.tableFileId = null;
      store.tableSheet = null;
      store.tableInfo = null;
      store.tableColumns = [];
    }
  } catch (err) {
    store.tableFiles = [];
    showError(err);
  }
  renderApp();
}

export async function selectTableFile(fileId: string, sheet?: string): Promise<void> {
  const project = state.activeProject;
  if (!project) return;
  store.tableFileId = fileId;
  store.tableSheet = sheet ?? null;
  store.tableInfo = null;
  store.tableColumns = [];
  store.toolError = null;
  store.loadingTableInfo = true;
  renderApp();
  try {
    const info = await docsApi.tableInfo(project.id, fileId, sheet);
    if (store.tableFileId !== fileId) return;
    store.tableInfo = info;
    store.tableSheet = info.sheet;
    const count = Math.min(info.columns.length, info.maxColumns);
    store.tableColumns = Array.from({ length: count }, (_, i) => i);
  } catch (err) {
    if (store.tableFileId !== fileId) return;
    store.tableInfo = null;
    store.toolError = err instanceof Error ? err.message : t("docs.tableFileReadError");
  } finally {
    store.loadingTableInfo = false;
  }
  renderApp();
}

export function toggleTableColumn(index: number): void {
  const info = store.tableInfo;
  if (!info) return;
  const has = store.tableColumns.includes(index);
  if (has) {
    store.tableColumns = store.tableColumns.filter((c) => c !== index);
    store.toolError = null;
  } else if (store.tableColumns.length >= info.maxColumns) {
    store.toolError = t("docs.tableFileMaxColsError", { max: info.maxColumns });
  } else {
    store.tableColumns = [...store.tableColumns, index].sort((a, b) => a - b);
    store.toolError = null;
  }
  renderApp();
}

export function insertTableFromFile(): Promise<void> {
  const session = store.session;
  const fileId = store.tableFileId;
  const cols = [...store.tableColumns];
  if (!session || !fileId) {
    store.toolError = t("docs.tableFileChoose");
    renderApp();
    return Promise.resolve();
  }
  if (cols.length === 0) {
    store.toolError = t("docs.tableFileNeedCol");
    renderApp();
    return Promise.resolve();
  }
  const sheet = store.tableSheet;
  const fileName = store.tableFiles?.find((f) => f.id === fileId)?.name ?? "";
  return enqueue(async () => {
    await flushNow();
    const res = await docsApi.tableFromFile(session.sessionId, fileId, sheet, cols);
    store.toolError = null;
    await insertNow([res.block]);
    if (res.totalRows > res.keptRows) {
      setNotice(
        "green",
        t("docs.tableFileAddedTrimmed", { kept: res.keptRows, total: res.totalRows, name: fileName }),
      );
    } else {
      setNotice("green", t("docs.tableFileAdded", { name: fileName }));
    }
  }).then(() => undefined);
}

export async function loadPictures(): Promise<void> {
  const project = state.activeProject;
  if (!project) return;
  try {
    store.pictures = await docsApi.pictureFiles(project.id);
  } catch (err) {
    store.pictures = [];
    showError(err);
  }
  renderApp();
}

export function insertPicture(): Promise<void> {
  const session = store.session;
  const fileId = store.pictureId;
  if (!session || !fileId) {
    store.toolError = t("docs.pictureChoose");
    renderApp();
    return Promise.resolve();
  }
  return enqueue(async () => {
    const block = await docsApi.picture(session.sessionId, fileId, store.pictureAlt.trim());
    store.pictureId = null;
    store.pictureAlt = "";
    await insertNow([block]);
  }).then(() => undefined);
}

export type TableEditKind = "row" | "column" | "removeRow" | "removeColumn";
export type TableEditResult = "ok" | "needCell" | "lastRow" | "lastColumn";

function placeCaret(cell: Element | null | undefined): void {
  if (!cell) return;
  const sel = window.getSelection();
  if (!sel) return;
  const range = document.createRange();
  range.selectNodeContents(cell);
  range.collapse(true);
  sel.removeAllRanges();
  sel.addRange(range);
}

/** Add or remove a row or column in the table that holds the caret. */
export function editTable(kind: TableEditKind): TableEditResult {
  restoreSelection();
  const anchor = window.getSelection()?.anchorNode;
  const cell = (anchor instanceof Element ? anchor : anchor?.parentElement)?.closest("td,th");
  const row = cell?.parentElement;
  const table = row?.closest("table");
  if (!cell || !row || !table || !store.editorEl?.contains(table)) return "needCell";
  const make = (tag: string): HTMLElement => {
    const c = document.createElement(tag);
    c.appendChild(document.createElement("br"));
    return c;
  };
  const index = Array.from(row.children).indexOf(cell);
  if (kind === "row") {
    const fresh = document.createElement("tr");
    for (let i = 0; i < row.children.length; i++) fresh.appendChild(make("td"));
    row.after(fresh);
  } else if (kind === "column") {
    for (const tr of Array.from(table.querySelectorAll("tr"))) {
      tr.children[index]?.after(make(tr.children[index]?.tagName === "TH" ? "th" : "td"));
    }
  } else if (kind === "removeRow") {
    const rows = Array.from(table.querySelectorAll("tr"));
    if (rows.length <= 1) return "lastRow";
    const rowIdx = rows.indexOf(row as HTMLTableRowElement);
    const targetRow = rows[rowIdx - 1] ?? rows[rowIdx + 1];
    row.remove();
    // If the header row was removed, promote the new first row's cells to header cells.
    if (rowIdx === 0 && targetRow) {
      for (const td of Array.from(targetRow.children)) {
        if (td.tagName === "TH") continue;
        const th = document.createElement("th");
        while (td.firstChild) th.appendChild(td.firstChild);
        td.replaceWith(th);
      }
    }
    placeCaret(targetRow?.children[Math.min(index, (targetRow?.children.length ?? 1) - 1)]);
  } else {
    if (row.children.length <= 1) return "lastColumn";
    for (const tr of Array.from(table.querySelectorAll("tr"))) {
      tr.children[index]?.remove();
    }
    placeCaret(row.children[Math.min(index, row.children.length - 1)]);
  }
  edited();
  return "ok";
}

// ---- Find and replace ----

function findOptions(): FindOptions {
  return { matchCase: store.find.matchCase, wholeWord: store.find.wholeWord };
}

async function refind(): Promise<void> {
  const f = store.find;
  const session = store.session;
  if (!session || f.query === "") {
    f.matches = [];
    f.searched = null;
    f.selected = -1;
    hooks.results();
    return;
  }
  const matches = await docsApi.find(session.sessionId, f.query, findOptions());
  f.matches = matches;
  f.searched = f.query;
  f.selected = matches.length === 0 ? -1 : Math.min(Math.max(f.selected, 0), matches.length - 1);
  hooks.results();
}

export function runFind(): Promise<void> {
  if (findTimer !== null) clearTimeout(findTimer);
  findTimer = null;
  store.find.message = null;
  return enqueue(async () => {
    await flushNow();
    await refind();
  }).then(() => undefined);
}

export function scheduleFind(): void {
  if (findTimer !== null) clearTimeout(findTimer);
  findTimer = setTimeout(() => void runFind(), FIND_DELAY_MS);
}

export function selectMatch(index: number, reveal = true): void {
  const f = store.find;
  if (f.matches.length === 0) return;
  f.selected = (index + f.matches.length) % f.matches.length;
  hooks.results();
  if (reveal) goToPage(pageIndexOf(store.doc, f.matches[f.selected].block), false);
}

function replaced(count: number, change: DocChange): void {
  adopt(change);
  store.find.message = t("docs.replacedCount", undefined, count);
}

export function replaceOne(): Promise<void> {
  return enqueue(async () => {
    const f = store.find;
    const session = store.session;
    if (!session || f.selected < 0 || f.searched !== f.query) return;
    const typed = store.domDirty || store.pendingSet;
    await flushNow();
    if (typed) {
      // Match numbers from before the typing may point at another word now.
      await refind();
      f.message = t("docs.replaceStale");
      return;
    }
    const result = await docsApi.replaceOne(
      session.sessionId,
      f.query,
      f.replace,
      findOptions(),
      f.matches[f.selected].ordinal,
    );
    replaced(result.replaced, result.change);
    await refind();
  }).then(() => undefined);
}

export function replaceAll(): Promise<void> {
  return enqueue(async () => {
    const f = store.find;
    const session = store.session;
    if (!session || f.query === "") return;
    await flushNow();
    const result = await docsApi.replaceAll(session.sessionId, f.query, f.replace, findOptions());
    replaced(result.replaced, result.change);
    await refind();
  }).then(() => undefined);
}

export function goToOutline(engineBlock: number): void {
  syncFromDom();
  goToPage(pageIndexOf(store.doc, engineBlock), true);
}
