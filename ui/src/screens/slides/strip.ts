// The column of slides. One tab stop; arrows choose, Alt with arrows moves, Delete removes.
import { badge, el } from "../../dom.js";
import { t } from "../../i18n.js";
import { choose, moveSlide, removeSlide, ui, type OpenDeck } from "./store.js";
import { mark } from "./editor.js";
import { windowedList } from "./windowed.js";

export const STRIP_ROW = 58;

function go(index: number): void {
  ui.focusKey = "strip";
  void choose(index);
}

function keyDown(ev: KeyboardEvent, open: OpenDeck, index: number): void {
  const last = open.state.slides.length - 1;
  const move = ev.altKey || ev.ctrlKey;
  switch (ev.key) {
    case "ArrowDown":
      ev.preventDefault();
      ui.focusKey = "strip";
      if (move) void moveSlide(1);
      else go(Math.min(last, index + 1));
      break;
    case "ArrowUp":
      ev.preventDefault();
      ui.focusKey = "strip";
      if (move) void moveSlide(-1);
      else go(Math.max(0, index - 1));
      break;
    case "Home":
      ev.preventDefault();
      go(0);
      break;
    case "End":
      ev.preventDefault();
      go(last);
      break;
    case "Delete":
      ev.preventDefault();
      ui.focusKey = "strip";
      void removeSlide();
      break;
    default:
  }
}

export function renderStrip(open: OpenDeck): HTMLElement {
  const total = open.state.slides.length;
  return windowedList({
    count: total,
    rowHeight: STRIP_ROW,
    role: "listbox",
    label: t("slides.stripLabel"),
    className: "sl-strip",
    ensure: open.selected,
    scrollTop: ui.scroll.strip,
    onScroll: (top) => {
      ui.scroll.strip = top;
    },
    row: (i) => {
      const view = open.state.slides[i];
      const on = i === open.selected;
      const slide = on && open.draft ? open.draft : view.slide;
      const title = slide.title.trim() === "" ? t("slides.untitled") : slide.title;
      const layout = t(`slides.layout.${slide.layout}`);
      const row = el("div", on ? "sl-thumb sl-thumb-on" : "sl-thumb");
      row.setAttribute("role", "option");
      row.setAttribute("aria-selected", String(on));
      row.setAttribute("aria-label", t("slides.stripItem", { number: i + 1, title, layout }));
      row.tabIndex = on ? 0 : -1;
      if (on) mark(row, "strip");
      const body = el("div", "sl-thumb-body");
      body.append(el("div", "sl-thumb-title", title), el("div", "muted sl-thumb-layout", layout));
      const flags = el("div", "sl-thumb-flags");
      if (view.fit.overflow) flags.appendChild(badge(t("slides.flagLong"), "amber"));
      if (view.pictureMissing) flags.appendChild(badge(t("slides.flagPicture"), "amber"));
      row.append(el("div", "sl-thumb-no", String(i + 1)), body, flags);
      row.addEventListener("click", () => {
        if (!on) go(i);
      });
      row.addEventListener("keydown", (ev) => keyDown(ev, open, i));
      return row;
    },
  });
}
