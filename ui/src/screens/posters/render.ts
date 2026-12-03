// Single SVG renderer for Posters: used for the live editor, PNG and PDF export and bulk certificates.
import { SVG_NS, svgEl } from "../../charts/svg.js";
import { t } from "../../i18n.js";
import { paletteColour, resolveAllColours } from "./colours.js";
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

function drawLineItem(
  g: SVGGElement,
  item: Extract<Item, { kind: "line" }>,
  palette: Palette,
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
  const lineCol = colourAndOpacity(palette, item.color);
  const lineAttrs: Record<string, string | number> = {
    x1,
    y1,
    x2,
    y2,
    stroke: lineCol.color,
    "stroke-width": Math.max(1, item.strokeWidth),
    "stroke-linecap": item.cap ?? "butt",
  };
  if (lineCol.opacity < 1) lineAttrs["stroke-opacity"] = lineCol.opacity;
  g.appendChild(svgEl("line", lineAttrs));
}

function drawPictureItem(
  g: SVGGElement,
  defs: SVGDefsElement,
  view: ItemView,
  item: Extract<Item, { kind: "picture" }>,
  palette: Palette,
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
  const guides = svg.querySelector("[data-guides]");
  if (guides) svg.insertBefore(overlay, guides);
  else svg.appendChild(overlay);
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
    const x1 = preview.x;
    const x2 = preview.x + preview.w;
    const y1 = preview.flip ? preview.y + preview.h : preview.y;
    const y2 = preview.flip ? preview.y : preview.y + preview.h;
    for (const ln of Array.from(g.querySelectorAll("line"))) {
      ln.setAttribute("x1", String(x1));
      ln.setAttribute("y1", String(y1));
      ln.setAttribute("x2", String(x2));
      ln.setAttribute("y2", String(y2));
    }
  } else if (preview.kind === "picture") {
    if (rot) g.setAttribute("transform", rot);
    else g.removeAttribute("transform");
    const img = g.querySelector("image");
    if (img) {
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
      drawPictureItem(g, defs, view, item, palette, clipId, url);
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
