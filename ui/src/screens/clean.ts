import { api } from "../api.js";
import { badge, button, el, icon } from "../dom.js";
import { formatBytes, t } from "../i18n.js";
import type { VirtualGridHandle } from "../grid.js";
import {
  applyCleanState,
  clearSuccessNotice,
  openCleanFile,
  pickAndOpenProject,
  refreshCleanProfile,
  refreshProjectData,
  renderApp,
  setNotice,
  showError,
  state,
} from "../state.js";
import type { CleanSession, CleanTab } from "../types.js";
import {
  CELL_FIX_INPUT_FOCUS_KEY,
  clearActiveCellFix,
  renderCleanFix,
  seedDraftFromStep,
} from "./clean-fix.js";
import { forgetSavedCopy, rememberSavedCopy, renderSavedCopyBar } from "./clean-open.js";
import { renderCleanProfile } from "./clean-profile.js";
import { renderCleanReuse } from "./clean-reuse.js";

let activeGrid: VirtualGridHandle | null = null;
let saving = false;
let pendingView: { focus: string | null; scroll: number } | null = null;
// Whether each note about the file is open, so a redraw does not close it.
const notesOpen = new Map<string, boolean>();

/** The app redraws the whole screen, so note which control had focus and how far the page was scrolled. */
function rememberView(): void {
  const active = document.activeElement;
  const body = document.querySelector(".page-body");
  pendingView = {
    focus: active instanceof HTMLElement ? (active.dataset.focus ?? null) : null,
    scroll: body ? body.scrollTop : 0,
  };
}

function requestCleanFocus(key: string): void {
  const body = document.querySelector(".page-body");
  pendingView = {
    focus: key,
    scroll: body ? body.scrollTop : 0,
  };
}

function restoreView(): void {
  const view = pendingView;
  pendingView = null;
  if (!view) return;
  setTimeout(() => {
    const body = document.querySelector(".page-body");
    if (body) body.scrollTop = view.scroll;
    if (view.focus) {
      const target = document.querySelector<HTMLElement>(`[data-focus="${view.focus}"]`);
      target?.focus({ preventScroll: true });
      if (target instanceof HTMLInputElement && view.focus === CELL_FIX_INPUT_FOCUS_KEY) {
        target.select();
      }
    }
  }, 0);
}

function focusKey<T extends HTMLElement>(node: T, key: string): T {
  node.dataset.focus = key;
  return node;
}

export function destroyActiveCleanGrid(): void {
  if (activeGrid) {
    activeGrid.destroy();
    activeGrid = null;
  }
}

export async function runCleanUndo(): Promise<void> {
  if (!state.cleanSession?.state.canUndo) return;
  rememberView();
  try {
    const { sessionId } = state.cleanSession;
    applyCleanState(sessionId, await api.cleanUndo(sessionId));
    clearActiveCellFix();
    state.cleanPreviewStep = null;
    await Promise.all([refreshCleanProfile(), refreshProjectData()]);
    renderApp();
  } catch (err) {
    showError(err);
  }
}

export async function runCleanRedo(): Promise<void> {
  if (!state.cleanSession?.state.canRedo) return;
  rememberView();
  try {
    const { sessionId } = state.cleanSession;
    applyCleanState(sessionId, await api.cleanRedo(sessionId));
    clearActiveCellFix();
    state.cleanPreviewStep = null;
    await Promise.all([refreshCleanProfile(), refreshProjectData()]);
    renderApp();
  } catch (err) {
    showError(err);
  }
}

export async function runCleanSave(format?: "csv" | "xlsx"): Promise<void> {
  if (!state.cleanSession || saving) return;
  saving = true;
  rememberView();
  try {
    const saved = await api.cleanSave(state.cleanSession.sessionId, format);
    rememberSavedCopy(state.cleanSession.sessionId, saved);
    await refreshProjectData();
    // A note stays until dismissed, because it says what the copy does not hold.
    if (saved.note) {
      setNotice("amber", t("clean.savedFileNote", { name: saved.name, note: saved.note }));
    } else {
      setNotice("green", t("clean.savedFile", { name: saved.name }));
    }
  } catch (err) {
    showError(err);
  } finally {
    saving = false;
  }
}

function renderFilePicker(): { header: HTMLElement; body: HTMLElement } {
  const header = el("div", "topbar");
  const headText = el("div", "topbar-text");
  headText.append(
    el("h1", "topbar-title", t("clean.title")),
    el("div", "topbar-sub", t("clean.subtitleEmpty")),
  );
  header.appendChild(headText);

  const body = el("div", "page-body");
  const card = el("div", "card");
  card.appendChild(el("h2", "card-title", t("clean.pickHeading")));

  if (!state.activeProject) {
    card.appendChild(el("p", "muted", t("clean.pickNoProject")));
    const row = el("div", "mt-sm");
    row.appendChild(
      button(t("home.openFolder"), "primary", () => {
        void pickAndOpenProject();
      }, "folder"),
    );
    card.appendChild(row);
    body.appendChild(card);
    return { header, body };
  }

  const csvs = state.files.filter((f) => f.kind === "csv" || f.kind === "xlsx");
  if (csvs.length === 0) {
    card.appendChild(el("p", "muted", t("clean.pickEmpty")));
    body.appendChild(card);
    return { header, body };
  }

  for (const file of csvs) {
    const row = el("div", "lv row-between");
    const left = el("div", "row-gap-sm");
    left.append(
      icon("clean", "ic-sm"),
      el("strong", "", file.name),
      badge(file.kind === "xlsx" ? t("files.typeExcel") : t("files.typeCsv"), "green"),
      badge(formatBytes(file.sizeBytes), "grey"),
    );
    row.append(
      left,
      button(t("files.openInClean"), "primary", () => {
        void openCleanFile(file.id);
      }),
    );
    card.appendChild(row);
  }

  body.appendChild(card);
  return { header, body };
}

function renderTabs(): HTMLElement {
  const tabs = el("div", "clean-tabs");
  tabs.setAttribute("role", "tablist");
  const items: [CleanTab, string][] = [
    ["profile", "clean.tabProfile"],
    ["fix", "clean.tabFix"],
    ["reuse", "clean.tabReuse"],
  ];
  for (const [tabId, key] of items) {
    const active = state.cleanTab === tabId;
    const btn = el("button", active ? "tab-btn active" : "tab-btn", t(key));
    btn.type = "button";
    btn.setAttribute("role", "tab");
    btn.setAttribute("aria-selected", String(active));
    focusKey(btn, `tab-${tabId}`);
    btn.addEventListener("click", () => {
      clearSuccessNotice();
      rememberView();
      state.cleanTab = tabId;
      renderApp();
    });
    tabs.appendChild(btn);
  }
  return tabs;
}

function renderNoteList(session: CleanSession, key: string, headingKey: string, items: string[], tone: string): HTMLElement {
  const details = el("details", `note ${tone} clean-about`);
  const openKey = `${session.sessionId}:${key}`;
  details.open = notesOpen.get(openKey) ?? true;
  details.addEventListener("toggle", () => notesOpen.set(openKey, details.open));
  details.appendChild(el("summary", "", t(headingKey, { count: items.length })));
  const list = el("ul");
  for (const item of items) list.appendChild(el("li", "", item));
  details.appendChild(list);
  return details;
}

async function changeSheet(session: CleanSession, sheet: string): Promise<void> {
  if (sheet === session.sheet || state.cleanFileId === null) return;
  await openCleanFile(state.cleanFileId, sheet);
}

function renderSheetBar(session: CleanSession): HTMLElement {
  const bar = el("div", "clean-sheetbar");
  const label = el("label", "field-label", t("clean.sheetLabel"));
  label.htmlFor = "clean-sheet";
  const sel = el("select", "inp");
  sel.id = "clean-sheet";
  focusKey(sel, "sheet");
  for (const name of session.sheets) {
    const opt = el("option", "", name);
    opt.value = name;
    sel.appendChild(opt);
  }
  sel.value = session.sheet ?? session.sheets[0];
  const status = el("span", "muted");
  status.setAttribute("role", "status");
  sel.addEventListener("change", () => {
    status.textContent = t("clean.sheetOpening", { sheet: sel.value });
    rememberView();
    const chosen = sel.value;
    sel.disabled = true;
    void changeSheet(session, chosen).finally(() => {
      sel.disabled = false;
      status.textContent = "";
    });
  });
  bar.append(label, sel, status);
  if (session.sheets.length > 1) bar.appendChild(el("span", "muted", t("clean.sheetHint")));
  return bar;
}

/** The sheet picker, what a cleaned copy will not keep and how the file was read. */
function renderFileNotes(session: CleanSession): HTMLElement | null {
  const parts: HTMLElement[] = [];
  if (session.format === "xlsx" && session.sheets.length > 0) parts.push(renderSheetBar(session));
  if (session.notKept.length > 0) {
    parts.push(renderNoteList(session, "notKept", "clean.notKeptHeading", session.notKept, "note-amber"));
  }
  if (session.notices.length > 0) {
    parts.push(renderNoteList(session, "notices", "clean.noticesHeading", session.notices, "note-neutral"));
  }
  if (parts.length === 0) return null;
  const wrap = el("div", "stack-sm");
  wrap.append(...parts);
  return wrap;
}

export function renderCleanScreen(): { header: HTMLElement; body: HTMLElement } {
  destroyActiveCleanGrid();
  const session = state.cleanSession;
  if (!session) {
    return renderFilePicker();
  }

  const header = el("div", "topbar");
  const headText = el("div", "topbar-text");
  const counts = {
    rows: t("rows.count", undefined, session.state.rowCount),
    cols: t("cols.count", undefined, session.state.columns.length),
    steps: t("steps.count", undefined, session.state.steps.length),
  };
  const sub =
    session.sheet === null
      ? t("clean.subtitleSession", counts)
      : t("clean.subtitleSheet", { ...counts, sheet: session.sheet });
  headText.append(el("h1", "topbar-title", session.fileName), el("div", "topbar-sub", sub));

  const actions = el("div", "topbar-actions");
  const undoBtn = focusKey(button(t("clean.undo"), "ghost", () => void runCleanUndo(), "undo"), "undo");
  undoBtn.disabled = !session.state.canUndo;
  const redoBtn = focusKey(button(t("clean.redo"), "ghost", () => void runCleanRedo(), "redo"), "redo");
  redoBtn.disabled = !session.state.canRedo;
  const switchBtn = button(t("clean.closeFile"), "outline", async () => {
    clearSuccessNotice();
    clearActiveCellFix();
    forgetSavedCopy();
    await api.cleanClose(session.sessionId).catch(() => undefined);
    state.cleanFileId = null;
    state.cleanSession = null;
    state.cleanProfile = null;
    state.cleanSpellingSuggestions = [];
    state.cleanPreviewStep = null;
    state.cleanReuseResult = null;
    renderApp();
  });
  const saveBtn = focusKey(button(t("clean.saveNew"), "primary", () => void runCleanSave(), "save"), "save");
  actions.append(undoBtn, redoBtn, switchBtn);
  if (session.format === "xlsx") {
    actions.appendChild(button(t("clean.saveAsCsv"), "outline", () => void runCleanSave("csv")));
  }
  actions.appendChild(saveBtn);
  header.append(headText, actions);

  const body = el("div", "page-body");
  body.appendChild(renderTabs());
  const savedBar = renderSavedCopyBar(session.sessionId, renderApp);
  if (savedBar) body.appendChild(savedBar);
  const about = renderFileNotes(session);
  if (about) body.appendChild(about);
  const blocked = session.state.blocked;
  if (blocked) {
    saveBtn.disabled = true;
    body.appendChild(el("div", "note note-amber", blocked.message));
  }

  const onGridMount = (grid: VirtualGridHandle): void => {
    activeGrid = grid;
  };

  if (state.cleanTab === "profile") {
    body.appendChild(renderCleanProfile(onGridMount, seedDraftFromStep, requestCleanFocus));
  } else if (state.cleanTab === "fix") {
    body.appendChild(renderCleanFix(onGridMount, () => void runCleanSave(), requestCleanFocus));
  } else {
    body.appendChild(renderCleanReuse(() => void runCleanSave()));
  }

  restoreView();
  return { header, body };
}
