import { svgEl } from "./svg.js";

export type PatternKind =
  | "solid"
  | "diag-right"
  | "horiz"
  | "dots"
  | "vert"
  | "diag-left"
  | "cross"
  | "rings";

export type MarkerShape =
  | "circle"
  | "square"
  | "triangle"
  | "diamond"
  | "cross"
  | "plus"
  | "triangle-down"
  | "hexagon";

export interface BrandTokens {
  primary: string;
  tertiary: string;
  grey: string;
  yellow: string;
  secondary: string;
  ink: string;
  body: string;
  muted: string;
  border: string;
  borderStrong: string;
  white: string;
  fontSans: string;
}

export interface SeriesStyle {
  /** Base fill colour (brand token or shade of it). */
  fill: string;
  /** High-contrast outline colour for bars, slices, lines and markers. */
  stroke: string;
  /** Distinct pattern so colour is never the only visual cue. */
  pattern: PatternKind;
  /** Stroke/dot colour drawn inside the SVG pattern. */
  patternStroke: string;
  /** Distinct line dash for line and area series. */
  dashArray: string;
  /** Distinct marker shape for line, area and scatter series. */
  marker: MarkerShape;
}

const FALLBACK_TOKENS: BrandTokens = {
  primary: "#35b544",
  tertiary: "#2a8a34",
  grey: "#424242",
  yellow: "#fbdf64",
  secondary: "#e1f4e4",
  ink: "#111827",
  body: "#374151",
  muted: "#4b5563",
  border: "#e5e7eb",
  borderStrong: "#d1d5db",
  white: "#ffffff",
  fontSans: 'Poppins, "Segoe UI", sans-serif',
};

function readCssVar(style: CSSStyleDeclaration | null, name: string, fallback: string): string {
  if (!style) {
    return fallback;
  }
  const value = style.getPropertyValue(name).trim();
  return value || fallback;
}

export function resolveBrandTokens(): BrandTokens {
  const style =
    typeof document !== "undefined" && document.documentElement
      ? getComputedStyle(document.documentElement)
      : null;

  return {
    primary: readCssVar(style, "--kh-primary", FALLBACK_TOKENS.primary),
    tertiary: readCssVar(style, "--kh-tertiary", FALLBACK_TOKENS.tertiary),
    grey: readCssVar(style, "--kh-grey", FALLBACK_TOKENS.grey),
    yellow: readCssVar(style, "--kh-yellow", FALLBACK_TOKENS.yellow),
    secondary: readCssVar(style, "--kh-secondary", FALLBACK_TOKENS.secondary),
    ink: readCssVar(style, "--color-ink", FALLBACK_TOKENS.ink),
    body: readCssVar(style, "--color-body", FALLBACK_TOKENS.body),
    muted: readCssVar(style, "--color-muted", FALLBACK_TOKENS.muted),
    border: readCssVar(style, "--color-border", FALLBACK_TOKENS.border),
    borderStrong: readCssVar(style, "--color-border-strong", FALLBACK_TOKENS.borderStrong),
    white: readCssVar(style, "--color-white", FALLBACK_TOKENS.white),
    fontSans: readCssVar(style, "--font-sans", FALLBACK_TOKENS.fontSans),
  };
}

function parseHex(hex: string): [number, number, number] | null {
  const clean = hex.trim().replace(/^#/, "");
  if (clean.length === 3) {
    const r = Number.parseInt(clean[0] + clean[0], 16);
    const g = Number.parseInt(clean[1] + clean[1], 16);
    const b = Number.parseInt(clean[2] + clean[2], 16);
    return Number.isNaN(r) || Number.isNaN(g) || Number.isNaN(b) ? null : [r, g, b];
  }
  if (clean.length === 6) {
    const r = Number.parseInt(clean.slice(0, 2), 16);
    const g = Number.parseInt(clean.slice(2, 4), 16);
    const b = Number.parseInt(clean.slice(4, 6), 16);
    return Number.isNaN(r) || Number.isNaN(g) || Number.isNaN(b) ? null : [r, g, b];
  }
  return null;
}

function toHex(r: number, g: number, b: number): string {
  const clamp = (n: number): string =>
    Math.max(0, Math.min(255, Math.round(n)))
      .toString(16)
      .padStart(2, "0");
  return `#${clamp(r)}${clamp(g)}${clamp(b)}`;
}

/** Mixes two hex colours in sRGB so shades stay strictly within the brand palette. */
export function mixHex(hexA: string, hexB: string, weightA: number): string {
  const a = parseHex(hexA);
  const b = parseHex(hexB);
  if (!a || !b) {
    return hexA;
  }
  const w = Math.max(0, Math.min(1, weightA));
  return toHex(
    a[0] * w + b[0] * (1 - w),
    a[1] * w + b[1] * (1 - w),
    a[2] * w + b[2] * (1 - w),
  );
}

/**
 * Builds the 8-entry series palette from the five brand tokens and their shades.
 * Every entry pairs a colour with a distinct pattern, line dash and point marker.
 */
export function buildSeriesPalette(tokens: BrandTokens): SeriesStyle[] {
  const darkTertiary = mixHex(tokens.tertiary, "#000000", 0.65);
  const lightGrey = mixHex(tokens.grey, tokens.white, 0.58);
  const darkYellow = mixHex(tokens.yellow, tokens.grey, 0.62);
  const midPrimary = mixHex(tokens.primary, tokens.secondary, 0.55);

  return [
    {
      fill: tokens.tertiary,
      stroke: darkTertiary,
      pattern: "solid",
      patternStroke: tokens.white,
      dashArray: "",
      marker: "circle",
    },
    {
      fill: tokens.grey,
      stroke: tokens.grey,
      pattern: "diag-right",
      patternStroke: tokens.white,
      dashArray: "8 4",
      marker: "square",
    },
    {
      fill: tokens.primary,
      stroke: darkTertiary,
      pattern: "horiz",
      patternStroke: darkTertiary,
      dashArray: "2 3",
      marker: "triangle",
    },
    {
      fill: tokens.yellow,
      stroke: tokens.grey,
      pattern: "dots",
      patternStroke: tokens.grey,
      dashArray: "10 3 2 3",
      marker: "diamond",
    },
    {
      fill: tokens.secondary,
      stroke: tokens.tertiary,
      pattern: "vert",
      patternStroke: tokens.tertiary,
      dashArray: "5 3",
      marker: "cross",
    },
    {
      fill: darkTertiary,
      stroke: darkTertiary,
      pattern: "diag-left",
      patternStroke: tokens.secondary,
      dashArray: "12 3 2 3 2 3",
      marker: "plus",
    },
    {
      fill: lightGrey,
      stroke: tokens.grey,
      pattern: "cross",
      patternStroke: tokens.grey,
      dashArray: "4 2",
      marker: "triangle-down",
    },
    {
      fill: darkYellow,
      stroke: tokens.grey,
      pattern: "rings",
      patternStroke: tokens.grey,
      dashArray: "14 4",
      marker: "hexagon",
    },
    {
      fill: midPrimary,
      stroke: darkTertiary,
      pattern: "diag-right",
      patternStroke: darkTertiary,
      dashArray: "6 2 2 2",
      marker: "circle",
    },
  ];
}

export function seriesStyleAt(palette: SeriesStyle[], index: number): SeriesStyle {
  return palette[index % palette.length];
}

/** Appends SVG `<pattern>` definitions for each series so fill is never colour-only. */
export function appendSeriesPatterns(
  defs: SVGDefsElement,
  chartId: string,
  palette: SeriesStyle[],
  count: number,
): string[] {
  const urls: string[] = [];
  for (let i = 0; i < count; i++) {
    const style = seriesStyleAt(palette, i);
    if (style.pattern === "solid") {
      urls.push(style.fill);
      continue;
    }
    const id = `kh-pat-${chartId}-${i}`;
    const size = style.pattern === "rings" ? 10 : 8;
    const pat = svgEl("pattern", {
      id,
      width: String(size),
      height: String(size),
      patternUnits: "userSpaceOnUse",
    });
    pat.appendChild(
      svgEl("rect", {
        width: String(size),
        height: String(size),
        fill: style.fill,
      }),
    );

    if (style.pattern === "diag-right") {
      pat.appendChild(
        svgEl("path", {
          d: `M-2,${size} L${size},-2 M0,${size + 2} L${size + 2},0 M${size - 2},${size + 2} L${size + 2},${size - 2}`,
          stroke: style.patternStroke,
          "stroke-width": "1.4",
        }),
      );
    } else if (style.pattern === "diag-left") {
      pat.appendChild(
        svgEl("path", {
          d: `M-2,0 L${size},${size + 2} M0,-2 L${size + 2},${size} M${size - 2},-2 L${size + 2},2`,
          stroke: style.patternStroke,
          "stroke-width": "1.4",
        }),
      );
    } else if (style.pattern === "horiz") {
      pat.appendChild(
        svgEl("line", {
          x1: "0",
          y1: "4",
          x2: String(size),
          y2: "4",
          stroke: style.patternStroke,
          "stroke-width": "1.4",
        }),
      );
    } else if (style.pattern === "vert") {
      pat.appendChild(
        svgEl("line", {
          x1: "4",
          y1: "0",
          x2: "4",
          y2: String(size),
          stroke: style.patternStroke,
          "stroke-width": "1.4",
        }),
      );
    } else if (style.pattern === "dots") {
      pat.appendChild(
        svgEl("circle", {
          cx: "2.5",
          cy: "2.5",
          r: "1.3",
          fill: style.patternStroke,
        }),
      );
      pat.appendChild(
        svgEl("circle", {
          cx: "6.5",
          cy: "6.5",
          r: "1.3",
          fill: style.patternStroke,
        }),
      );
    } else if (style.pattern === "cross") {
      pat.appendChild(
        svgEl("path", {
          d: `M0,4 H${size} M4,0 V${size}`,
          stroke: style.patternStroke,
          "stroke-width": "1.1",
        }),
      );
    } else if (style.pattern === "rings") {
      pat.appendChild(
        svgEl("circle", {
          cx: "5",
          cy: "5",
          r: "2.5",
          fill: "none",
          stroke: style.patternStroke,
          "stroke-width": "1.2",
        }),
      );
    }

    defs.appendChild(pat);
    urls.push(`url(#${id})`);
  }
  return urls;
}
