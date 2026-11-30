import type { BrandTokens, MarkerShape, SeriesStyle } from "./palette.js";

export const SVG_NS = "http://www.w3.org/2000/svg";

let nextChartSeq = 1;

export function nextChartId(): string {
  const id = `c${nextChartSeq}`;
  nextChartSeq += 1;
  return id;
}

export function svgEl<K extends keyof SVGElementTagNameMap>(
  tag: K,
  attrs?: Record<string, string | number>,
  text?: string,
): SVGElementTagNameMap[K] {
  const node = document.createElementNS(SVG_NS, tag);
  if (attrs) {
    for (const [k, v] of Object.entries(attrs)) {
      node.setAttribute(k, String(v));
    }
  }
  if (text !== undefined) {
    node.textContent = text;
  }
  return node;
}

export function appendTitle(parent: SVGElement, text: string): void {
  parent.appendChild(svgEl("title", undefined, text));
}

export function createChartRoot(
  chartId: string,
  width: number,
  height: number,
  title: string,
  desc: string,
  tokens: BrandTokens,
): { svg: SVGSVGElement; defs: SVGDefsElement } {
  const titleId = `kh-chart-title-${chartId}`;
  const descId = `kh-chart-desc-${chartId}`;

  const svg = svgEl("svg", {
    xmlns: SVG_NS,
    viewBox: `0 0 ${width} ${height}`,
    width,
    height,
    role: "img",
    "aria-labelledby": `${titleId} ${descId}`,
    class: "kh-chart-svg",
  });
  svg.style.fontFamily = tokens.fontSans;

  svg.appendChild(svgEl("title", { id: titleId }, title));
  svg.appendChild(svgEl("desc", { id: descId }, desc));

  const defs = svgEl("defs");
  svg.appendChild(defs);

  // Explicit white canvas so both on-screen and exported SVG/PNG have known 4.5:1+ contrast.
  svg.appendChild(
    svgEl("rect", {
      x: 0,
      y: 0,
      width,
      height,
      rx: 8,
      fill: tokens.white,
      stroke: tokens.border,
      "stroke-width": 1,
    }),
  );

  return { svg, defs };
}

export function truncateLabel(text: string, maxChars: number): string {
  const clean = text.trim();
  if (maxChars <= 3 || clean.length <= maxChars) {
    return clean;
  }
  return `${clean.slice(0, maxChars - 3).trimEnd()}...`;
}

export function formatCompact(value: number): string {
  if (!Number.isFinite(value)) {
    return "-";
  }
  const abs = Math.abs(value);
  if (abs === 0) {
    return "0";
  }
  if (abs >= 1_000_000_000) {
    return `${(value / 1_000_000_000).toFixed(abs >= 10_000_000_000 ? 0 : 1)}B`;
  }
  if (abs >= 1_000_000) {
    return `${(value / 1_000_000).toFixed(abs >= 10_000_000 ? 0 : 1)}M`;
  }
  if (abs >= 10_000) {
    return `${(value / 1_000).toFixed(abs >= 100_000 ? 0 : 1)}k`;
  }
  if (Number.isInteger(value)) {
    return value.toLocaleString("en-US");
  }
  if (abs < 0.01) {
    return value.toExponential(1);
  }
  return Number(value.toFixed(2)).toLocaleString("en-US");
}

export interface NiceScale {
  min: number;
  max: number;
  ticks: number[];
}

function niceStep(rawStep: number, integerOnly = false): number {
  if (integerOnly && rawStep <= 1) return 1;
  const exp = Math.floor(Math.log10(rawStep));
  const pow = 10 ** exp;
  const frac = rawStep / pow;
  if (frac <= 1) return 1 * pow;
  if (frac <= 2) return 2 * pow;
  if ((!integerOnly || pow >= 10) && frac <= 2.5) return 2.5 * pow;
  if (frac <= 5) return 5 * pow;
  return 10 * pow;
}

/** Computes clean, finite axis bounds and tick marks even for single-point or zero-span data. */
export function niceScale(minVal: number, maxVal: number, targetTicks = 5, integerOnly = false): NiceScale {
  let lo = Number.isFinite(minVal) ? minVal : 0;
  let hi = Number.isFinite(maxVal) ? maxVal : 1;
  if (lo > hi) {
    const tmp = lo;
    lo = hi;
    hi = tmp;
  }
  if (lo === hi) {
    const pad = lo === 0 ? 1 : Math.abs(lo) * 0.25;
    lo = lo >= 0 ? Math.max(0, lo - pad) : lo - pad;
    hi = hi + pad;
    if (lo === hi) {
      lo -= 1;
      hi += 1;
    }
  }

  const count = Math.max(2, targetTicks);
  const step = niceStep((hi - lo) / (count - 1), integerOnly);
  const niceMin = Math.floor(lo / step) * step;
  const niceMax = Math.ceil(hi / step) * step;

  const ticks: number[] = [];
  const maxSteps = 20;
  for (let i = 0; i <= maxSteps; i++) {
    const v = niceMin + i * step;
    if (v > niceMax + step * 0.001) {
      break;
    }
    // Snap near-zero floating point drift to exact 0.
    const snapped = Math.abs(v) < step * 1e-9 ? 0 : Number(v.toPrecision(12));
    ticks.push(integerOnly ? Math.round(snapped) : snapped);
  }

  return {
    min: ticks[0] ?? niceMin,
    max: ticks[ticks.length - 1] ?? niceMax,
    ticks,
  };
}

export function drawHeader(
  svg: SVGSVGElement,
  title: string,
  subtitle: string | undefined,
  width: number,
  tokens: BrandTokens,
): number {
  const maxTitleChars = Math.max(20, Math.floor((width - 40) / 8.5));
  const titleNode = svgEl(
    "text",
    {
      x: 20,
      y: 28,
      fill: tokens.ink,
      "font-size": 15,
      "font-weight": 600,
    },
    truncateLabel(title, maxTitleChars),
  );
  if (title.length > maxTitleChars) {
    appendTitle(titleNode, title);
  }
  svg.appendChild(titleNode);

  if (subtitle && subtitle.trim().length > 0) {
    const maxSubChars = Math.max(24, Math.floor((width - 40) / 6.8));
    const subNode = svgEl(
      "text",
      {
        x: 20,
        y: 46,
        fill: tokens.muted,
        "font-size": 12,
        "font-weight": 400,
      },
      truncateLabel(subtitle, maxSubChars),
    );
    if (subtitle.length > maxSubChars) {
      appendTitle(subNode, subtitle);
    }
    svg.appendChild(subNode);
    return 56;
  }
  return 40;
}

export function drawEmptyState(
  svg: SVGSVGElement,
  width: number,
  height: number,
  title: string,
  subtitle: string | undefined,
  message: string,
  tokens: BrandTokens,
): void {
  const top = drawHeader(svg, title, subtitle, width, tokens);
  const boxY = top + 12;
  const boxH = Math.max(60, height - boxY - 20);
  svg.appendChild(
    svgEl("rect", {
      x: 20,
      y: boxY,
      width: width - 40,
      height: boxH,
      rx: 6,
      fill: tokens.white,
      stroke: tokens.borderStrong,
      "stroke-width": 1,
      "stroke-dasharray": "6 4",
    }),
  );
  svg.appendChild(
    svgEl(
      "text",
      {
        x: width / 2,
        y: boxY + boxH / 2 + 5,
        "text-anchor": "middle",
        fill: tokens.body,
        "font-size": 13,
        "font-weight": 400,
      },
      message,
    ),
  );
}

export function drawMarker(
  shape: MarkerShape,
  cx: number,
  cy: number,
  r: number,
  fill: string,
  stroke: string,
): SVGElement {
  const attrs: Record<string, string | number> = {
    fill,
    stroke,
    "stroke-width": 1.4,
  };
  if (shape === "circle") {
    return svgEl("circle", { cx, cy, r, ...attrs });
  }
  if (shape === "square") {
    return svgEl("rect", {
      x: cx - r,
      y: cy - r,
      width: r * 2,
      height: r * 2,
      ...attrs,
    });
  }
  if (shape === "triangle") {
    const pts = `${cx},${cy - r * 1.15} ${cx + r * 1.1},${cy + r * 0.9} ${cx - r * 1.1},${cy + r * 0.9}`;
    return svgEl("polygon", { points: pts, ...attrs });
  }
  if (shape === "triangle-down") {
    const pts = `${cx},${cy + r * 1.15} ${cx + r * 1.1},${cy - r * 0.9} ${cx - r * 1.1},${cy - r * 0.9}`;
    return svgEl("polygon", { points: pts, ...attrs });
  }
  if (shape === "diamond") {
    const pts = `${cx},${cy - r * 1.2} ${cx + r * 1.2},${cy} ${cx},${cy + r * 1.2} ${cx - r * 1.2},${cy}`;
    return svgEl("polygon", { points: pts, ...attrs });
  }
  if (shape === "cross") {
    const d = `M${cx - r},${cy - r} L${cx + r},${cy + r} M${cx + r},${cy - r} L${cx - r},${cy + r}`;
    return svgEl("path", { d, fill: "none", stroke, "stroke-width": 2 });
  }
  if (shape === "plus") {
    const d = `M${cx - r},${cy} H${cx + r} M${cx},${cy - r} V${cy + r}`;
    return svgEl("path", { d, fill: "none", stroke, "stroke-width": 2 });
  }
  // hexagon
  const pts: string[] = [];
  for (let i = 0; i < 6; i++) {
    const angle = (Math.PI / 3) * i - Math.PI / 6;
    pts.push(`${(cx + r * 1.1 * Math.cos(angle)).toFixed(1)},${(cy + r * 1.1 * Math.sin(angle)).toFixed(1)}`);
  }
  return svgEl("polygon", { points: pts.join(" "), ...attrs });
}

export interface LegendItem {
  label: string;
  fillUrl: string;
  style: SeriesStyle;
  mode: "swatch" | "line" | "marker";
}

/**
 * Draws a wrapping horizontal legend and returns its total height.
 * Text uses dark neutral ink so contrast is always above 4.5:1 on white.
 */
export function drawLegend(
  parent: SVGElement,
  items: LegendItem[],
  startX: number,
  startY: number,
  maxWidth: number,
  tokens: BrandTokens,
): number {
  if (items.length === 0) {
    return 0;
  }
  const g = svgEl("g", { class: "kh-chart-legend" });
  const rowHeight = 20;
  const maxLabelChars = 22;
  let cursorX = startX;
  let cursorY = startY;

  for (const item of items) {
    const display = truncateLabel(item.label, maxLabelChars);
    const estWidth = 26 + display.length * 6.8 + 14;
    if (cursorX > startX && cursorX + estWidth > startX + maxWidth) {
      cursorX = startX;
      cursorY += rowHeight;
    }

    const entry = svgEl("g");
    if (item.label !== display) {
      appendTitle(entry, item.label);
    }

    if (item.mode === "swatch") {
      entry.appendChild(
        svgEl("rect", {
          x: cursorX,
          y: cursorY + 2,
          width: 14,
          height: 12,
          rx: 2,
          fill: item.fillUrl,
          stroke: item.style.stroke,
          "stroke-width": 1,
        }),
      );
    } else if (item.mode === "line") {
      entry.appendChild(
        svgEl("line", {
          x1: cursorX,
          y1: cursorY + 8,
          x2: cursorX + 18,
          y2: cursorY + 8,
          stroke: item.style.stroke,
          "stroke-width": 2,
          ...(item.style.dashArray ? { "stroke-dasharray": item.style.dashArray } : {}),
        }),
      );
      entry.appendChild(
        drawMarker(item.style.marker, cursorX + 9, cursorY + 8, 3.5, item.style.fill, item.style.stroke),
      );
    } else {
      entry.appendChild(
        drawMarker(item.style.marker, cursorX + 7, cursorY + 8, 4.5, item.style.fill, item.style.stroke),
      );
    }

    entry.appendChild(
      svgEl(
        "text",
        {
          x: cursorX + (item.mode === "line" ? 23 : 19),
          y: cursorY + 12,
          fill: tokens.body,
          "font-size": 11,
          "font-weight": 400,
        },
        display,
      ),
    );

    g.appendChild(entry);
    cursorX += estWidth;
  }

  parent.appendChild(g);
  return cursorY - startY + rowHeight;
}
