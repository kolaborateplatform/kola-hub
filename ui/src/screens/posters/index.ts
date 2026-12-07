// Posters screen entry point: start view, SVG editor, toolbar, focus tracking and palette commands.
import { badge, button, el, icon } from "../../dom.js";
import { formatBytes, t } from "../../i18n.js";
import type { PaletteCommand } from "../../palette.js";
import { shortcutHint } from "../../shortcuts.js";
import { pickAndOpenProject, state } from "../../state.js";
import type { ScreenParts } from "../types.js";
import { openBulk, renderBulkView } from "./bulk.js";
import { attachCropInteraction } from "./crop.js";
import { attachCanvasInteraction, ensureKeyboardControls } from "./drag.js";
import { exportPng, exportSvg } from "./export.js";
import { exportPdf } from "./pdf.js";
import {
  addPage,
  askRemovePage,
  duplicatePage,
  movePage,
  renderPageStrip,
  showNextPage,
  showPreviousPage,
} from "./pages.js";
import { mark, renderPicturePicker, renderSidePanel } from "./panel.js";
import { attachPenInteraction, clearPenDraft, drawPointOverlay, renderPenBar, editablePath } from "./pen.js";
import { adjustOf } from "./picture-adjust.js";
import { drawCropOverlay, renderDesignSvg } from "./render.js";
import {
  applyViewportTransform,
  attachViewportInteraction,
  renderZoomBar,
  zoomIn,
  zoomOut,
  zoomReset,
} from "./viewport.js";
import {
  addNewItem,
  cancelPdf,
  canOutlineItem,
  checkProject,
  closeDesign,
  commitDraft,
  createDesign,
  currentItem,
  effectiveItems,
  findItemInList,
  loadList,
  openDesign,
  openDrawingPicker,
  openPicturePicker,
  openTracePicker,
  outlineSelected,
  redo,
  redraw,
  resolvePictureSize,
  resolvePictureUrl,
  saveDesign,
  ui,
  undo,
  type OpenDesign,
} from "./store.js";
import type { Template } from "./types.js";

const TITLE_LIMIT = 120;
const TEMPLATES: readonly Template[] = ["poster", "flyer", "certificate", "social", "blank"];

let focusTracking = false;

function trackFocus(): void {
  if (focusTracking) return;
  focusTracking = true;
  const remember = (ev: Event): void => {
    if (state.route !== "posters" || !(ev.target instanceof Element)) return;
    const holder = ev.target.closest<HTMLElement | SVGElement>("[data-fk]");
    if (ev.type === "focusin") {
      ui.focusKey = holder?.dataset.fk ?? null;
      ui.focusSel = null;
    }
    const target = ev.target;
    if (
      (target instanceof HTMLInputElement || target instanceof HTMLTextAreaElement) &&
      target.selectionStart !== null &&
      target.selectionEnd !== null
    ) {
      ui.focusSel = [target.selectionStart, target.selectionEnd];
    }
  };
  for (const type of ["focusin", "input", "keyup", "pointerup"]) {
    document.addEventListener(type, remember, true);
  }
}

function applyFocus(): void {
  const key = ui.focusKey;
  const sel = ui.focusSel;
  if (!key || state.route !== "posters") return;
  const node = document.querySelector<HTMLElement | SVGElement>(`[data-fk="${CSS.escape(key)}"]`);
  if (!node || document.activeElement === node) return;
  node.focus({ preventScroll: true });
  if (sel && (node instanceof HTMLInputElement || node instanceof HTMLTextAreaElement)) {
    node.setSelectionRange(sel[0], sel[1]);
  }
}

function restoreFocus(): void {
  queueMicrotask(applyFocus);
  requestAnimationFrame(applyFocus);
}

function headerFor(open: OpenDesign | null): HTMLElement {
  const header = el("div", "topbar");
  const text = el("div", "topbar-text");
  if (!open) {
    text.append(
      el("h1", "topbar-title", t("posters.title")),
      el("div", "topbar-sub", t("posters.subtitleList")),
    );
    header.appendChild(text);
    return header;
  }
  const sub = el(
    "div",
    "topbar-sub row-gap-sm",
    t("posters.itemCount", undefined, open.state.items.length),
  );
  if (open.state.unsaved) sub.appendChild(badge(t("posters.unsaved"), "amber"));
  text.append(el("h1", "topbar-title", open.state.title || open.fileName), sub);

  const actions = el("div", "topbar-actions");
  if (!ui.bulk) {
    actions.appendChild(
      mark(button(t("posters.bulk"), "outline", () => void openBulk()), "ps-bulk"),
    );
  }
  actions.appendChild(
    mark(button(t("posters.close"), "ghost", () => void closeDesign()), "ps-close"),
  );
  header.append(text, actions);
  return header;
}

function dismissibleNote(
  tone: "green" | "amber",
  text: string,
  onDismiss: () => void,
  role?: string,
): HTMLElement {
  const box = el("div", `note note-${tone} row-between`);
  if (role) box.setAttribute("role", role);
  box.append(el("span", "", text), button(t("posters.dismiss"), "ghost", onDismiss));
  return box;
}

function banners(open: OpenDesign): HTMLElement[] {
  const notes: HTMLElement[] = [];
  if (open.recovered) {
    notes.push(
      dismissibleNote(
        "green",
        t("posters.recovered"),
        () => {
          open.recovered = false;
          redraw();
        },
        "status",
      ),
    );
  }
  if (open.recoveryKeptAside) {
    notes.push(
      dismissibleNote(
        "amber",
        t("recovery.keptAside"),
        () => {
          open.recoveryKeptAside = false;
          redraw();
        },
        "status",
      ),
    );
  }
  if (open.state.journalFailed) {
    const warn = el("div", "note note-amber", t("posters.journalFailed"));
    warn.setAttribute("role", "alert");
    notes.push(warn);
  }
  return notes;
}

function renderToolbar(open: OpenDesign): HTMLElement {
  const bar = el("div", "ps-toolbar");

  const title = el("input", "inp inp-sm ps-title-inp");
  title.type = "text";
  title.maxLength = TITLE_LIMIT;
  title.value = open.titleDraft ?? open.state.title;
  title.setAttribute("aria-label", t("posters.designTitle"));
  mark(title, "ps-title");
  title.addEventListener("input", () => {
    open.titleDraft = title.value;
  });
  title.addEventListener("change", () => void commitDraft());

  const addText = mark(button(t("posters.addText"), "outline", () => void addNewItem("text")), "tb-text");
  const addRect = mark(button(t("posters.addRect"), "outline", () => void addNewItem("rect")), "tb-rect");
  const addCircle = mark(button(t("posters.addEllipse"), "outline", () => void addNewItem("ellipse")), "tb-ellipse");
  const addLine = mark(button(t("posters.addLine"), "outline", () => void addNewItem("line")), "tb-line");
  const penBtn = mark(
    button(t("posters.penTool"), open.tool === "pen" ? "primary" : "outline", () => {
      clearPenDraft();
      open.editingPathId = null;
      open.tool = open.tool === "pen" ? "select" : "pen";
      redraw();
    }),
    "tb-pen",
  );
  penBtn.setAttribute("aria-pressed", String(open.tool === "pen"));
  const addPic = mark(
    button(t("posters.addPicture"), "outline", () => void openPicturePicker(), "image"),
    "tb-pic",
  );
  const addSvg = mark(
    button(t("posters.addDrawing"), "outline", () => void openDrawingPicker(), "image"),
    "tb-svg-open",
  );
  const tracePic = mark(
    button(
      ui.tracing ? t("posters.traceBusy") : t("posters.tracePicture"),
      "outline",
      () => void openTracePicker(),
      "image",
    ),
    "tb-trace",
  );
  tracePic.disabled = ui.tracing;

  const undoBtn = mark(button(t("posters.undo"), "ghost", () => void undo(), "undo"), "tb-undo");
  undoBtn.disabled = !open.state.canUndo;
  const redoBtn = mark(button(t("posters.redo"), "ghost", () => void redo(), "redo"), "tb-redo");
  redoBtn.disabled = !open.state.canRedo;

  const manyPages = open.state.pages.length > 1;
  const saveBtn = mark(button(t("posters.save"), "outline", () => void saveDesign(), "save"), "tb-save");
  const pngBtn = mark(
    button(
      ui.exportingPng ? t("posters.savingPicture") : t(manyPages ? "posters.savePagePicture" : "posters.savePicture"),
      "primary",
      () => void exportPng(),
      "image",
    ),
    "tb-png",
  );
  pngBtn.disabled = ui.exportingPng;
  const svgBtn = mark(
    button(
      ui.exportingSvg ? t("posters.savingSvg") : t(manyPages ? "posters.savePageSvg" : "posters.saveSvg"),
      "outline",
      () => void exportSvg(),
      "save",
    ),
    "tb-svg",
  );
  svgBtn.disabled = ui.exportingSvg;
  const making = ui.pdf;
  const pdfBtn = mark(
    button(
      making
        ? t("posters.pdfMaking", { done: making.done, total: making.total })
        : t(manyPages ? "posters.saveAllPdf" : "posters.savePdf"),
      "outline",
      () => void exportPdf(),
      "save",
    ),
    "tb-pdf",
  );
  pdfBtn.disabled = making !== null;

  bar.append(
    title,
    addText,
    addRect,
    addCircle,
    addLine,
    penBtn,
    addPic,
    addSvg,
    tracePic,
    undoBtn,
    redoBtn,
    saveBtn,
    pngBtn,
    svgBtn,
    pdfBtn,
  );
  if (making && !ui.pdf?.finishing) bar.appendChild(button(t("posters.cancel"), "outline", cancelPdf));
  return bar;
}

function renderEditor(open: OpenDesign): HTMLElement {
  const bulkView = renderBulkView(open);
  if (bulkView) return bulkView;

  const body = el("div", "page-body ps-body");
  for (const note of banners(open)) body.appendChild(note);
  body.appendChild(renderToolbar(open));
  body.appendChild(renderPageStrip(open));

  const picker = renderPicturePicker();
  if (picker) body.appendChild(picker);
  const penBar = renderPenBar(open);
  if (penBar) body.appendChild(penBar);

  const { svg, overflowingIds } = renderDesignSvg(
    {
      width: open.state.width,
      height: open.state.height,
      background: open.state.background,
      items: effectiveItems(open),
    },
    {
      interactive: true,
      selectedId: open.selectedId,
      selectedIds: open.editingPathId !== null || open.croppingId !== null ? [] : open.selectedIds,
      pictureUrl: resolvePictureUrl,
      pictureSize: resolvePictureSize,
      croppingId: open.croppingId,
      idPrefix: "ed",
    },
  );

  if (open.editingPathId !== null) {
    const editingItem = editablePath(effectiveItems(open).map((v) => v.item), open.editingPathId);
    if (editingItem) {
      drawPointOverlay(svg, editingItem, open.state.width, open.state.height);
    }
  }

  if (open.croppingId !== null) {
    const picture = findItemInList(
      effectiveItems(open).map((v) => v.item),
      open.croppingId,
    );
    if (picture?.kind === "picture" && !picture.locked) {
      drawCropOverlay(svg, picture, adjustOf(picture), open.state.width, open.state.height);
    }
  }

  const work = el("div", "ps-work");
  const canvasArea = el("div", "ps-canvas-area");
  const stageClass =
    open.tool === "pan" ? "ps-stage ps-stage-pan" : open.tool === "pen" ? "ps-stage ps-stage-pen" : "ps-stage";
  const stage = el("div", stageClass);
  stage.setAttribute("role", "region");
  stage.setAttribute("aria-label", t("posters.canvasLabel"));
  applyViewportTransform(svg, open);
  stage.appendChild(svg);
  attachViewportInteraction(stage, open);
  attachPenInteraction(stage, open);
  attachCropInteraction(stage, open);
  attachCanvasInteraction(stage, open);
  canvasArea.append(stage, renderZoomBar(open));

  const side = renderSidePanel(open, overflowingIds);
  work.append(canvasArea, side);
  body.appendChild(work);

  const live = el("div", "ps-sr", ui.live);
  live.setAttribute("role", "status");
  body.appendChild(live);
  return body;
}

function renderStartView(): HTMLElement {
  const body = el("div", "page-body");
  const listCard = el("div", "card");
  listCard.appendChild(el("h2", "card-title", t("posters.yourDesigns")));

  if (!state.activeProject) {
    listCard.appendChild(el("p", "muted", t("posters.noProject")));
    const row = el("div", "mt-sm");
    row.appendChild(button(t("home.openFolder"), "primary", () => void pickAndOpenProject(), "folder"));
    listCard.appendChild(row);
    body.appendChild(listCard);
    return body;
  }

  if (ui.rows === null) {
    listCard.appendChild(el("p", "muted", t("posters.loading")));
    if (!ui.loadingList) void loadList();
  } else if (ui.rows.length === 0 && !ui.listError) {
    listCard.appendChild(el("p", "muted", t("posters.noDesigns")));
  } else {
    const list = el("div", "ps-design-list");
    list.setAttribute("role", "list");
    for (let i = 0; i < ui.rows.length; i++) {
      const design = ui.rows[i];
      const row = el("div", "lv row-between ps-design-row");
      row.setAttribute("role", "listitem");
      const left = el("div", "row-gap-sm");
      left.append(
        icon("poster", "ic-sm"),
        el("strong", "", design.name),
        badge(formatBytes(design.sizeBytes), "grey"),
      );
      const openBtn = button(t("posters.open"), "primary", () => void openDesign(design.id));
      openBtn.setAttribute("aria-label", t("posters.openLabel", { name: design.name }));
      mark(openBtn, `ps-open-${i}`);
      row.append(left, openBtn);
      list.appendChild(row);
    }
    listCard.appendChild(list);
  }

  if (ui.listError) {
    const err = el("div", "note note-amber mt-sm", ui.listError);
    err.setAttribute("role", "alert");
    listCard.appendChild(err);
  }
  body.appendChild(listCard);
  body.appendChild(renderNewCard());
  return body;
}

function renderNewCard(): HTMLElement {
  const card = el("div", "card");
  card.appendChild(el("h2", "card-title", t("posters.makeNew")));

  const tplLabel = el("div", "field-label", t("posters.chooseTemplate"));
  const tplGrid = el("div", "ps-tpl-grid");
  tplGrid.setAttribute("role", "radiogroup");
  tplGrid.setAttribute("aria-label", t("posters.chooseTemplate"));

  for (const tpl of TEMPLATES) {
    const active = ui.newTemplate === tpl;
    const btn = el("button", active ? "ps-tpl-card ps-tpl-on" : "ps-tpl-card");
    btn.type = "button";
    btn.setAttribute("role", "radio");
    btn.setAttribute("aria-checked", String(active));
    btn.append(
      el("div", "ps-tpl-name", t(`posters.template.${tpl}`)),
      el("div", "ps-tpl-desc muted", t(`posters.template.${tpl}Desc`)),
    );
    mark(btn, `ps-tpl-${tpl}`);
    btn.addEventListener("click", () => {
      ui.newTemplate = tpl;
      redraw();
    });
    tplGrid.appendChild(btn);
  }

  const titleWrap = el("div", "ps-field mt-sm");
  const titleLbl = el("label", "field-label", t("posters.newPrompt"));
  titleLbl.htmlFor = "ps-new-title";
  const input = el("input", "inp inp-md");
  input.id = "ps-new-title";
  input.type = "text";
  input.maxLength = TITLE_LIMIT;
  input.placeholder = t("posters.newPlaceholder");
  input.value = ui.newTitle;
  mark(input, "ps-new-title");
  input.addEventListener("input", () => {
    ui.newTitle = input.value;
  });
  input.addEventListener("keydown", (ev) => {
    if (ev.key === "Enter") {
      ev.preventDefault();
      ui.newTitle = input.value;
      void createDesign();
    }
  });
  titleWrap.append(titleLbl, input);

  card.append(tplLabel, tplGrid, titleWrap);
  if (ui.formError) {
    const err = el("div", "note note-amber mt-sm", ui.formError);
    err.setAttribute("role", "alert");
    card.appendChild(err);
  }

  const row = el("div", "btn-row mt-sm");
  row.appendChild(mark(button(t("posters.create"), "primary", () => void createDesign(), "plus"), "ps-create"));
  card.appendChild(row);
  return card;
}

export function renderPostersScreen(): ScreenParts {
  trackFocus();
  ensureKeyboardControls();
  checkProject();
  const open = ui.open;
  const header = headerFor(open);
  const body = open ? renderEditor(open) : renderStartView();
  restoreFocus();
  return { header, body };
}

export function leavePosters(): void {
  cancelPdf();
  if (ui.open && (ui.open.itemDraft || ui.open.titleDraft !== null)) {
    void commitDraft();
  }
}

export function postersUndo(): void {
  if (ui.open) void undo();
}

export function postersRedo(): void {
  if (ui.open) void redo();
}

export function postersCommands(): PaletteCommand[] {
  if (!ui.open) return [];
  const cmds: PaletteCommand[] = [
    { id: "posters-undo", label: t("posters.palette.undo"), shortcut: shortcutHint("Z"), run: () => void undo() },
    { id: "posters-redo", label: t("posters.palette.redo"), shortcut: shortcutHint("Y"), run: () => void redo() },
    { id: "posters-add-drawing", label: t("posters.palette.addDrawing"), run: () => void openDrawingPicker() },
    { id: "posters-trace-picture", label: t("posters.palette.tracePicture"), run: () => void openTracePicker() },
    { id: "posters-save", label: t("posters.palette.save"), run: () => void saveDesign() },
    { id: "posters-png", label: t("posters.palette.savePicture"), run: () => void exportPng() },
    { id: "posters-svg", label: t("posters.palette.saveSvg"), run: () => void exportSvg() },
    { id: "posters-pdf", label: t("posters.palette.savePdf"), run: () => void exportPdf() },
    { id: "posters-add-page", label: t("posters.palette.addPage"), run: () => void addPage() },
    { id: "posters-copy-page", label: t("posters.palette.copyPage"), run: () => void duplicatePage() },
    { id: "posters-remove-page", label: t("posters.palette.removePage"), run: askRemovePage },
    { id: "posters-page-earlier", label: t("posters.palette.pageEarlier"), run: () => void movePage(-1) },
    { id: "posters-page-later", label: t("posters.palette.pageLater"), run: () => void movePage(1) },
    { id: "posters-next-page", label: t("posters.palette.nextPage"), run: showNextPage },
    { id: "posters-prev-page", label: t("posters.palette.prevPage"), run: showPreviousPage },
    { id: "posters-bulk", label: t("posters.palette.bulk"), run: () => void openBulk() },
    { id: "posters-zoom-in", label: t("posters.palette.zoomIn"), run: () => ui.open && zoomIn(ui.open) },
    { id: "posters-zoom-out", label: t("posters.palette.zoomOut"), run: () => ui.open && zoomOut(ui.open) },
    { id: "posters-zoom-fit", label: t("posters.palette.zoomFit"), run: () => ui.open && zoomReset(ui.open) },
  ];
  if (ui.open.selectedIds.length === 1 && canOutlineItem(currentItem(ui.open))) {
    cmds.push({
      id: "posters-outline",
      label: t("posters.palette.outline"),
      shortcut: "O",
      run: () => void outlineSelected(),
    });
  }
  return cmds;
}
