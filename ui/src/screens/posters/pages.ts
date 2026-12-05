// Page strip for Posters: see, switch, add, copy, remove and move pages, and gather every page for the PDF.
import { button, el } from "../../dom.js";
import { t } from "../../i18n.js";
import { setNotice } from "../../state.js";
import { designApi } from "./api.js";
import { mark } from "./panel.js";
import { hasPenDraft } from "./pen.js";
import {
  apply,
  copyValue,
  flushDraft,
  loadAllDesignPictures,
  redraw,
  run,
  setSelection,
  syncPictures,
  ui,
  type OpenDesign,
} from "./store.js";
import type { Colour, ItemView, PictureInfo } from "./types.js";

const MAX_PAGES = 50;

/** The page a remove question is about. Cleared as soon as another page shows. */
let removeAsked: { sessionId: string; page: number } | null = null;

function pageIndex(open: OpenDesign): number {
  return Math.max(0, open.state.pages.findIndex((p) => p.id === open.state.page));
}

/** The number, counting from 1, of the page on show. */
export function shownPageNumber(open: OpenDesign): number {
  return pageIndex(open) + 1;
}

function announce(open: OpenDesign, key: string): void {
  ui.live = t(key, { page: shownPageNumber(open), total: open.state.pages.length });
}

/** A half drawn pen shape would be lost with the page, so the person finishes or cancels it first. */
function drawingUnfinished(): boolean {
  if (!hasPenDraft()) return false;
  setNotice("amber", t("posters.pages.finishDrawing"));
  return true;
}

function leavePage(open: OpenDesign): void {
  open.editingPathId = null;
  open.croppingId = null;
  removeAsked = null;
}

export function showPage(id: number): Promise<void> {
  return run(async () => {
    const open = ui.open;
    if (!open || id === open.state.page || drawingUnfinished()) return;
    if (!(await flushDraft())) return;
    leavePage(open);
    open.state = await designApi.selectPage(open.sessionId, id);
    setSelection(open, []);
    syncPictures(open);
    announce(open, "posters.pages.liveShown");
  });
}

function showByStep(step: number): void {
  const open = ui.open;
  const target = open?.state.pages[pageIndex(open) + step];
  if (target) void showPage(target.id);
}

function pageCommand(
  build: (open: OpenDesign) => Parameters<typeof apply>[0],
  liveKey: string,
): Promise<void> {
  return run(async () => {
    const open = ui.open;
    if (!open || drawingUnfinished()) return;
    leavePage(open);
    if (!(await apply(build(open)))) return;
    setSelection(open, []);
    announce(open, liveKey);
  });
}

export function addPage(): Promise<void> {
  if (!ui.open || ui.open.state.pages.length >= MAX_PAGES) return Promise.resolve();
  return pageCommand(
    (open) => ({
      kind: "addPage",
      after: open.state.page,
      size: open.state.size,
      landscape: open.state.landscape,
      background: open.state.background,
    }),
    "posters.pages.liveAdded",
  );
}

export function duplicatePage(): Promise<void> {
  if (!ui.open || ui.open.state.pages.length >= MAX_PAGES) return Promise.resolve();
  return pageCommand((open) => ({ kind: "duplicatePage", page: open.state.page }), "posters.pages.liveCopied");
}

export function askRemovePage(): void {
  const open = ui.open;
  if (!open || open.state.pages.length < 2) return;
  removeAsked = { sessionId: open.sessionId, page: open.state.page };
  redraw();
}

function cancelRemove(): void {
  removeAsked = null;
  redraw();
}

function removePage(): Promise<void> {
  const asked = removeAsked;
  removeAsked = null;
  if (!asked || asked.sessionId !== ui.open?.sessionId) return Promise.resolve();
  return pageCommand(() => ({ kind: "removePage", page: asked.page }), "posters.pages.liveRemoved");
}

export function movePage(step: number): Promise<void> {
  const open = ui.open;
  if (!open) return Promise.resolve();
  const to = pageIndex(open) + step;
  if (to < 0 || to >= open.state.pages.length) return Promise.resolve();
  return pageCommand((o) => ({ kind: "movePage", page: o.state.page, to }), "posters.pages.liveMoved");
}

export function showNextPage(): void {
  showByStep(1);
}

export function showPreviousPage(): void {
  showByStep(-1);
}

function renderPageButtons(open: OpenDesign): HTMLElement {
  const list = el("div", "ps-pages-list");
  list.setAttribute("role", "group");
  list.setAttribute("aria-label", t("posters.pages.label"));
  const { pages } = open.state;
  for (const [index, page] of pages.entries()) {
    const on = page.id === open.state.page;
    const btn = el("button", on ? "ps-page-btn ps-page-btn-on" : "ps-page-btn");
    btn.type = "button";
    btn.textContent = t("posters.pages.pageN", { page: index + 1 });
    btn.setAttribute(
      "aria-label",
      t("posters.pages.go", { page: index + 1, total: pages.length, name: page.name ? `, ${page.name}` : "" }),
    );
    if (on) btn.setAttribute("aria-current", "page");
    mark(btn, `pg-${page.id}`);
    btn.addEventListener("click", () => void showPage(page.id));
    list.appendChild(btn);
  }
  list.addEventListener("keydown", (ev) => {
    const key = ev.key;
    if (key !== "ArrowLeft" && key !== "ArrowRight" && key !== "Home" && key !== "End") return;
    ev.preventDefault();
    const last = pages.length - 1;
    const from = pageIndex(open);
    const to = key === "Home" ? 0 : key === "End" ? last : Math.min(last, Math.max(0, from + (key === "ArrowRight" ? 1 : -1)));
    ui.focusKey = `pg-${pages[to].id}`;
    ui.focusSel = null;
    void showPage(pages[to].id);
  });
  return list;
}

function renderRemoveQuestion(open: OpenDesign): HTMLElement {
  const box = el("div", "ps-pages-ask");
  box.setAttribute("role", "alert");
  box.append(
    el("span", "", t("posters.pages.removeAsk", { page: shownPageNumber(open) })),
    mark(button(t("posters.pages.removeYes"), "primary", () => void removePage()), "pg-remove-yes"),
    mark(button(t("posters.pages.removeNo"), "outline", cancelRemove), "pg-remove-no"),
  );
  return box;
}

function renderPageActions(open: OpenDesign): HTMLElement {
  const index = pageIndex(open);
  const count = open.state.pages.length;
  const actions = el("div", "ps-pages-actions");
  const add = mark(button(t("posters.pages.add"), "outline", () => void addPage(), "plus"), "pg-add");
  add.disabled = count >= MAX_PAGES;
  const copy = mark(button(t("posters.pages.copy"), "outline", () => void duplicatePage()), "pg-copy");
  copy.disabled = count >= MAX_PAGES;
  const remove = mark(button(t("posters.pages.remove"), "outline", askRemovePage, "trash"), "pg-remove");
  remove.disabled = count < 2;
  const earlier = mark(button(t("posters.pages.earlier"), "ghost", () => void movePage(-1)), "pg-earlier");
  earlier.disabled = index === 0;
  const later = mark(button(t("posters.pages.later"), "ghost", () => void movePage(1)), "pg-later");
  later.disabled = index === count - 1;
  actions.append(add, copy, remove, earlier, later);
  return actions;
}

export function renderPageStrip(open: OpenDesign): HTMLElement {
  const asking = removeAsked?.sessionId === open.sessionId && removeAsked.page === open.state.page;
  if (!asking) removeAsked = null;
  const strip = el("div", "ps-pages");
  strip.append(renderPageButtons(open), asking ? renderRemoveQuestion(open) : renderPageActions(open));
  return strip;
}

export interface PdfPage {
  background: Colour;
  items: ItemView[];
}

/**
 * The items and background of every page, in order, for one PDF. Null, with a message, when the PDF cannot be made.
 * Seam: the PDF writer takes one page size for the whole file, so pages that differ in size stop here.
 */
export async function collectPdfPages(open: OpenDesign): Promise<PdfPage[] | null> {
  if (!(await flushDraft())) return null;
  const { pages, page: original } = open.state;
  const odd = pages.findIndex((p) => p.size !== pages[0].size || p.landscape !== pages[0].landscape);
  if (odd > 0) {
    setNotice("amber", t("posters.pages.pdfSizes", { page: odd + 1 }));
    return null;
  }
  const all: PdfPage[] = [];
  const pictures = new Map<string, PictureInfo>();
  let complete = false;
  try {
    for (const page of pages) {
      if (page.id !== open.state.page) open.state = await designApi.selectPage(open.sessionId, page.id);
      if (!(await loadAllDesignPictures(open))) return null;
      for (const pic of open.state.pictures) pictures.set(pic.id, pic);
      all.push(copyValue({ background: open.state.background, items: open.state.items }));
    }
    complete = true;
  } finally {
    if (open.state.page !== original) open.state = await designApi.selectPage(open.sessionId, original);
    if (!complete) setSelection(open, []);
  }
  // The pictures of the other pages stay known while the PDF is drawn.
  open.state.pictures = [...pictures.values()];
  return all;
}
