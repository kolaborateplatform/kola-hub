import { badge, button, el, icon } from "../../dom.js";
import { formatBytes, t } from "../../i18n.js";
import type { PaletteCommand } from "../../palette.js";
import { shortcutHint } from "../../shortcuts.js";
import { pickAndOpenProject, state } from "../../state.js";
import type { ScreenParts } from "../types.js";
import { renderEditor, mark } from "./editor.js";
import { isPresenting, lastShown, startPresenting, stopPresenting } from "./present.js";
import { printSlides } from "./print.js";
import { renderStrip } from "./strip.js";
import {
  addSlide,
  checkProject,
  closeDeck,
  commitDraft,
  copySlide,
  createDeck,
  exportDeck,
  flushDraft,
  importPowerpoint,
  layoutList,
  loadList,
  moveSlide,
  openDeck,
  redo,
  redraw,
  removeSlide,
  run,
  saveDeck,
  ui,
  undo,
  type OpenDeck,
} from "./store.js";
import { windowedList } from "./windowed.js";
import type { DeckRow, SlideLayout } from "./types.js";

const DECK_ROW = 48;
const MAX_DECK_LIST_HEIGHT = "46vh";
const TITLE_LIMIT = 120;

let focusTracking = false;

function trackFocus(): void {
  if (focusTracking) return;
  focusTracking = true;
  const remember = (ev: Event): void => {
    if (state.route !== "slides" || !(ev.target instanceof HTMLElement)) return;
    const holder = ev.target.closest<HTMLElement>("[data-fk]");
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
  if (!key || state.route !== "slides" || isPresenting()) return;
  const node = document.querySelector<HTMLElement>(`[data-fk="${CSS.escape(key)}"]`);
  if (!node || document.activeElement === node) return;
  node.focus({ preventScroll: true });
  if (sel && (node instanceof HTMLInputElement || node instanceof HTMLTextAreaElement)) {
    node.setSelectionRange(sel[0], sel[1]);
  }
}

// Once as soon as the new screen is on the page, so typing is not lost, and once more after the
// long lists have scrolled to the chosen row.
function restoreFocus(): void {
  queueMicrotask(applyFocus);
  requestAnimationFrame(applyFocus);
}

function slideTotal(open: OpenDeck): string {
  return t("slides.slideCount", undefined, open.state.slides.length);
}

function headerFor(open: OpenDeck | null): HTMLElement {
  const header = el("div", "topbar");
  const text = el("div", "topbar-text");
  if (!open) {
    text.append(
      el("h1", "topbar-title", t("slides.title")),
      el("div", "topbar-sub", t("slides.subtitleList")),
    );
    header.appendChild(text);
    return header;
  }
  const sub = el("div", "topbar-sub row-gap-sm", slideTotal(open));
  if (open.state.unsaved) sub.appendChild(badge(t("slides.unsaved"), "amber"));
  text.append(el("h1", "topbar-title", open.state.title || open.fileName), sub);
  const actions = el("div", "topbar-actions");
  const present = mark(
    button(t("slides.present"), "primary", () => void present_()),
    "present",
  );
  const save = mark(button(t("slides.save"), "outline", () => void saveDeck(), "save"), "save");
  const exp = mark(button(t("slides.export"), "outline", () => void exportDeck()), "export");
  const print = mark(button(t("slides.print"), "outline", () => void print_()), "print");
  const close = mark(button(t("slides.closeDeck"), "ghost", () => void closeDeck()), "close");
  actions.append(present, save, exp, print, close);
  header.append(text, actions);
  return header;
}

async function present_(): Promise<void> {
  await run(async () => {
    const open = ui.open;
    if (!open || !(await flushDraft())) return;
    startPresenting(open.state.slides, open.selected);
  });
}

async function print_(): Promise<void> {
  await run(async () => {
    const open = ui.open;
    if (!open || !(await flushDraft())) return;
    await printSlides(open.state.slides, open.state.title || open.fileName);
  });
}

function toolbar(open: OpenDeck): HTMLElement {
  const bar = el("div", "sl-toolbar");
  const select = el("select", "inp inp-sm");
  select.setAttribute("aria-label", t("slides.addLayout"));
  mark(select, "add-layout");
  for (const layout of layoutList()) {
    const option = el("option", "", t(`slides.layout.${layout}`));
    option.value = layout;
    option.selected = layout === ui.newLayout;
    select.appendChild(option);
  }
  select.addEventListener("change", () => {
    ui.newLayout = select.value as SlideLayout;
  });
  const total = open.state.slides.length;
  const add = mark(button(t("slides.add"), "primary", () => void addSlide(ui.newLayout)), "add");
  const copy = mark(button(t("slides.copy"), "outline", () => void copySlide()), "copy");
  const remove = mark(button(t("slides.remove"), "outline", () => void removeSlide(), "trash"), "remove");
  remove.disabled = total <= 1;
  const earlier = mark(button(t("slides.moveUp"), "outline", () => void moveSlide(-1)), "move-up");
  earlier.disabled = open.selected === 0;
  const later = mark(button(t("slides.moveDown"), "outline", () => void moveSlide(1)), "move-down");
  later.disabled = open.selected >= total - 1;
  const undoBtn = mark(button(t("slides.undo"), "ghost", () => void undo(), "undo"), "undo");
  undoBtn.disabled = !open.state.canUndo;
  const redoBtn = mark(button(t("slides.redo"), "ghost", () => void redo(), "redo"), "redo");
  redoBtn.disabled = !open.state.canRedo;

  const title = el("input", "inp inp-sm");
  title.type = "text";
  title.maxLength = TITLE_LIMIT;
  title.value = open.titleDraft ?? open.state.title;
  title.setAttribute("aria-label", t("slides.deckTitle"));
  mark(title, "deck-title");
  title.addEventListener("input", () => {
    open.titleDraft = title.value;
  });
  title.addEventListener("change", () => void commitDraft());

  bar.append(title, select, add, copy, remove, earlier, later, undoBtn, redoBtn);
  return bar;
}

function dismissibleNote(
  tone: "green" | "amber",
  text: string,
  onDismiss: () => void,
  role?: string,
): HTMLElement {
  const box = el("div", `note note-${tone} row-between`);
  if (role) box.setAttribute("role", role);
  box.append(el("span", "", text), button(t("slides.dismiss"), "ghost", onDismiss));
  return box;
}

function banners(open: OpenDeck): HTMLElement[] {
  const notes: HTMLElement[] = [];
  if (open.recovered) {
    notes.push(
      dismissibleNote(
        "green",
        t("slides.recovered"),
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
    const warn = el("div", "note note-amber", t("slides.journalFailed"));
    warn.setAttribute("role", "alert");
    notes.push(warn);
  }
  for (let i = 0; i < ui.warnings.length; i++) {
    notes.push(
      dismissibleNote("amber", ui.warnings[i], () => {
        ui.warnings.splice(i, 1);
        redraw();
      }),
    );
  }
  return notes;
}

function renderDeck(open: OpenDeck): HTMLElement {
  const body = el("div", "page-body sl-body");
  for (const note of banners(open)) body.appendChild(note);
  body.appendChild(toolbar(open));
  const work = el("div", "sl-work");
  const strip = renderStrip(open);
  const editor = renderEditor(open);
  work.append(strip, editor);
  body.appendChild(work);
  const live = el("div", "sl-sr", ui.live);
  live.setAttribute("role", "status");
  body.appendChild(live);
  requestAnimationFrame(() => {
    editor.scrollTop = ui.scroll.editor;
  });
  return body;
}

function renderList(): HTMLElement {
  const body = el("div", "page-body");
  const card = el("div", "card");
  card.appendChild(el("h2", "card-title", t("slides.yourDecks")));

  if (!state.activeProject) {
    card.appendChild(el("p", "muted", t("slides.noProject")));
    const row = el("div", "mt-sm");
    row.appendChild(button(t("home.openFolder"), "primary", () => void pickAndOpenProject(), "folder"));
    card.appendChild(row);
    body.appendChild(card);
    return body;
  }

  if (ui.rows === null) {
    card.appendChild(el("p", "muted", t("slides.loading")));
    if (!ui.loadingList) void loadList();
  } else if (ui.rows.length === 0 && !ui.listError) {
    card.appendChild(el("p", "muted", t("slides.noDecks")));
  } else {
    const rows = ui.rows;
    const list = windowedList({
      count: rows.length,
      rowHeight: DECK_ROW,
      role: "list",
      label: t("slides.yourDecks"),
      className: "sl-decks",
      ensure: null,
      scrollTop: ui.scroll.list,
      onScroll: (top) => {
        ui.scroll.list = top;
      },
      row: (i) => {
        const deck = rows[i];
        const row = el("div", "lv row-between sl-deck-row");
        row.setAttribute("role", "listitem");
        const left = el("div", "row-gap-sm");
        left.append(icon("slides", "ic-sm"), el("strong", "", deck.name), badge(formatBytes(deck.sizeBytes), "grey"));
        const open = button(t("slides.open"), "primary", () => void openDeck(deck.id));
        open.setAttribute("aria-label", t("slides.openLabel", { name: deck.name }));
        mark(open, `open-${i}`);
        row.append(left, open);
        return row;
      },
    });
    list.style.maxHeight = MAX_DECK_LIST_HEIGHT;
    card.appendChild(list);
  }
  if (ui.listError) {
    const err = el("div", "note note-amber mt-sm", ui.listError);
    err.setAttribute("role", "alert");
    card.appendChild(err);
  }
  body.appendChild(card);
  if (ui.powerpoint.length > 0) body.appendChild(renderPowerpoint(ui.powerpoint));
  body.appendChild(renderNewForm());
  return body;
}

function renderPowerpoint(rows: DeckRow[]): HTMLElement {
  const card = el("div", "card");
  card.appendChild(el("h2", "card-title", t("slides.yourPowerpoint")));
  card.appendChild(el("p", "muted", t("slides.powerpointHint")));
  const list = windowedList({
    count: rows.length,
    rowHeight: DECK_ROW,
    role: "list",
    label: t("slides.yourPowerpoint"),
    className: "sl-decks",
    ensure: null,
    scrollTop: ui.scroll.ppt,
    onScroll: (top) => {
      ui.scroll.ppt = top;
    },
    row: (i) => {
      const file = rows[i];
      const row = el("div", "lv row-between sl-deck-row");
      row.setAttribute("role", "listitem");
      const left = el("div", "row-gap-sm");
      left.append(icon("slides", "ic-sm"), el("strong", "", file.name), badge(formatBytes(file.sizeBytes), "grey"));
      const make = button(t("slides.importButton"), "outline", () => void importPowerpoint(file.id));
      make.setAttribute("aria-label", t("slides.importLabel", { name: file.name }));
      mark(make, `import-${i}`);
      row.append(left, make);
      return row;
    },
  });
  list.style.maxHeight = MAX_DECK_LIST_HEIGHT;
  card.appendChild(list);
  return card;
}

function renderNewForm(): HTMLElement {
  const card = el("div", "card");
  if (!ui.creating) {
    card.appendChild(
      mark(
        button(t("slides.new"), "outline", () => {
          ui.creating = true;
          ui.focusKey = "new-title";
          redraw();
        }),
        "new",
      ),
    );
    return card;
  }
  const label = el("label", "field-label", t("slides.newPrompt"));
  label.htmlFor = "sl-new-title";
  const input = el("input", "inp inp-md");
  input.id = "sl-new-title";
  input.type = "text";
  input.maxLength = TITLE_LIMIT;
  input.value = ui.newTitle;
  mark(input, "new-title");
  input.addEventListener("input", () => {
    ui.newTitle = input.value;
  });
  input.addEventListener("keydown", (ev) => {
    if (ev.key === "Enter") {
      ev.preventDefault();
      ui.newTitle = input.value;
      void createDeck();
    }
  });
  const row = el("div", "btn-row mt-sm");
  row.append(
    mark(button(t("slides.newCreate"), "primary", () => void createDeck()), "new-create"),
    mark(
      button(t("slides.newCancel"), "outline", () => {
        ui.creating = false;
        ui.formError = null;
        ui.focusKey = "new";
        redraw();
      }),
      "new-cancel",
    ),
  );
  card.append(label, input);
  if (ui.formError) {
    const err = el("div", "note note-amber mt-sm", ui.formError);
    err.setAttribute("role", "alert");
    card.appendChild(err);
  }
  card.appendChild(row);
  return card;
}

export function renderSlidesScreen(): ScreenParts {
  trackFocus();
  checkProject();
  const open = ui.open;
  const header = headerFor(open);
  const body = open ? renderDeck(open) : renderList();
  restoreFocus();
  return { header, body };
}

export function leaveSlides(): void {
  if (isPresenting()) {
    if (ui.open) ui.open.selected = Math.min(lastShown(), ui.open.state.slides.length - 1);
    stopPresenting();
  }
  // Typed text stays in memory and goes to the engine now; the deck itself stays open.
  if (ui.open && (ui.open.draft || ui.open.titleDraft !== null)) void commitDraft();
}

export function slidesUndo(): void {
  if (ui.open) void undo();
}

export function slidesRedo(): void {
  if (ui.open) void redo();
}

export function slidesCommands(): PaletteCommand[] {
  if (!ui.open) return [];
  return [
    { id: "slides-undo", label: t("slides.palette.undo"), shortcut: shortcutHint("Z"), run: () => void undo() },
    { id: "slides-redo", label: t("slides.palette.redo"), shortcut: shortcutHint("Y"), run: () => void redo() },
    { id: "slides-save", label: t("slides.palette.save"), run: () => void saveDeck() },
    { id: "slides-export", label: t("slides.palette.export"), run: () => void exportDeck() },
    { id: "slides-present", label: t("slides.palette.present"), run: () => void present_() },
    { id: "slides-print", label: t("slides.palette.print"), run: () => void print_() },
  ];
}
