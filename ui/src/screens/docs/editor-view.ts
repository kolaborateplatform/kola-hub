// The editing screen: top bar, formatting row, the page, and the side panel.

import { button, el } from "../../dom.js";
import { formatBytes, t } from "../../i18n.js";
import { renderApp, setNotice } from "../../state.js";
import type { ScreenParts } from "../types.js";
import {
  applyLink,
  closeDoc,
  discard,
  edited,
  editTable,
  exportWord,
  format,
  hooks,
  insertPageBreak,
  insertPicture,
  insertTable,
  insertTableFromFile,
  loadPictures,
  loadTableFiles,
  printDoc,
  redo,
  save,
  selectTableFile,
  type TableEditKind,
  toggleTableColumn,
  undo,
} from "./actions.js";
import { fillEditor } from "./page.js";
import { readSelection } from "./model.js";
import { renderSide } from "./side-view.js";
import { store, type Tool } from "./store.js";
import { windowedList } from "./windowed.js";

const STYLE_LEVELS = [1, 2, 3, 4];
const PICTURE_ROW = 32;

interface Chrome {
  sub: HTMLElement | null;
  undo: HTMLButtonElement | null;
  redo: HTMLButtonElement | null;
  style: HTMLSelectElement | null;
  tableTools: HTMLElement | null;
  bold: HTMLButtonElement | null;
  italic: HTMLButtonElement | null;
}

const chrome: Chrome = { sub: null, undo: null, redo: null, style: null, tableTools: null, bold: null, italic: null };

function subtitle(): string {
  const s = store.state;
  if (!s) return "";
  const state = s.recovered
    ? t("docs.stateRecovered")
    : s.dirty
      ? t("docs.stateDirty")
      : t("docs.stateSaved");
  return t("docs.subtitleSession", { words: t("docs.words", undefined, s.wordCount), state });
}

function paintChrome(): void {
  if (chrome.sub) chrome.sub.textContent = subtitle();
  if (chrome.undo) chrome.undo.disabled = !store.state?.canUndo;
  if (chrome.redo) chrome.redo.disabled = !store.state?.canRedo;
}

function paintStyle(): void {
  const root = store.editorEl;
  const sel = store.selection;
  if (chrome.style && root && sel) {
    const node = root.childNodes[sel.focus.block];
    const tag = node instanceof HTMLElement ? node.tagName.toLowerCase() : "p";
    chrome.style.value = /^h[1-4]$/.test(tag) ? tag : "p";
    if (chrome.tableTools) chrome.tableTools.hidden = tag !== "table";
  }
  for (const [btn, cmd] of [
    [chrome.bold, "bold"],
    [chrome.italic, "italic"],
  ] as const) {
    if (!btn) continue;
    let on = false;
    try {
      on = !!sel && document.queryCommandState(cmd);
    } catch {
      on = false;
    }
    btn.setAttribute("aria-pressed", String(on));
  }
}

/** The page tracks the caret for the formatting row and for redraws. Installed once. */
export function trackSelection(): void {
  document.addEventListener("selectionchange", () => {
    const root = store.editorEl;
    if (!root?.isConnected) return;
    const sel = readSelection(root);
    if (!sel) return;
    store.selection = sel;
    paintStyle();
  });
}

function toolButton(label: string, run: () => void, extra = ""): HTMLButtonElement {
  const b = el("button", `docs-tb ${extra}`.trim(), label);
  b.type = "button";
  b.addEventListener("mousedown", (ev) => ev.preventDefault());
  b.addEventListener("click", run);
  return b;
}

function openTool(tool: Exclude<Tool, null>): void {
  store.tool = store.tool === tool ? null : tool;
  store.toolError = null;
  store.focusKey =
    store.tool === "link"
      ? "link-url"
      : store.tool === "table"
        ? "table-rows"
        : store.tool === "picture"
          ? "pic-alt"
          : "editor";
  if (store.tool === "picture") {
    void loadPictures();
    return;
  }
  if (store.tool === "tableFile") {
    void loadTableFiles();
    return;
  }
  renderApp();
}

function closeTool(): void {
  store.tool = null;
  store.toolError = null;
  store.focusKey = "editor";
  renderApp();
}

function numberField(label: string, value: number, key: string, max: number, set: (n: number) => void): HTMLElement {
  const wrap = el("div");
  const lab = el("label", "field-label", label);
  const input = el("input", "inp inp-xs");
  input.type = "number";
  input.min = "1";
  input.max = String(max);
  input.value = String(value);
  input.id = `docs-${key}`;
  input.dataset.fk = key;
  lab.htmlFor = input.id;
  input.addEventListener("input", () => set(Number(input.value)));
  wrap.append(lab, input);
  return wrap;
}

function toolRow(): HTMLElement | null {
  if (!store.tool) return null;
  const row = el("div", "docs-tool");
  const fields = el("div", "docs-tool-fields");
  if (store.tool === "link") {
    const wrap = el("div", "grow");
    const lab = el("label", "field-label", t("docs.linkAddress"));
    const input = el("input", "inp");
    input.type = "text";
    input.id = "docs-link-url";
    input.dataset.fk = "link-url";
    input.value = store.linkUrl;
    input.placeholder = "https://";
    lab.htmlFor = input.id;
    const apply = (): void => {
      store.linkUrl = input.value;
      if (applyLink(input.value)) {
        store.linkUrl = "";
        closeTool();
      } else renderApp();
    };
    input.addEventListener("input", () => {
      store.linkUrl = input.value;
    });
    input.addEventListener("keydown", (ev) => {
      if (ev.key === "Enter") apply();
      if (ev.key === "Escape") closeTool();
    });
    wrap.append(lab, input);
    fields.append(wrap, button(t("docs.linkApply"), "primary", apply));
  } else if (store.tool === "table") {
    const insert = (): void => void insertTable(store.tableRows, store.tableCols);
    fields.append(
      numberField(t("docs.tableRows"), store.tableRows, "table-rows", 50, (n) => (store.tableRows = n)),
      numberField(t("docs.tableColumns"), store.tableCols, "table-cols", 12, (n) => (store.tableCols = n)),
      button(t("docs.tableInsert"), "primary", insert),
    );
  } else if (store.tool === "tableFile") {
    fields.append(tableFileChooser());
  } else {
    fields.append(pictureChooser());
  }
  fields.appendChild(button(t("docs.toolCancel"), "ghost", closeTool));
  row.appendChild(fields);
  if (store.tool === "link") row.appendChild(el("p", "muted", t("docs.linkNote")));
  if (store.toolError) {
    const err = el("p", "docs-tool-error", store.toolError);
    err.setAttribute("role", "alert");
    row.appendChild(err);
  }
  return row;
}

function tableFileChooser(): HTMLElement {
  const wrap = el("div", "docs-table-file");
  wrap.appendChild(el("div", "field-label", t("docs.tableFileHeading")));
  if (store.tableFiles === null) {
    wrap.appendChild(el("p", "muted", t("docs.tableFileLoading")));
    return wrap;
  }
  if (store.tableFiles.length === 0) {
    wrap.appendChild(el("p", "muted", t("docs.tableFileNone")));
    return wrap;
  }
  const list = windowedList(
    "table-files",
    store.tableFiles,
    PICTURE_ROW,
    (file) => {
      const chosen = store.tableFileId === file.id;
      const b = el("button", chosen ? "docs-pic-row selected" : "docs-pic-row");
      b.type = "button";
      b.setAttribute("aria-pressed", String(chosen));
      b.textContent = `${file.name} (${formatBytes(file.sizeBytes)})`;
      b.addEventListener("click", () => void selectTableFile(file.id));
      return b;
    },
    "docs-pic-list",
  );
  wrap.appendChild(list.host);

  if (store.loadingTableInfo) {
    wrap.appendChild(el("p", "muted", t("docs.tableFileReading")));
    return wrap;
  }
  const info = store.tableInfo;
  if (!info || !store.tableFileId) return wrap;

  if (info.sheets.length > 0) {
    const sheetLab = el("label", "field-label mt-sm", t("docs.tableFileSheet"));
    const select = el("select", "inp inp-sm");
    select.id = "docs-table-sheet";
    sheetLab.htmlFor = select.id;
    for (const name of info.sheets) {
      const opt = el("option", "", name);
      opt.value = name;
      opt.selected = name === info.sheet;
      select.appendChild(opt);
    }
    const fid = store.tableFileId;
    select.addEventListener("change", () => void selectTableFile(fid, select.value));
    wrap.append(sheetLab, select);
  }

  if (info.columns.length === 0) {
    wrap.appendChild(el("p", "muted", t("docs.tableFileEmpty")));
    return wrap;
  }

  wrap.appendChild(
    el("div", "field-label mt-sm", t("docs.tableFileColumns", { chosen: store.tableColumns.length, max: info.maxColumns })),
  );
  const cols = el("div", "docs-col-picks");
  const atLimit = store.tableColumns.length >= info.maxColumns;
  info.columns.forEach((name, idx) => {
    const checked = store.tableColumns.includes(idx);
    const label = el("label", "docs-col-pick");
    const box = el("input");
    box.type = "checkbox";
    box.checked = checked;
    box.disabled = !checked && atLimit;
    box.addEventListener("change", () => toggleTableColumn(idx));
    label.append(box, el("span", "", name || t("docs.tableFileUnnamedCol", { n: idx + 1 })));
    cols.appendChild(label);
  });
  wrap.appendChild(cols);

  if (info.columns.length > info.maxColumns) {
    wrap.appendChild(
      el("p", "muted", t("docs.tableFileTooManyCols", { count: info.columns.length, max: info.maxColumns })),
    );
  }
  if (info.rowCount > info.maxRows) {
    wrap.appendChild(
      el("p", "muted", t("docs.tableFileTooManyRows", { count: info.rowCount, max: info.maxRows })),
    );
  }
  wrap.appendChild(el("p", "muted", t("docs.tableFileCopyNote")));
  wrap.appendChild(button(t("docs.tableFileInsert"), "primary", () => void insertTableFromFile()));
  return wrap;
}

function pictureChooser(): HTMLElement {
  const wrap = el("div", "docs-pictures");
  wrap.appendChild(el("div", "field-label", t("docs.pictureHeading")));
  const files = store.pictures ?? [];
  if (files.length === 0) {
    wrap.appendChild(el("p", "muted", t("docs.pictureNone")));
    return wrap;
  }
  const list = windowedList(
    "pictures",
    files,
    PICTURE_ROW,
    (file) => {
      const chosen = store.pictureId === file.id;
      const b = el("button", chosen ? "docs-pic-row selected" : "docs-pic-row");
      b.type = "button";
      b.setAttribute("aria-pressed", String(chosen));
      b.textContent = `${file.name} (${formatBytes(file.sizeBytes)})`;
      b.addEventListener("click", () => {
        store.pictureId = file.id;
        store.focusKey = "pic-alt";
        renderApp();
      });
      return b;
    },
    "docs-pic-list",
  );
  const alt = el("input", "inp");
  alt.type = "text";
  alt.id = "docs-pic-alt";
  alt.value = store.pictureAlt;
  alt.dataset.fk = "pic-alt";
  alt.addEventListener("input", () => {
    store.pictureAlt = alt.value;
  });
  alt.addEventListener("keydown", (ev) => {
    if (ev.key === "Enter") void insertPicture();
  });
  const lab = el("label", "field-label mt-sm", t("docs.pictureAlt"));
  lab.htmlFor = alt.id;
  wrap.append(list.host, lab, alt, button(t("docs.pictureInsert"), "primary", () => void insertPicture()));
  return wrap;
}

function formatRow(): HTMLElement {
  const bar = el("div", "docs-toolbar");
  bar.setAttribute("role", "toolbar");
  bar.setAttribute("aria-label", t("docs.toolbarLabel"));

  const select = el("select", "inp inp-sm docs-style");
  select.setAttribute("aria-label", t("docs.style"));
  select.dataset.fk = "style";
  select.appendChild(Object.assign(el("option", "", t("docs.styleText")), { value: "p" }));
  for (const level of STYLE_LEVELS) {
    select.appendChild(Object.assign(el("option", "", t("docs.styleHeading", { level })), { value: `h${level}` }));
  }
  select.addEventListener("change", () => {
    format("formatBlock", select.value);
    paintStyle();
  });
  chrome.style = select;

  chrome.bold = toolButton(t("docs.bold"), () => format("bold"), "docs-tb-bold");
  chrome.italic = toolButton(t("docs.italic"), () => format("italic"), "docs-tb-italic");
  chrome.bold.setAttribute("aria-pressed", "false");
  chrome.italic.setAttribute("aria-pressed", "false");

  const tableTools = el("div", "docs-group");
  tableTools.hidden = true;
  tableTools.append(
    toolButton(t("docs.tableAddRow"), () => void editOrWarn("row")),
    toolButton(t("docs.tableRemoveRow"), () => void editOrWarn("removeRow")),
    toolButton(t("docs.tableAddColumn"), () => void editOrWarn("column")),
    toolButton(t("docs.tableRemoveColumn"), () => void editOrWarn("removeColumn")),
  );
  chrome.tableTools = tableTools;

  const spacer = el("span", "grow");
  bar.append(
    select,
    chrome.bold,
    chrome.italic,
    toolButton(t("docs.link"), () => openTool("link"), store.tool === "link" ? "active" : ""),
    toolButton(t("docs.unlink"), () => format("unlink")),
    toolButton(t("docs.bullets"), () => format("insertUnorderedList")),
    toolButton(t("docs.numbers"), () => format("insertOrderedList")),
    toolButton(t("docs.table"), () => openTool("table"), store.tool === "table" ? "active" : ""),
    toolButton(t("docs.tableFromFile"), () => openTool("tableFile"), store.tool === "tableFile" ? "active" : ""),
    toolButton(t("docs.picture"), () => openTool("picture"), store.tool === "picture" ? "active" : ""),
    toolButton(t("docs.pageBreak"), () => void insertPageBreak()),
    tableTools,
    spacer,
    toolButton(t("docs.exportWord"), () => void exportWord()),
    toolButton(t("docs.print"), () => void printDoc()),
    toolButton(t("docs.discard"), () => {
      store.confirmDiscard = true;
      renderApp();
    }),
  );
  return bar;
}

function editOrWarn(kind: TableEditKind): void {
  const result = editTable(kind);
  if (result === "needCell") {
    store.toolError = t("docs.tableNeedCell");
    store.tool = "table";
    renderApp();
  } else if (result === "lastRow") {
    setNotice("amber", t("docs.tableLastRow"));
  } else if (result === "lastColumn") {
    setNotice("amber", t("docs.tableLastColumn"));
  }
}

function droppedSummary(): string {
  return store.droppedMarks
    .map((item) => t(`docs.dropped.${item.kind}`, undefined, item.count))
    .join(", ");
}

function pastePlain(text: string): void {
  const lines = text.replace(/\r\n?/g, "\n").split("\n");
  lines.forEach((line, i) => {
    if (i > 0) document.execCommand("insertParagraph");
    if (line !== "") document.execCommand("insertText", false, line);
  });
}

function wirePage(page: HTMLElement): void {
  page.addEventListener("input", () => edited());
  page.addEventListener("beforeinput", (ev) => {
    const kind = (ev as InputEvent).inputType;
    if (kind === "historyUndo") {
      ev.preventDefault();
      void undo();
    } else if (kind === "historyRedo") {
      ev.preventDefault();
      void redo();
    } else if (kind === "insertFromDrop") {
      ev.preventDefault();
    }
  });
  // Pasted words go in as plain text only. Nothing from the clipboard is read as HTML.
  page.addEventListener("paste", (ev) => {
    ev.preventDefault();
    pastePlain(ev.clipboardData?.getData("text/plain") ?? "");
  });
  page.addEventListener("dragover", (ev) => ev.preventDefault());
  page.addEventListener("drop", (ev) => ev.preventDefault());
  page.addEventListener("click", (ev) => {
    if (ev.target instanceof Element && ev.target.closest("a")) ev.preventDefault();
  });
  page.addEventListener("keydown", (ev) => {
    const target = ev.target instanceof Element ? ev.target : null;
    if (ev.key === "Enter" && target?.closest("td,th,figcaption")) {
      ev.preventDefault();
      return;
    }
    if (!(ev.ctrlKey || ev.metaKey)) return;
    const key = ev.key.toLowerCase();
    if (key === "z" && !ev.shiftKey) void undo();
    else if (key === "y" || (key === "z" && ev.shiftKey)) void redo();
    else if (key === "s") void save();
    else if (key === "f") {
      store.sideTab = "find";
      store.focusKey = "find-q";
      renderApp();
    } else if (key === "p") void printDoc();
    else return;
    ev.preventDefault();
  });
}

export function renderEditor(): ScreenParts {
  const session = store.session;
  const header = el("div", "topbar");
  const text = el("div", "topbar-text");
  chrome.sub = el("div", "topbar-sub");
  text.append(el("h1", "topbar-title", session?.fileName ?? ""), chrome.sub);
  const actions = el("div", "topbar-actions");
  chrome.undo = button(t("docs.undo"), "ghost", () => void undo(), "undo");
  chrome.redo = button(t("docs.redo"), "ghost", () => void redo(), "redo");
  const close = button(t("docs.close"), "outline", () => void closeDoc());
  close.title = t("docs.closeNote");
  actions.append(chrome.undo, chrome.redo, close, button(t("docs.save"), "primary", () => void save(), "save"));
  header.append(text, actions);
  paintChrome();

  const body = el("div", "page-body docs-body");
  if (store.state?.recovered) body.appendChild(el("div", "note note-amber", t("docs.recoveredNote")));
  if (store.recoveryKeptAside) {
    const kept = el("div", "note note-amber row-between");
    kept.setAttribute("role", "status");
    kept.append(
      el("span", "", t("recovery.keptAside")),
      button(t("common.dismiss"), "ghost", () => {
        store.recoveryKeptAside = false;
        renderApp();
      }),
    );
    body.appendChild(kept);
  }
  if (store.droppedMarks.length > 0 && !store.dismissedDroppedNote) {
    const dropped = el("div", "note note-amber row-between");
    dropped.setAttribute("role", "status");
    dropped.append(
      el("span", "", t("docs.droppedNote", { items: droppedSummary() })),
      button(t("common.dismiss"), "ghost", () => {
        store.dismissedDroppedNote = true;
        renderApp();
      }),
    );
    body.appendChild(dropped);
  }
  if (store.confirmDroppedSave) {
    const ask = el("div", "note note-amber docs-confirm");
    ask.setAttribute("role", "alert");
    ask.append(
      el("span", "", t("docs.droppedSaveAsk", { items: droppedSummary() })),
      button(t("docs.droppedSaveYes"), "primary", () => void save(true)),
      button(t("docs.droppedSaveNo"), "outline", () => {
        store.confirmDroppedSave = false;
        store.focusKey = "editor";
        renderApp();
      }),
    );
    body.appendChild(ask);
  }
  if (store.skippedPictures.length > 0) {
    body.appendChild(
      el("div", "note note-amber", t("docs.skippedPictures", undefined, store.skippedPictures.length)),
    );
  }
  if (store.confirmDiscard) {
    const ask = el("div", "note note-amber docs-confirm");
    ask.setAttribute("role", "alert");
    ask.append(
      el("span", "", t("docs.discardAsk")),
      button(t("docs.discardYes"), "outline", () => void discard()),
      button(t("docs.discardNo"), "primary", () => {
        store.confirmDiscard = false;
        store.focusKey = "editor";
        renderApp();
      }),
    );
    body.appendChild(ask);
  }
  body.appendChild(formatRow());
  const tool = toolRow();
  if (tool) body.appendChild(tool);

  const layout = el("div", "docs-layout");
  const scroller = el("div", "docs-scroll");
  const page = el("div", "docs-page");
  page.contentEditable = "true";
  page.spellcheck = true;
  page.setAttribute("role", "textbox");
  page.setAttribute("aria-multiline", "true");
  page.setAttribute("aria-label", t("docs.editorLabel"));
  page.dataset.fk = "editor";
  page.addEventListener("focusin", () => {
    store.focusKey = "editor";
  });
  store.editorEl = page;
  fillEditor();
  wirePage(page);
  scroller.addEventListener("scroll", () => {
    store.scrollTop = scroller.scrollTop;
  });
  scroller.appendChild(page);
  layout.append(scroller, renderSide());
  body.appendChild(layout);

  hooks.chrome = paintChrome;
  hooks.style = paintStyle;
  queueMicrotask(() => {
    scroller.scrollTop = store.scrollTop;
    paintStyle();
  });
  return { header, body };
}
