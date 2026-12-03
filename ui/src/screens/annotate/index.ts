import { button, el } from "../../dom.js";
import { formatNumber, t } from "../../i18n.js";
import { isPaletteOpen, type PaletteCommand } from "../../palette.js";
import { shortcutHint } from "../../shortcuts.js";
import { navigate, pickAndOpenProject, state } from "../../state.js";
import type { ScreenParts } from "../types.js";
import { renderCompareTab } from "./compare.js";
import { renderLabelTab } from "./label.js";
import { renderExportTab, renderShareTab } from "./share.js";
import { renderCreate, renderLabelsTab } from "./setup.js";
import {
  A,
  closeSession,
  currentSet,
  queueActions,
  retryOpen,
  selectSet,
  showTab,
  startCreate,
  syncSession,
  type AnnotateTab,
} from "./store.js";
import { restoreAfterDraw } from "./widgets.js";

const TABS: [AnnotateTab, string][] = [
  ["label", "annotate.tabLabel"],
  ["labels", "annotate.tabLabels"],
  ["share", "annotate.tabShare"],
  ["compare", "annotate.tabCompare"],
  ["export", "annotate.tabExport"],
];
const SPACE = " ";

function simpleHeader(sub: string): HTMLElement {
  const header = el("div", "topbar");
  const text = el("div", "topbar-text");
  text.append(el("h1", "topbar-title", t("annotate.title")), el("div", "topbar-sub", sub));
  header.appendChild(text);
  return header;
}

function messageScreen(sub: string, title: string, body: string, actions: HTMLElement[]): ScreenParts {
  const pageBody = el("div", "page-body");
  const card = el("div", "card an-narrow");
  card.append(el("h2", "card-title", title), el("p", "muted", body));
  if (actions.length > 0) {
    const row = el("div", "btn-row mt-sm");
    row.append(...actions);
    card.appendChild(row);
  }
  pageBody.appendChild(card);
  return { header: simpleHeader(sub), body: pageBody };
}

function tabBar(): HTMLElement {
  const tabs = el("div", "clean-tabs");
  tabs.setAttribute("role", "tablist");
  for (const [id, key] of TABS) {
    const active = A.tab === id;
    const btn = el("button", active ? "tab-btn active" : "tab-btn", t(key));
    btn.type = "button";
    btn.setAttribute("role", "tab");
    btn.setAttribute("aria-selected", String(active));
    btn.addEventListener("click", () => void showTab(id));
    tabs.appendChild(btn);
  }
  return tabs;
}

function setPicker(): HTMLElement | null {
  if (A.sets.length < 2) return null;
  const sel = el("select", "inp inp-md");
  sel.setAttribute("aria-label", t("annotate.chooseSet"));
  for (const s of A.sets) {
    const opt = el("option", "", s.name);
    opt.value = String(s.id);
    sel.appendChild(opt);
  }
  sel.value = String(A.setId ?? "");
  sel.addEventListener("change", () => void selectSet(Number(sel.value)));
  return sel;
}

function setHeader(): HTMLElement {
  const set = currentSet();
  const header = el("div", "topbar");
  const text = el("div", "topbar-text");
  const p = A.queue?.progress;
  const sub = p
    ? t("annotate.subtitleSet", {
        labelled: formatNumber(p.labelled),
        total: formatNumber(p.total),
      })
    : t("annotate.subtitleEmpty");
  text.append(el("h1", "topbar-title", set?.name ?? t("annotate.title")), el("div", "topbar-sub", sub));
  const actions = el("div", "topbar-actions");
  const picker = setPicker();
  if (picker) actions.appendChild(picker);
  actions.appendChild(button(t("annotate.newSet"), "outline", startCreate, "tag"));
  header.append(text, actions);
  return header;
}

export function renderAnnotateScreen(): ScreenParts {
  syncSession();
  restoreAfterDraw();

  if (!state.activeProject) {
    return messageScreen(t("annotate.subtitleEmpty"), t("annotate.noProjectTitle"), t("annotate.noProject"), [
      button(t("home.openFolder"), "primary", () => void pickAndOpenProject(), "folder"),
    ]);
  }
  if (A.opening || (!A.sessionId && A.failedFor === null)) {
    return messageScreen(t("annotate.subtitleEmpty"), t("annotate.opening"), "", []);
  }
  if (!A.sessionId) {
    return messageScreen(t("annotate.subtitleEmpty"), t("annotate.openFailedTitle"), t("annotate.openFailedBody"), [
      button(t("annotate.tryAgain"), "primary", retryOpen),
    ]);
  }

  const set = currentSet();
  if (A.creating || !set || !A.queue) {
    const body = el("div", "page-body");
    if (A.sets.length === 0 && !A.creating) A.creating = true;
    body.appendChild(el("p", "muted an-narrow", t("annotate.intro")));
    body.appendChild(renderCreate(A.sets.length > 0));
    const header = A.sets.length > 0 && set ? setHeader() : simpleHeader(t("annotate.subtitleNoSet"));
    return { header, body };
  }

  const body = el("div", "page-body");
  body.appendChild(tabBar());
  const queue = A.queue;
  const anyLabelled = queue.progress.labelled > 0;
  if (A.tab === "label") {
    body.appendChild(renderLabelTab(set, queue, (tab) => void showTab(tab)));
  } else if (A.tab === "labels") {
    body.appendChild(renderLabelsTab(set, anyLabelled));
  } else if (A.tab === "share") {
    body.appendChild(renderShareTab(set));
  } else if (A.tab === "compare") {
    body.appendChild(renderCompareTab(set));
  } else {
    body.appendChild(renderExportTab(set));
  }
  return { header: setHeader(), body };
}

/** Called whenever another screen is drawn: the labels are already saved, so closing loses nothing. */
export function leaveAnnotate(): void {
  if (A.sessionId || A.opening) closeSession();
}

export function annotateUndo(): void {
  if (A.tab === "label" && A.queue?.canUndo) queueActions.undo();
}

export function annotateRedo(): void {
  if (A.tab === "label" && A.queue?.canRedo) queueActions.redo();
}

export function annotateCommands(): PaletteCommand[] {
  if (!A.sessionId || !currentSet()) return [];
  return [
    { id: "annotate-undo", label: t("palette.annotateUndo"), shortcut: shortcutHint("Z"), run: annotateUndo },
    { id: "annotate-redo", label: t("palette.annotateRedo"), shortcut: shortcutHint("Y"), run: annotateRedo },
    { id: "annotate-new", label: t("palette.annotateNewSet"), run: startCreate },
    { id: "annotate-compare", label: t("palette.annotateCompare"), run: () => {
      navigate("annotate");
      void showTab("compare");
    } },
    { id: "annotate-export", label: t("palette.annotateExport"), run: () => {
      navigate("annotate");
      void showTab("export");
    } },
  ];
}

function isTyping(target: EventTarget | null): boolean {
  if (!(target instanceof HTMLElement)) return false;
  const tag = target.tagName;
  return tag === "INPUT" || tag === "TEXTAREA" || tag === "SELECT" || target.isContentEditable;
}

/** Labelling keys. Only active on the labelling tab, and never while typing in a box or with the palette open. */
function onKey(ev: KeyboardEvent): void {
  if (state.route !== "annotate" || A.tab !== "label" || A.creating) return;
  if (ev.ctrlKey || ev.metaKey || ev.altKey || isPaletteOpen() || isTyping(ev.target)) return;
  const set = currentSet();
  const queue = A.queue;
  if (!set || !queue || !queue.current) return;
  const key = ev.key;
  const lower = key.toLowerCase();
  const onButton = ev.target instanceof HTMLButtonElement;
  let run: (() => void) | null = null;
  if (key >= "1" && key <= "9") {
    const n = Number(key);
    if (set.labels.some((l) => l.key === n)) run = () => queueActions.label(n);
    else return;
  } else if (key === SPACE && !onButton) {
    run = queueActions.skip;
  } else if (lower === "z") {
    run = ev.shiftKey ? queueActions.redo : queueActions.undo;
  } else if (lower === "y") {
    run = queueActions.redo;
  } else if (lower === "f") {
    run = queueActions.flag;
  } else if (key === "ArrowLeft" || key === "ArrowUp") {
    run = () => queueActions.by(-1);
  } else if (key === "ArrowRight" || key === "ArrowDown") {
    run = () => queueActions.by(1);
  }
  if (!run) return;
  ev.preventDefault();
  if (!ev.repeat) run();
}

window.addEventListener("keydown", onKey);
