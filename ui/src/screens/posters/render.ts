// Single SVG renderer for Posters: used for the live editor, PNG and PDF export and bulk certificates.
import { SVG_NS, svgEl } from "../../charts/svg.js";
import { t } from "../../i18n.js";
import { paletteColour, resolveAllColours } from "./colours.js";
import {
  adjustOf,
  cropViewBox,
  fullRect,
  isPlain,
  sourceMatrix,
  toneTransfer,
  type NaturalSize,
  type Rect,
} from "./picture-adjust.js";
import type { BrandName, Colour, Gradient, Item, ItemView, Paint, Segment, Subpath } from "./types.js";

type Palette = Record<BrandName, string>;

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
  selectedIds?: number[];
  pictureUrl?: (pictureId: string) => string | null;
  /** Pixel size of a picture file; needed to draw a turned, cropped or toned picture. */
  pictureSize?: (pictureId: string) => NaturalSize | null;
  /** The picture being cropped: drawn whole, with a dimmed cut and handles, on screen only. */
  croppingId?: number | null;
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
    case "path":
      return item.name || t("posters.itemLabel.path");
    case "group":
      return item.name || t("posters.itemLabel.group");
  }
}

function drawTextItem(
  g: SVGGElement,
  defs: SVGDefsElement,
  item: Extract<Item, { kind: "text" }>,
  palette: Palette,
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
  const textCol = colourAndOpacity(palette, item.color);
  const textAttrs: Record<string, string | number> = {
    x: textX,
    y: item.y + item.size * BASELINE_RATIO,
    fill: textCol.color,
    "font-family": FONT_FAMILY,
    "font-size": item.size,
    "font-weight": item.bold ? 600 : 400,
    "text-anchor": anchor,
  };
  if (textCol.opacity < 1) textAttrs["fill-opacity"] = textCol.opacity;
  const textNode = svgEl("text", textAttrs);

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

/** Splits a colour into an SVG colour and an opacity, so `#rrggbbaa` also works where only `#rrggbb` is allowed. */
function colourAndOpacity(palette: Palette, colour: Colour): { color: string; opacity: number } {
  const value = paletteColour(palette, colour);
  if (/^#[0-9a-f]{8}$/i.test(value)) {
    return { color: value.slice(0, 7), opacity: Number.parseInt(value.slice(7), 16) / 255 };
  }
  return { color: value, opacity: 1 };
}

function addGradient(defs: SVGDefsElement, id: string, gradient: Gradient, palette: Palette): void {
  const node =
    gradient.kind === "linear"
      ? (() => {
          const turn = (gradient.angle / 10) * (Math.PI / 180);
          const dx = Math.cos(turn) / 2;
          const dy = Math.sin(turn) / 2;
          return svgEl("linearGradient", {
            id,
            x1: 0.5 - dx,
            y1: 0.5 - dy,
            x2: 0.5 + dx,
            y2: 0.5 + dy,
          });
        })()
      : svgEl("radialGradient", {
          id,
          cx: gradient.cx / 1000,
          cy: gradient.cy / 1000,
          r: gradient.radius / 1000,
        });
  for (const stop of gradient.stops) {
    const { color, opacity } = colourAndOpacity(palette, stop.color);
    node.appendChild(
      svgEl("stop", { offset: stop.offset / 1000, "stop-color": color, "stop-opacity": opacity }),
    );
  }
  defs.appendChild(node);
}

/** The SVG `fill` or `stroke` value and opacity for a paint; a blend is put in `defs` under `id`. */
function paintAttrs(
  paint: Paint | null,
  palette: Palette,
  defs: SVGDefsElement,
  id: string,
): { value: string; opacity: number | null } {
  if (paint === null) return { value: "none", opacity: null };
  if (typeof paint === "string") {
    const { color, opacity } = colourAndOpacity(palette, paint);
    return { value: color, opacity: opacity < 1 ? opacity : null };
  }
  addGradient(defs, id, paint, palette);
  return { value: `url(#${id})`, opacity: null };
}

function joinName(join: "miter" | "round" | "bevel" | undefined): string {
  return join ?? "miter";
}

function pathData(item: Item, subpaths: Subpath[]): string {
  const at = (v: number, origin: number): string => String(origin + v / 10);
  const point = (x: number, y: number): string => `${at(x, item.x)} ${at(y, item.y)}`;
  const parts: string[] = [];
  for (const sub of subpaths) {
    parts.push(`M${point(sub.start[0], sub.start[1])}`);
    for (const seg of sub.segments as Segment[]) {
      parts.push(
        seg.length === 2
          ? `L${point(seg[0], seg[1])}`
          : `C${point(seg[0], seg[1])} ${point(seg[2], seg[3])} ${point(seg[4], seg[5])}`,
      );
    }
    if (sub.closed) parts.push("Z");
  }
  return parts.join(" ");
}

function drawShapeItem(
  g: SVGGElement,
  defs: SVGDefsElement,
  item: Extract<Item, { kind: "rect" | "ellipse" | "path" }>,
  palette: Palette,
  idBase: string,
): void {
  const fill = paintAttrs(item.fill, palette, defs, `${idBase}-f`);
  const stroke =
    item.stroke && item.strokeWidth > 0
      ? paintAttrs(item.stroke, palette, defs, `${idBase}-s`)
      : { value: "none", opacity: null };
  const sw = item.stroke ? item.strokeWidth : 0;
  const opAttrs: Record<string, string | number> = {};
  if (fill.opacity !== null) opAttrs["fill-opacity"] = fill.opacity;
  if (stroke.opacity !== null) opAttrs["stroke-opacity"] = stroke.opacity;
  if (item.kind === "rect") {
    g.appendChild(
      svgEl("rect", {
        x: item.x,
        y: item.y,
        width: item.w,
        height: item.h,
        fill: fill.value,
        stroke: stroke.value,
        "stroke-width": sw,
        "stroke-linejoin": joinName(item.join),
        ...opAttrs,
      }),
    );
  } else if (item.kind === "path") {
    g.appendChild(
      svgEl("path", {
        d: pathData(item, item.subpaths),
        fill: fill.value,
        stroke: stroke.value,
        "stroke-width": sw,
        "stroke-linecap": item.cap ?? "butt",
        "stroke-linejoin": joinName(item.join),
        "fill-rule": item.fillRule ?? "nonzero",
        ...opAttrs,
      }),
    );
  } else {
    g.appendChild(
      svgEl("ellipse", {
        cx: item.x + item.w / 2,
        cy: item.y + item.h / 2,
        rx: item.w / 2,
        ry: item.h / 2,
        fill: fill.value,
        stroke: stroke.value,
        "stroke-width": sw,
        ...opAttrs,
      }),
    );
  }
}

/** Returns `(x1, y1)` (start / `from`) and `(x2, y2)` (end / `to`) of a line in its own coordinates. */
export function lineEndpoints(item: Extract<Item, { kind: "line" }>): {
  x1: number;
  y1: number;
  x2: number;
  y2: number;
} {
  const ax = item.x;
  const ay = item.flip ? item.y + item.h : item.y;
  const bx = item.x + item.w;
  const by = item.flip ? item.y : item.y + item.h;
  return item.reverse ? { x1: bx, y1: by, x2: ax, y2: ay } : { x1: ax, y1: ay, x2: bx, y2: by };
}

function arrowPolygon(
  tipX: number,
  tipY: number,
  dirX: number,
  dirY: number,
  headLen: number,
  headHalfW: number,
  col: { color: string; opacity: number },
): SVGPolygonElement {
  const bx = tipX - dirX * headLen;
  const by = tipY - dirY * headLen;
  const px = -dirY;
  const py = dirX;
  const points = [
    `${tipX},${tipY}`,
    `${bx + px * headHalfW},${by + py * headHalfW}`,
    `${bx - px * headHalfW},${by - py * headHalfW}`,
  ].join(" ");
  const attrs: Record<string, string | number> = { points, fill: col.color };
  if (col.opacity < 1) attrs["fill-opacity"] = col.opacity;
  return svgEl("polygon", attrs);
}

function appendLineGeometry(
  g: SVGGElement,
  x1: number,
  y1: number,
  x2: number,
  y2: number,
  item: Extract<Item, { kind: "line" }>,
  palette: Palette,
  interactive: boolean,
): void {
  const sw = Math.max(1, item.strokeWidth);
  if (interactive) {
    g.appendChild(
      svgEl("line", {
        x1,
        y1,
        x2,
        y2,
        stroke: "transparent",
        "stroke-width": Math.max(50, sw + 36),
        "stroke-linecap": "round",
        class: "ps-hit",
      }),
    );
  }
  const lineCol = colourAndOpacity(palette, item.color);
  const dx = x2 - x1;
  const dy = y2 - y1;
  const len = Math.hypot(dx, dy);
  const hasStart = Boolean(item.startArrow) && len > 0;
  const hasEnd = Boolean(item.endArrow) && len > 0;
  const headLen = len > 0 ? Math.min(len * (hasStart && hasEnd ? 0.42 : 0.48), Math.max(24, sw * 3.2)) : 0;
  const headHalfW = headLen * 0.48;
  const ux = len > 0 ? dx / len : 0;
  const uy = len > 0 ? dy / len : 0;
  const trim = headLen * 0.7;
  const sx1 = hasStart ? x1 + ux * trim : x1;
  const sy1 = hasStart ? y1 + uy * trim : y1;
  const sx2 = hasEnd ? x2 - ux * trim : x2;
  const sy2 = hasEnd ? y2 - uy * trim : y2;

  const lineAttrs: Record<string, string | number> = {
    x1: sx1,
    y1: sy1,
    x2: sx2,
    y2: sy2,
    stroke: lineCol.color,
    "stroke-width": sw,
    "stroke-linecap": item.cap ?? "butt",
  };
  if (lineCol.opacity < 1) lineAttrs["stroke-opacity"] = lineCol.opacity;
  g.appendChild(svgEl("line", lineAttrs));

  if (hasStart) {
    g.appendChild(arrowPolygon(x1, y1, -ux, -uy, headLen, headHalfW, lineCol));
  }
  if (hasEnd) {
    g.appendChild(arrowPolygon(x2, y2, ux, uy, headLen, headHalfW, lineCol));
  }
}

function drawLineItem(
  g: SVGGElement,
  item: Extract<Item, { kind: "line" }>,
  palette: Palette,
  interactive: boolean,
): void {
  const { x1, y1, x2, y2 } = lineEndpoints(item);
  appendLineGeometry(g, x1, y1, x2, y2, item, palette, interactive);
}

/**
 * Draws a turned, mirrored, cropped or toned picture with plain SVG (a nested `svg` for the crop, a matrix for the turn,
 * a filter for the tone), so the screen, PNG, SVG and PDF come from the same markup. While cropping, the whole picture
 * is drawn at the size the box would have with no crop.
 */
function drawAdjustedPicture(
  g: SVGGElement,
  defs: SVGDefsElement,
  item: Extract<Item, { kind: "picture" }>,
  natural: NaturalSize,
  url: string,
  clipId: string,
  cropping: boolean,
): void {
  const adjust = adjustOf(item);
  const shown = cropping ? { ...adjust, cropLeft: 0, cropTop: 0, cropRight: 0, cropBottom: 0 } : adjust;
  const rect: Rect = cropping ? fullRect(item) : { x: item.x, y: item.y, w: item.w, h: item.h };
  const clip = svgEl("clipPath", { id: clipId });
  clip.appendChild(svgEl("rect", { x: rect.x, y: rect.y, width: rect.w, height: rect.h }));
  defs.appendChild(clip);

  const view = cropViewBox(shown, natural);
  const fit = cropping ? "none" : item.fit === "cover" ? "xMidYMid slice" : "xMidYMid meet";
  const inner = svgEl("svg", {
    x: rect.x,
    y: rect.y,
    width: rect.w,
    height: rect.h,
    viewBox: `${view.x} ${view.y} ${view.w} ${view.h}`,
    preserveAspectRatio: fit,
    overflow: "hidden",
    "data-adjusted": "1",
  });
  const imageAttrs: Record<string, string | number> = {
    x: 0,
    y: 0,
    width: natural.width,
    height: natural.height,
    href: url,
    transform: `matrix(${sourceMatrix(adjust, natural).join(" ")})`,
  };
  const tone = toneTransfer(adjust);
  if (tone) {
    const filterId = `${clipId}-tone`;
    defs.appendChild(toneFilter(filterId, tone));
    imageAttrs.filter = `url(#${filterId})`;
  }
  inner.appendChild(svgEl("image", imageAttrs));
  const wrap = svgEl("g", { "clip-path": `url(#${clipId})` });
  wrap.appendChild(inner);
  g.appendChild(wrap);
}

const GREY_MATRIX = "0.299 0.587 0.114 0 0 0.299 0.587 0.114 0 0 0.299 0.587 0.114 0 0 0 0 0 1 0";

/** Grey, then brightness and contrast, worked in sRGB so every web view gives the same numbers. */
function toneFilter(id: string, tone: { mono: boolean; slope: number; intercept: number }): SVGElement {
  const filter = svgEl("filter", {
    id,
    x: 0,
    y: 0,
    width: 1,
    height: 1,
    "color-interpolation-filters": "sRGB",
  });
  if (tone.mono) {
    filter.appendChild(svgEl("feColorMatrix", { type: "matrix", values: GREY_MATRIX }));
  }
  const transfer = svgEl("feComponentTransfer");
  for (const channel of ["feFuncR", "feFuncG", "feFuncB"] as const) {
    transfer.appendChild(svgEl(channel, { type: "linear", slope: tone.slope, intercept: tone.intercept }));
  }
  filter.appendChild(transfer);
  return filter;
}

function drawPictureItem(
  g: SVGGElement,
  defs: SVGDefsElement,
  view: ItemView,
  item: Extract<Item, { kind: "picture" }>,
  palette: Palette,
  clipId: string,
  url: string | null,
  natural: NaturalSize | null,
  cropping: boolean,
): void {
  if (!view.pictureMissing && url) {
    if (natural && (cropping || !isPlain(adjustOf(item)))) {
      drawAdjustedPicture(g, defs, item, natural, url, clipId, cropping);
      return;
    }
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

function itemTransform(item: Item): string {
  if (!item.rotation) return "";
  return `rotate(${item.rotation / 10} ${item.x + item.w / 2} ${item.y + item.h / 2})`;
}

export function drawSelectionOverlay(
  svg: SVGSVGElement,
  item: Item,
  pageW: number,
  pageH: number,
  showHandles = true,
): void {
  const overlay = svgEl("g", { class: "ps-selection", "data-selection": String(item.id) });
  if (item.rotation) {
    overlay.setAttribute("transform", itemTransform(item));
  }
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
  if (showHandles && !item.locked) {
    const hs = Math.max(36, Math.round(Math.max(pageW, pageH) * 0.022));
    if (item.kind === "line") {
      const { x1, y1, x2, y2 } = lineEndpoints(item);
      const r = Math.round(hs * 0.62);
      const ends: readonly { id: "from" | "to"; x: number; y: number; attached: boolean; label: string }[] = [
        { id: "from", x: x1, y: y1, attached: item.from !== undefined, label: t("posters.lineEndStart") },
        { id: "to", x: x2, y: y2, attached: item.to !== undefined, label: t("posters.lineEndEnd") },
      ];
      for (const end of ends) {
        overlay.appendChild(
          svgEl("circle", {
            cx: end.x,
            cy: end.y,
            r,
            "data-line-end": end.id,
            "aria-label": end.label,
            class: end.attached ? "ps-handle ps-line-end ps-line-end-attached" : "ps-handle ps-line-end",
          }),
        );
      }
    } else {
      if (item.kind !== "group") {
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
      }
      // Rotation handle above top-middle.
      const stem = Math.round(hs * 1.9);
      const rx = item.x + item.w / 2;
      const ry = by - stem;
      overlay.appendChild(
        svgEl("line", {
          x1: rx,
          y1: by,
          x2: rx,
          y2: ry,
          class: "ps-rot-stem",
        }),
      );
      overlay.appendChild(
        svgEl("circle", {
          cx: rx,
          cy: ry,
          r: Math.round(hs * 0.55),
          "data-rotate-handle": "1",
          class: "ps-handle ps-h-rot",
        }),
      );
    }
  }
  const guides = svg.querySelector("[data-guides]");
  if (guides) svg.insertBefore(overlay, guides);
  else svg.appendChild(overlay);
}

export interface CropSides {
  cropLeft: number;
  cropTop: number;
  cropRight: number;
  cropBottom: number;
}

const CROP_HANDLE_LABELS: Record<string, string> = {
  nw: "posters.cropEdge.nw",
  n: "posters.cropEdge.n",
  ne: "posters.cropEdge.ne",
  e: "posters.cropEdge.e",
  se: "posters.cropEdge.se",
  s: "posters.cropEdge.s",
  sw: "posters.cropEdge.sw",
  w: "posters.cropEdge.w",
};

/**
 * Draws (or redraws in place) the crop layer of a picture: what is cut away is dimmed, the part kept is outlined and
 * eight handles sit on it. `item` is the picture as it was when cropping began, because the whole picture stays still
 * while the sides move.
 */
export function drawCropOverlay(
  svg: SVGSVGElement,
  item: Extract<Item, { kind: "picture" }>,
  sides: CropSides,
  pageW: number,
  pageH: number,
): void {
  svg.querySelector("[data-crop-layer]")?.remove();
  const full = fullRect(item);
  const keep = {
    x: full.x + (sides.cropLeft * full.w) / 1000,
    y: full.y + (sides.cropTop * full.h) / 1000,
    w: (full.w * (1000 - sides.cropLeft - sides.cropRight)) / 1000,
    h: (full.h * (1000 - sides.cropTop - sides.cropBottom)) / 1000,
  };
  const layer = svgEl("g", { class: "ps-crop-layer", "data-crop-layer": "1" });
  const turn = itemTransform(item);
  if (turn) layer.setAttribute("transform", turn);
  const ring = (r: { x: number; y: number; w: number; h: number }): string =>
    `M${r.x} ${r.y}h${r.w}v${r.h}h${-r.w}Z`;
  layer.appendChild(svgEl("path", { d: `${ring(full)}${ring(keep)}`, "fill-rule": "evenodd", class: "ps-crop-dim" }));
  layer.appendChild(svgEl("rect", { x: keep.x, y: keep.y, width: keep.w, height: keep.h, fill: "none", class: "ps-sel-rect" }));
  const hs = Math.max(36, Math.round(Math.max(pageW, pageH) * 0.022));
  for (const h of HANDLES) {
    const handle = svgEl("rect", {
      x: keep.x + keep.w * h.fx - hs / 2,
      y: keep.y + keep.h * h.fy - hs / 2,
      width: hs,
      height: hs,
      rx: Math.round(hs * 0.18),
      "data-crop-handle": h.id,
      "data-fk": `crop-${h.id}`,
      tabindex: 0,
      role: "slider",
      "aria-label": t(CROP_HANDLE_LABELS[h.id]),
      class: `ps-handle ps-h-${h.id}`,
    });
    layer.appendChild(handle);
  }
  const guides = svg.querySelector("[data-guides]");
  if (guides) svg.insertBefore(layer, guides);
  else svg.appendChild(layer);
}

/** Updates multiple moved items and their selection overlays in place via SVG transform. */
export function updateMultiMovePreview(svg: SVGSVGElement, items: Item[], dx: number, dy: number): void {
  const tr = dx !== 0 || dy !== 0 ? `translate(${dx} ${dy})` : "";
  for (const item of items) {
    const rot = itemTransform(item);
    const combined = [tr, rot].filter(Boolean).join(" ");
    const g = svg.querySelector<SVGGElement>(`g[data-item-id="${item.id}"]`);
    if (g) {
      if (combined) g.setAttribute("transform", combined);
      else g.removeAttribute("transform");
    }
    const sel = svg.querySelector<SVGGElement>(`[data-selection="${item.id}"]`);
    if (sel) {
      if (combined) sel.setAttribute("transform", combined);
      else sel.removeAttribute("transform");
    }
  }
}

/** Updates a single rotated item and its selection overlay in place via SVG transform. */
export function updateRotatePreview(svg: SVGSVGElement, item: Item, rotationTenths: number): void {
  const rot = rotationTenths
    ? `rotate(${rotationTenths / 10} ${item.x + item.w / 2} ${item.y + item.h / 2})`
    : "";
  const g = svg.querySelector<SVGGElement>(`g[data-item-id="${item.id}"]`);
  if (g) {
    if (rot) g.setAttribute("transform", rot);
    else g.removeAttribute("transform");
  }
  const sel = svg.querySelector<SVGGElement>(`[data-selection="${item.id}"]`);
  if (sel) {
    if (rot) sel.setAttribute("transform", rot);
    else sel.removeAttribute("transform");
  }
}

/** Redraws an attached line's SVG element in place during live drag/resize/rotate preview. */
export function updateConnectorLinePreview(
  g: SVGGElement,
  item: Extract<Item, { kind: "line" }>,
  x1: number,
  y1: number,
  x2: number,
  y2: number,
  palette: Palette,
): void {
  g.removeAttribute("transform");
  g.replaceChildren();
  appendLineGeometry(g, x1, y1, x2, y2, item, palette, true);
}

/** Updates a line and its endpoint handles in place while dragging an end onto or off a target. */
export function updateLineEndPreview(
  svg: SVGSVGElement,
  item: Extract<Item, { kind: "line" }>,
  x1: number,
  y1: number,
  x2: number,
  y2: number,
  hoverTarget: Item | null,
  hoverTransform = "",
): void {
  const g = svg.querySelector<SVGGElement>(`g[data-item-id="${item.id}"]`);
  if (g) {
    g.removeAttribute("transform");
    g.replaceChildren();
    appendLineGeometry(g, x1, y1, x2, y2, item, resolveAllColours(), true);
  }
  const sel = svg.querySelector<SVGGElement>(`[data-selection="${item.id}"]`);
  if (sel) {
    sel.removeAttribute("transform");
    const box = sel.querySelector<SVGRectElement>(".ps-sel-rect");
    if (box) {
      box.setAttribute("x", String(Math.min(x1, x2) - 8));
      box.setAttribute("y", String(Math.min(y1, y2) - 8));
      box.setAttribute("width", String(Math.max(1, Math.abs(x2 - x1)) + 16));
      box.setAttribute("height", String(Math.max(1, Math.abs(y2 - y1)) + 16));
    }
    const fromH = sel.querySelector<SVGCircleElement>('[data-line-end="from"]');
    if (fromH) {
      fromH.setAttribute("cx", String(x1));
      fromH.setAttribute("cy", String(y1));
    }
    const toH = sel.querySelector<SVGCircleElement>('[data-line-end="to"]');
    if (toH) {
      toH.setAttribute("cx", String(x2));
      toH.setAttribute("cy", String(y2));
    }
  }
  const guides = svg.querySelector<SVGGElement>("[data-guides]");
  if (guides) {
    guides.replaceChildren();
    if (hoverTarget) {
      const attrs: Record<string, string | number> = {
        x: hoverTarget.x - 10,
        y: hoverTarget.y - 10,
        width: hoverTarget.w + 20,
        height: hoverTarget.h + 20,
        class: "ps-connect-target",
      };
      const rot = [hoverTransform, itemTransform(hoverTarget)].filter(Boolean).join(" ");
      if (rot) attrs.transform = rot;
      guides.appendChild(svgEl("rect", attrs));
    }
  }
}

/** Updates only the moved or resized item and its selection overlay in place, without rebuilding the SVG. */
export function updateDragPreview(
  svg: SVGSVGElement,
  startItem: Item,
  preview: Item,
  mode: "move" | "resize",
  pageW: number,
  pageH: number,
): void {
  const g = svg.querySelector<SVGGElement>(`g[data-item-id="${startItem.id}"]`);
  if (!g) return;

  if (mode === "move") {
    const dx = preview.x - startItem.x;
    const dy = preview.y - startItem.y;
    const tr = dx !== 0 || dy !== 0 ? `translate(${dx} ${dy})` : "";
    const rot = itemTransform(startItem);
    const combined = [tr, rot].filter(Boolean).join(" ");
    if (combined) g.setAttribute("transform", combined);
    else g.removeAttribute("transform");

    let sel = svg.querySelector<SVGGElement>(`[data-selection="${startItem.id}"]`);
    if (!sel) {
      svg.querySelector("[data-selection]")?.remove();
      drawSelectionOverlay(svg, startItem, pageW, pageH);
      sel = svg.querySelector<SVGGElement>(`[data-selection="${startItem.id}"]`);
    }
    if (sel) {
      if (combined) sel.setAttribute("transform", combined);
      else sel.removeAttribute("transform");
    }
    return;
  }

  // Resize mode: mutate only this item's element(s) in place.
  const rot = itemTransform(preview);
  if (preview.kind === "rect") {
    if (rot) g.setAttribute("transform", rot);
    else g.removeAttribute("transform");
    const rect = g.querySelector("rect");
    if (rect) {
      rect.setAttribute("x", String(preview.x));
      rect.setAttribute("y", String(preview.y));
      rect.setAttribute("width", String(preview.w));
      rect.setAttribute("height", String(preview.h));
    }
  } else if (preview.kind === "ellipse") {
    if (rot) g.setAttribute("transform", rot);
    else g.removeAttribute("transform");
    const ell = g.querySelector("ellipse");
    if (ell) {
      ell.setAttribute("cx", String(preview.x + preview.w / 2));
      ell.setAttribute("cy", String(preview.y + preview.h / 2));
      ell.setAttribute("rx", String(preview.w / 2));
      ell.setAttribute("ry", String(preview.h / 2));
    }
  } else if (preview.kind === "line") {
    if (rot) g.setAttribute("transform", rot);
    else g.removeAttribute("transform");
    g.replaceChildren();
    drawLineItem(g, preview, resolveAllColours(), true);
  } else if (preview.kind === "picture") {
    if (rot) g.setAttribute("transform", rot);
    else g.removeAttribute("transform");
    const inner = g.querySelector("svg[data-adjusted]");
    const img = inner ? null : g.querySelector("image");
    if (inner) {
      inner.setAttribute("x", String(preview.x));
      inner.setAttribute("y", String(preview.y));
      inner.setAttribute("width", String(preview.w));
      inner.setAttribute("height", String(preview.h));
      const clipRef = g.querySelector("g[clip-path]")?.getAttribute("clip-path");
      const id = clipRef?.match(/url\(#([^)]+)\)/)?.[1];
      const rect = id ? svg.querySelector(`#${CSS.escape(id)} rect`) : null;
      if (rect) {
        rect.setAttribute("x", String(preview.x));
        rect.setAttribute("y", String(preview.y));
        rect.setAttribute("width", String(preview.w));
        rect.setAttribute("height", String(preview.h));
      }
    } else if (img) {
      img.setAttribute("x", String(preview.x));
      img.setAttribute("y", String(preview.y));
      img.setAttribute("width", String(preview.w));
      img.setAttribute("height", String(preview.h));
      const clipRef = img.getAttribute("clip-path");
      const m = clipRef?.match(/url\(#([^)]+)\)/);
      if (m) {
        const clipRect = svg.querySelector(`#${CSS.escape(m[1])} rect`);
        if (clipRect) {
          clipRect.setAttribute("x", String(preview.x));
          clipRect.setAttribute("y", String(preview.y));
          clipRect.setAttribute("width", String(preview.w));
          clipRect.setAttribute("height", String(preview.h));
        }
      }
    } else {
      const rect = g.querySelector("rect");
      if (rect) {
        rect.setAttribute("x", String(preview.x));
        rect.setAttribute("y", String(preview.y));
        rect.setAttribute("width", String(preview.w));
        rect.setAttribute("height", String(preview.h));
      }
      const txt = g.querySelector("text");
      if (txt) {
        txt.setAttribute("x", String(preview.x + preview.w / 2));
        txt.setAttribute("y", String(preview.y + preview.h / 2));
      }
    }
  } else if (preview.kind === "text") {
    if (rot) g.setAttribute("transform", rot);
    else g.removeAttribute("transform");
    const defs = svg.querySelector("defs");
    if (defs) {
      const clipId = `ed-c-${preview.id}`;
      defs.querySelector(`#${CSS.escape(clipId)}`)?.remove();
      g.replaceChildren();
      drawTextItem(g, defs, preview, resolveAllColours(), clipId, true);
    }
  } else {
    // Path or group: scale in O(1) via SVG transform while dragging.
    const sx = startItem.w > 0 ? preview.w / startItem.w : 1;
    const sy = startItem.h > 0 ? preview.h / startItem.h : 1;
    const scaleTr = `translate(${preview.x} ${preview.y}) scale(${sx} ${sy}) translate(${-startItem.x} ${-startItem.y})`;
    const combined = [rot, scaleTr].filter(Boolean).join(" ");
    g.setAttribute("transform", combined);
  }

  svg.querySelector("[data-selection]")?.remove();
  drawSelectionOverlay(svg, preview, pageW, pageH);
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
      fill: paletteColour(palette, page.background),
      "data-bg": "1",
    }),
  );

  const overflowingIds: number[] = [];
  const selectedSet = new Set<number>(
    options.selectedIds ?? (options.selectedId !== null && options.selectedId !== undefined ? [options.selectedId] : []),
  );
  const chosenItems: Item[] = [];

  // Draws one item, and for a group the items inside it. A hidden item is not drawn.
  const drawItem = (view: ItemView, parent: SVGElement, top: boolean): void => {
    const item = view.item;
    if (item.hidden) return;
    const isSelected = interactive && selectedSet.has(item.id);
    if (isSelected) chosenItems.push(item);
    const gAttrs: Record<string, string | number> = {
      "data-item-id": item.id,
      class: isSelected ? "ps-item ps-item-selected" : "ps-item",
    };
    if (item.rotation) {
      gAttrs.transform = `rotate(${item.rotation / 10} ${item.x + item.w / 2} ${item.y + item.h / 2})`;
    }
    if (interactive && top) {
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
    } else if (item.kind === "rect" || item.kind === "ellipse" || item.kind === "path") {
      drawShapeItem(g, defs, item, palette, clipId);
    } else if (item.kind === "line") {
      drawLineItem(g, item, palette, interactive);
    } else if (item.kind === "picture") {
      const url = options.pictureUrl ? options.pictureUrl(item.pictureId) : null;
      const natural = options.pictureSize ? options.pictureSize(item.pictureId) : null;
      const cropping = interactive && options.croppingId === item.id;
      drawPictureItem(g, defs, view, item, palette, clipId, url, natural, cropping);
    } else {
      // A group carries one flag for its pictures, so every picture inside shares it.
      for (const child of item.children) {
        drawItem({ item: child, pictureMissing: view.pictureMissing }, g, false);
      }
    }
    parent.appendChild(g);
  };

  for (const view of page.items) drawItem(view, svg, true);

  if (interactive) {
    const single = chosenItems.length === 1;
    for (const item of chosenItems) {
      drawSelectionOverlay(svg, item, page.width, page.height, single);
    }
    svg.appendChild(svgEl("g", { class: "ps-guides", "data-guides": "1" }));
  }

  return { svg, overflowingIds };
}
