// Draws one slide at the size PowerPoint uses (960 by 540 points), so the preview, the full screen show
// and the printed page all look the same. The caller scales it.
import { el } from "../../dom.js";
import { t } from "../../i18n.js";
import type { FitView, Slide } from "./types.js";

export const SLIDE_WIDTH = 960;
export const SLIDE_HEIGHT = 540;
const TABLE_TEXT_SHARE = 0.75;

export interface SlideLook {
  /** Name of the picture file, when it is known. */
  pictureName: string | null;
  pictureMissing: boolean;
  /** The picture itself as an image address, once it has been loaded. */
  pictureUrl: string | null;
}

function list(lines: string[], pt: number): HTMLElement {
  const ul = el("ul", "sl-list");
  ul.style.fontSize = `${pt}px`;
  for (const line of lines) ul.appendChild(el("li", "", line));
  return ul;
}

function table(rows: string[][], pt: number): HTMLElement {
  const wrap = el("table", "sl-table");
  wrap.style.fontSize = `${Math.round(pt * TABLE_TEXT_SHARE)}px`;
  rows.forEach((row, r) => {
    const tr = el("tr");
    for (const cell of row) tr.appendChild(el(r === 0 ? "th" : "td", "", cell));
    wrap.appendChild(tr);
  });
  return wrap;
}

function picture(slide: Slide, look: SlideLook, pt: number): HTMLElement {
  const box = el("div", "sl-pic-box");
  box.style.fontSize = `${pt}px`;
  if (look.pictureMissing) {
    box.appendChild(el("span", "", t("slides.pictureMissing")));
  } else if (slide.picture && look.pictureUrl) {
    box.classList.add("sl-pic-real");
    const img = el("img", "sl-pic-img");
    img.src = look.pictureUrl;
    img.alt = slide.picture.alt;
    img.draggable = false;
    box.appendChild(img);
  } else if (slide.picture) {
    box.appendChild(el("strong", "", look.pictureName ?? t("slides.pictureUnknown")));
    box.appendChild(el("span", "", slide.picture.alt));
  } else {
    box.appendChild(el("span", "", t("slides.pictureNone")));
  }
  return box;
}

/** A 960 by 540 element. Nothing is added with innerHTML; every word goes in as text. */
export function slideElement(slide: Slide, fit: FitView, look: SlideLook): HTMLElement {
  const root = el("div", `sl sl-l-${slide.layout}`);
  const title = el("div", "sl-title", slide.title);
  title.style.fontSize = `${fit.titlePt}px`;
  root.appendChild(title);
  switch (slide.layout) {
    case "title":
      if (slide.body.length > 0) root.appendChild(list(slide.body, fit.bodyPt));
      break;
    case "bullets":
      root.appendChild(list(slide.body, fit.bodyPt));
      break;
    case "twoColumns": {
      const cols = el("div", "sl-cols");
      cols.append(list(slide.body, fit.bodyPt), list(slide.right, fit.bodyPt));
      root.appendChild(cols);
      break;
    }
    case "table":
      root.appendChild(table(slide.table, fit.bodyPt));
      break;
    case "picture":
      root.appendChild(picture(slide, look, fit.bodyPt));
      break;
  }
  return root;
}

/** The slide inside a box of the given width, shrunk to fit. */
export function scaledSlide(
  slide: Slide,
  fit: FitView,
  look: SlideLook,
  scale: number,
): HTMLElement {
  const frame = el("div", "sl-frame");
  frame.style.width = `${Math.round(SLIDE_WIDTH * scale)}px`;
  frame.style.height = `${Math.round(SLIDE_HEIGHT * scale)}px`;
  const inner = slideElement(slide, fit, look);
  inner.style.transform = `scale(${scale})`;
  frame.appendChild(inner);
  return frame;
}
