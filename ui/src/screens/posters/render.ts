// Single SVG renderer for Posters: used for the live editor, PNG and PDF export and bulk certificates.
import { SVG_NS, svgEl } from "../../charts/svg.js";
import { t } from "../../i18n.js";
import { resolveAllColours } from "./colours.js";
import type { Colour, Item, ItemView } from "./types.js";

const FONT_FAMILY = 'Poppins, "Segoe UI", sans-serif';
const MEASURE_PX = 100;
const LINE_HEIGHT_RATIO = 1.25;
const BASELINE_RATIO = 0.88;

let measureCtx: CanvasRenderingContext2D | null = null;

function getMeasureCtx(): CanvasRenderingContext2D | null {
  if (measureCtx) return measureCtx;
  if (typeof document === "undefined") return null;
  const canvas = document.createElement("canvas");
  measureCtx = canvas.getContext("2d");
  return measureCtx;
}

function measureWidth(text: string, size: number, bold: boolean): number {
  const ctx = getMeasureCtx();
  if (!ctx) return text.length * size * 0.55;
  ctx.font = `${bold ? 600 : 400} ${MEASURE_PX}px ${FONT_FAMILY}`;
  return (ctx.measureText(text).width * size) / MEASURE_PX;
}

function breakLongWord(word: string, maxW: number, size: number, bold: boolean): string[] {
  const parts: string[] = [];
  let current = "";
  for (const ch of word) {
    const next = current + ch;
    if (current && measureWidth(next, size, bold) > maxW) {
      parts.push(current);
      current = ch;
    } else {
      current = next;
    }
  }
  if (current) parts.push(current);
  return parts;
}

export interface WrappedText {
  lines: string[];
  lineHeight: number;
  overflows: boolean;
}

/** Wraps text to `w` using canvas measurement with Poppins, keeping explicit new lines. */
export function wrapText(
  text: string,
  w: number,
  h: number,
  size: number,
  bold: boolean,
): WrappedText {
  const maxW = Math.max(1, w);
  const lineHeight = Math.max(1, Math.round(size * LINE_HEIGHT_RATIO));
  const lines: string[] = [];
  const paragraphs = text.split("\n");

  for (const para of paragraphs) {
    if (para === "") {
      lines.push("");
      continue;
    }
    const words = para.split(" ");
    let current = "";
    for (const word of words) {
      const candidate = current ? `${current} ${word}` : word;
      if (measureWidth(candidate, size, bold) <= maxW) {
        current = candidate;
        continue;
      }
      if (current) {
        lines.push(current);
        current = "";
      }
      if (measureWidth(word, size, bold) <= maxW) {
        current = word;
      } else {
        const chunks = breakLongWord(word, maxW, size, bold);
        for (let i = 0; i < chunks.length - 1; i++) lines.push(chunks[i]);
        current = chunks[chunks.length - 1] ?? "";
      }
    }
    lines.push(current);
  }

  const totalHeight = lines.length * lineHeight;
  const overflows = totalHeight > h + size * 0.15;
  return { lines, lineHeight, overflows };
}

export interface RenderPageData {
  width: number;
  height: number;
  background: Colour;
  items: ItemView[];
}

export interface RenderOptions {
  interactive?: boolean;
  selectedId?: number | null;
  pictureUrl?: (pictureId: string) => string | null;
  /** CSS text inserted into `<defs><style>` for standalone SVG-to-PNG export. */
  embedFontCss?: string;
  /** Unique prefix for clipPath ids when multiple SVGs live in one document (e.g. a PDF of many pages). */
  idPrefix?: string;
}

export interface RenderResult {
  svg: SVGSVGElement;
  overflowingIds: number[];
}

export function itemAccessibleLabel(item: Item): string {
  switch (item.kind) {
    case "text":
      return t("posters.itemLabel.text", { text: item.text.slice(0, 40) || t("posters.words") });
    case "rect":
      return t("posters.itemLabel.rect");
    case "ellipse":
      return t("posters.itemLabel.ellipse");
    case "line":
      return t("posters.itemLabel.line");
    case "picture":
      return t("posters.itemLabel.picture", { alt: item.alt || t("posters.addPicture") });
  }
}

function drawTextItem(
  g: SVGGElement,
  defs: SVGDefsElement,
  item: Extract<Item, { kind: "text" }>,
  palette: Record<Colour, string>,
  clipId: string,
  interactive: boolean,
): boolean {
  const wrapped = wrapText(item.text, item.w, item.h, item.size, item.bold);
  const clip = svgEl("clipPath", { id: clipId });
  clip.appendChild(svgEl("rect", { x: item.x, y: item.y, width: item.w, height: item.h }));
  defs.appendChild(clip);

  if (interactive) {
    g.appendChild(
      svgEl("rect", {
        x: item.x,
        y: item.y,
        width: item.w,
        height: item.h,
        fill: "transparent",
        class: "ps-hit",
      }),
    );
  }

  const anchor = item.align === "center" ? "middle" : item.align === "right" ? "end" : "start";
  const textX =
    item.align === "center" ? item.x + item.w / 2 : item.align === "right" ? item.x + item.w : item.x;
  const textGroup = svgEl("g", { "clip-path": `url(#${clipId})` });
  const textNode = svgEl("text", {
    x: textX,
    y: item.y + item.size * BASELINE_RATIO,
    fill: palette[item.color],
    "font-family": FONT_FAMILY,
    "font-size": item.size,
    "font-weight": item.bold ? 600 : 400,
    "text-anchor": anchor,
  });

  wrapped.lines.forEach((line, idx) => {
    const tspan = svgEl(
      "tspan",
      {
        x: textX,
        y: item.y + item.size * BASELINE_RATIO + idx * wrapped.lineHeight,
      },
      line || " ",
    );
    textNode.appendChild(tspan);
  });
  textGroup.appendChild(textNode);
  g.appendChild(textGroup);

  if (interactive && wrapped.overflows) {
    g.appendChild(
      svgEl("rect", {
        x: item.x,
        y: item.y,
        width: item.w,
        height: item.h,
        fill: "none",
        class: "ps-overflow-box",
      }),
    );
  }
  return wrapped.overflows;
}

function drawShapeItem(
  g: SVGGElement,
  item: Extract<Item, { kind: "rect" | "ellipse" }>,
  palette: Record<Colour, string>,
): void {
  const fill = item.fill ? palette[item.fill] : "none";
  const stroke = item.stroke && item.strokeWidth > 0 ? palette[item.stroke] : "none";
  const sw = item.stroke ? item.strokeWidth : 0;
  if (item.kind === "rect") {
    g.appendChild(
      svgEl("rect", {
        x: item.x,
        y: item.y,
        width: item.w,
        height: item.h,
        fill,
        stroke,
        "stroke-width": sw,
      }),
    );
  } else {
    g.appendChild(
      svgEl("ellipse", {
        cx: item.x + item.w / 2,
        cy: item.y + item.h / 2,
        rx: item.w / 2,
        ry: item.h / 2,
        fill,
        stroke,
        "stroke-width": sw,
      }),
    );
  }
}

function drawLineItem(
  g: SVGGElement,
  item: Extract<Item, { kind: "line" }>,
  palette: Record<Colour, string>,
  interactive: boolean,
): void {
  const x1 = item.x;
  const x2 = item.x + item.w;
  const y1 = item.flip ? item.y + item.h : item.y;
  const y2 = item.flip ? item.y : item.y + item.h;
  if (interactive) {
    g.appendChild(
      svgEl("line", {
        x1,
        y1,
        x2,
        y2,
        stroke: "transparent",
        "stroke-width": Math.max(50, item.strokeWidth + 36),
        "stroke-linecap": "round",
        class: "ps-hit",
      }),
    );
  }
  g.appendChild(
    svgEl("line", {
      x1,
      y1,
      x2,
      y2,
      stroke: palette[item.color],
      "stroke-width": Math.max(1, item.strokeWidth),
      "stroke-linecap": "round",
    }),
  );
}

function drawPictureItem(
  g: SVGGElement,
  defs: SVGDefsElement,
  view: ItemView,
  item: Extract<Item, { kind: "picture" }>,
  palette: Record<Colour, string>,
  clipId: string,
  url: string | null,
): void {
  if (!view.pictureMissing && url) {
    const clip = svgEl("clipPath", { id: clipId });
    clip.appendChild(svgEl("rect", { x: item.x, y: item.y, width: item.w, height: item.h }));
    defs.appendChild(clip);
    const img = svgEl("image", {
      x: item.x,
      y: item.y,
      width: item.w,
      height: item.h,
      href: url,
      preserveAspectRatio: item.fit === "cover" ? "xMidYMid slice" : "xMidYMid meet",
      "clip-path": `url(#${clipId})`,
    });
    g.appendChild(img);
    return;
  }

  g.appendChild(
    svgEl("rect", {
      x: item.x,
      y: item.y,
      width: item.w,
      height: item.h,
      fill: palette.greenLight,
      stroke: palette.grey,
      "stroke-width": 8,
      "stroke-dasharray": "24 16",
    }),
  );
  const label = view.pictureMissing ? t("posters.pictureMissing") : t("posters.pictureLoading");
  const fontSize = Math.max(36, Math.min(80, Math.round(Math.min(item.w, item.h) * 0.12)));
  g.appendChild(
    svgEl(
      "text",
      {
        x: item.x + item.w / 2,
        y: item.y + item.h / 2,
        fill: palette.grey,
        "font-family": FONT_FAMILY,
        "font-size": fontSize,
        "text-anchor": "middle",
        "dominant-baseline": "central",
      },
      label,
    ),
  );
}

const HANDLES: readonly { id: string; fx: number; fy: number }[] = [
  { id: "nw", fx: 0, fy: 0 },
  { id: "n", fx: 0.5, fy: 0 },
  { id: "ne", fx: 1, fy: 0 },
  { id: "e", fx: 1, fy: 0.5 },
  { id: "se", fx: 1, fy: 1 },
  { id: "s", fx: 0.5, fy: 1 },
  { id: "sw", fx: 0, fy: 1 },
  { id: "w", fx: 0, fy: 0.5 },
];

function drawSelectionOverlay(svg: SVGSVGElement, item: Item, pageW: number, pageH: number): void {
  const overlay = svgEl("g", { class: "ps-selection", "data-selection": String(item.id) });
  const pad = Math.max(8, Math.round(Math.max(pageW, pageH) * 0.004));
  const bx = item.x - pad;
  const by = item.y - pad;
  const bw = Math.max(1, item.w) + pad * 2;
  const bh = Math.max(1, item.h) + pad * 2;
  overlay.appendChild(
    svgEl("rect", {
      x: bx,
      y: by,
      width: bw,
      height: bh,
      fill: "none",
      class: "ps-sel-rect",
    }),
  );
  const hs = Math.max(36, Math.round(Math.max(pageW, pageH) * 0.022));
  for (const h of HANDLES) {
    overlay.appendChild(
      svgEl("rect", {
        x: item.x + item.w * h.fx - hs / 2,
        y: item.y + item.h * h.fy - hs / 2,
        width: hs,
        height: hs,
        rx: Math.round(hs * 0.18),
        "data-handle": h.id,
        class: `ps-handle ps-h-${h.id}`,
      }),
    );
  }
  svg.appendChild(overlay);
}

let renderSeq = 1;

export function renderDesignSvg(page: RenderPageData, options: RenderOptions = {}): RenderResult {
  const interactive = Boolean(options.interactive);
  const palette = resolveAllColours();
  const prefix = options.idPrefix ?? `p${renderSeq++}`;
  const svg = svgEl("svg", {
    xmlns: SVG_NS,
    viewBox: `0 0 ${page.width} ${page.height}`,
    width: page.width,
    height: page.height,
    class: interactive ? "ps-svg ps-svg-edit" : "ps-svg",
  });

  const defs = svgEl("defs");
  if (options.embedFontCss) {
    defs.appendChild(svgEl("style", undefined, options.embedFontCss));
  }
  svg.appendChild(defs);

  // Page background
  svg.appendChild(
    svgEl("rect", {
      x: 0,
      y: 0,
      width: page.width,
      height: page.height,
      fill: palette[page.background],
      "data-bg": "1",
    }),
  );

  const overflowingIds: number[] = [];
  let selectedItem: Item | null = null;

  for (const view of page.items) {
    const item = view.item;
    const isSelected = interactive && options.selectedId === item.id;
    if (isSelected) selectedItem = item;
    const gAttrs: Record<string, string | number> = {
      "data-item-id": item.id,
      class: isSelected ? "ps-item ps-item-selected" : "ps-item",
    };
    if (interactive) {
      gAttrs["data-fk"] = `item-${item.id}`;
      gAttrs.tabindex = 0;
      gAttrs.role = "button";
      gAttrs["aria-label"] = itemAccessibleLabel(item);
      gAttrs["aria-pressed"] = String(isSelected);
    }
    const g = svgEl("g", gAttrs);
    const clipId = `${prefix}-c-${item.id}`;

    if (item.kind === "text") {
      if (drawTextItem(g, defs, item, palette, clipId, interactive)) {
        overflowingIds.push(item.id);
      }
    } else if (item.kind === "rect" || item.kind === "ellipse") {
      drawShapeItem(g, item, palette);
    } else if (item.kind === "line") {
      drawLineItem(g, item, palette, interactive);
    } else if (item.kind === "picture") {
      const url = options.pictureUrl ? options.pictureUrl(item.pictureId) : null;
      drawPictureItem(g, defs, view, item, palette, clipId, url);
    }
    svg.appendChild(g);
  }

  if (interactive) {
    if (selectedItem) {
      drawSelectionOverlay(svg, selectedItem, page.width, page.height);
    }
    svg.appendChild(svgEl("g", { class: "ps-guides", "data-guides": "1" }));
  }

  return { svg, overflowingIds };
}
