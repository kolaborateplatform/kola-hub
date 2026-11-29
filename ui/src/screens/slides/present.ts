// Full screen show. The overlay lives on the page body, outside the app, so a redraw of the app never ends it.
import { button, el } from "../../dom.js";
import { t } from "../../i18n.js";
import { loadSlidePictures, redraw, slideLook, ui } from "./store.js";
import { scaledSlide, SLIDE_HEIGHT, SLIDE_WIDTH } from "./slideview.js";
import type { SlideView } from "./types.js";

const NOTES_SPACE = 0.78;
const FOOTER_SPACE = 64;

let overlay: HTMLElement | null = null;

export function isPresenting(): boolean {
  return overlay !== null;
}

export function stopPresenting(): void {
  if (!overlay) return;
  const node = overlay;
  overlay = null;
  window.removeEventListener("keydown", onKey, true);
  window.removeEventListener("resize", layout);
  document.removeEventListener("fullscreenchange", onFullscreen);
  if (document.fullscreenElement) void document.exitFullscreen().catch(() => undefined);
  node.remove();
  ui.presenting = false;
  ui.focusKey = "present";
  redraw();
}

let slides: SlideView[] = [];
let index = 0;
let showNotes = false;
let stage: HTMLElement | null = null;
let counter: HTMLElement | null = null;
let notesBox: HTMLElement | null = null;
let notesButton: HTMLButtonElement | null = null;

function onFullscreen(): void {
  if (!document.fullscreenElement) stopPresenting();
}

function layout(): void {
  if (!stage || !overlay) return;
  const wide = window.innerWidth;
  const high = (window.innerHeight - FOOTER_SPACE) * (showNotes ? NOTES_SPACE : 1);
  const scale = Math.max(0.1, Math.min(wide / SLIDE_WIDTH, high / SLIDE_HEIGHT));
  const view = slides[index];
  stage.textContent = "";
  stage.appendChild(
    scaledSlide(
      view.slide,
      view.fit,
      slideLook(view),
      scale,
    ),
  );
  counter?.replaceChildren(
    document.createTextNode(t("slides.presenting", { number: index + 1, total: slides.length })),
  );
  if (notesBox) {
    notesBox.hidden = !showNotes;
    const notes = view.slide.notes.trim();
    notesBox.textContent = notes === "" ? t("slides.presentNoNotes") : notes;
  }
  notesButton?.setAttribute("aria-pressed", String(showNotes));
}

function go(next: number): void {
  index = Math.max(0, Math.min(next, slides.length - 1));
  layout();
}

function onKey(ev: KeyboardEvent): void {
  // The show owns the keyboard while it is open, so shortcuts of the app cannot fire behind it.
  ev.stopPropagation();
  switch (ev.key) {
    case "Escape":
      ev.preventDefault();
      stopPresenting();
      return;
    case "ArrowRight":
    case "ArrowDown":
    case "PageDown":
    case " ":
      if (ev.target instanceof HTMLButtonElement) return;
      ev.preventDefault();
      go(index + 1);
      return;
    case "ArrowLeft":
    case "ArrowUp":
    case "PageUp":
    case "Backspace":
      ev.preventDefault();
      go(index - 1);
      return;
    case "Home":
      ev.preventDefault();
      go(0);
      return;
    case "End":
      ev.preventDefault();
      go(slides.length - 1);
      return;
    case "n":
    case "N":
      ev.preventDefault();
      toggleNotes();
      return;
    case "Enter":
      if (ev.target instanceof HTMLButtonElement) return;
      ev.preventDefault();
      go(index + 1);
      return;
    case "Tab": {
      // Two buttons only; keep the focus inside the show.
      const buttons = Array.from(overlay?.querySelectorAll("button") ?? []);
      const at = buttons.indexOf(document.activeElement as HTMLButtonElement);
      const next = ev.shiftKey ? at - 1 : at + 1;
      ev.preventDefault();
      buttons[(next + buttons.length) % buttons.length]?.focus();
      return;
    }
    default:
      if (ev.ctrlKey || ev.metaKey) ev.preventDefault();
  }
}

function toggleNotes(): void {
  showNotes = !showNotes;
  layout();
}

export function startPresenting(views: SlideView[], from: number): void {
  if (overlay || views.length === 0) return;
  slides = views;
  index = Math.max(0, Math.min(from, views.length - 1));
  showNotes = false;
  const root = el("div", "sl-present");
  root.setAttribute("role", "dialog");
  root.setAttribute("aria-modal", "true");
  root.setAttribute("aria-label", t("slides.present"));
  stage = el("div", "sl-stage");
  notesBox = el("div", "sl-notes");
  notesBox.hidden = true;
  const bar = el("div", "sl-present-bar");
  counter = el("span", "sl-counter");
  counter.setAttribute("aria-live", "polite");
  notesButton = button(t("slides.presentNotes"), "ghost", toggleNotes);
  notesButton.setAttribute("aria-pressed", "false");
  const exit = button(t("slides.presentExit"), "ghost", stopPresenting);
  bar.append(counter, el("span", "sl-help", t("slides.presentHelp")), notesButton, exit);
  root.append(stage, notesBox, bar);
  document.body.appendChild(root);
  overlay = root;
  ui.presenting = true;
  window.addEventListener("keydown", onKey, true);
  window.addEventListener("resize", layout);
  document.addEventListener("fullscreenchange", onFullscreen);
  void root.requestFullscreen?.().catch(() => undefined);
  layout();
  exit.focus();
  void loadSlidePictures(views).then((arrived) => {
    if (arrived > 0 && overlay === root) layout();
  });
}

/** The slide the show ended on, so the editor can follow. */
export function lastShown(): number {
  return index;
}
