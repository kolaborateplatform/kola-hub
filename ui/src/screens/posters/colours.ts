// Maps the seven contract colour names to the app's brand tokens, and computes page sizes.
import type { BrandName, Colour, PageSize } from "./types.js";

export const COLOURS: readonly BrandName[] = [
  "green",
  "greenDark",
  "greenLight",
  "grey",
  "yellow",
  "white",
  "black",
];

const COLOUR_VARS: Record<BrandName, { cssVar: string; fallback: string }> = {
  green: { cssVar: "--kh-primary", fallback: "#35b544" },
  greenDark: { cssVar: "--kh-tertiary", fallback: "#2a8a34" },
  greenLight: { cssVar: "--kh-secondary", fallback: "#e1f4e4" },
  grey: { cssVar: "--kh-grey", fallback: "#424242" },
  yellow: { cssVar: "--kh-yellow", fallback: "#fbdf64" },
  white: { cssVar: "--color-white", fallback: "#ffffff" },
  black: { cssVar: "--color-ink", fallback: "#111827" },
};

export function isBrandName(colour: Colour): colour is BrandName {
  return !colour.startsWith("#");
}

export function resolveColour(name: Colour): string {
  if (!isBrandName(name)) return name;
  const entry = COLOUR_VARS[name];
  if (typeof document !== "undefined" && document.documentElement) {
    const val = getComputedStyle(document.documentElement).getPropertyValue(entry.cssVar).trim();
    if (val) return val;
  }
  return entry.fallback;
}

/** A brand name through the palette, or a `#rrggbb[aa]` colour as it is. */
export function paletteColour(palette: Record<BrandName, string>, colour: Colour): string {
  return isBrandName(colour) ? palette[colour] : colour;
}

export function resolveAllColours(): Record<BrandName, string> {
  const out = {} as Record<BrandName, string>;
  for (const name of COLOURS) {
    out[name] = resolveColour(name);
  }
  return out;
}

const PORTRAIT_UNITS: Record<PageSize, [number, number]> = {
  a5: [1480, 2100],
  a4: [2100, 2970],
  a3: [2970, 4200],
  square: [2000, 2000],
};

/** Page width and height in tenths of a millimetre. */
export function pageDimensions(size: PageSize, landscape: boolean): { width: number; height: number } {
  const [w, h] = PORTRAIT_UNITS[size];
  if (landscape && size !== "square") {
    return { width: h, height: w };
  }
  return { width: w, height: h };
}

/** Contract PNG pixel size: 300 DPI for paper sizes, 1080 x 1080 for square. */
export function pngPixelSize(size: PageSize, landscape: boolean): { width: number; height: number } {
  if (size === "square") {
    return { width: 1080, height: 1080 };
  }
  const { width, height } = pageDimensions(size, landscape);
  return {
    width: Math.round((width * 300) / 254),
    height: Math.round((height * 300) / 254),
  };
}
