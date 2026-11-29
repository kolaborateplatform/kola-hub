import { resolveBrandTokens } from "./palette.js";
import { SVG_NS, svgEl } from "./svg.js";

export interface PngExportOptions {
  /** Pixel density multiplier for sharper text in exported PNGs. Default: 2. */
  scale?: number;
  /** Solid background fill behind the rendered SVG. Default: "#ffffff". */
  background?: string;
}

function readSvgSize(svg: SVGSVGElement): { width: number; height: number } {
  const vb = svg.getAttribute("viewBox");
  if (vb) {
    const parts = vb
      .trim()
      .split(/[\s,]+/)
      .map(Number);
    if (parts.length === 4 && Number.isFinite(parts[2]) && Number.isFinite(parts[3]) && parts[2] > 0 && parts[3] > 0) {
      return { width: parts[2], height: parts[3] };
    }
  }
  const w = Number(svg.getAttribute("width")) || 620;
  const h = Number(svg.getAttribute("height")) || 360;
  return { width: w, height: h };
}

/**
 * Serializes a chart SVG into a standalone XML string with explicit dimensions,
 * namespaces, and inlined typography/stroke styles so it renders identically outside the app.
 */
export function exportChartSvg(svg: SVGSVGElement): string {
  const clone = svg.cloneNode(true) as SVGSVGElement;
  const { width, height } = readSvgSize(clone);
  const tokens = resolveBrandTokens();

  clone.setAttribute("xmlns", SVG_NS);
  clone.setAttribute("width", String(width));
  clone.setAttribute("height", String(height));
  clone.setAttribute("viewBox", `0 0 ${width} ${height}`);
  clone.style.fontFamily = tokens.fontSans;
  clone.style.background = tokens.white;

  // Inline a minimal stylesheet so standalone viewers apply consistent text rendering.
  const styleEl = svgEl(
    "style",
    undefined,
    `text { font-family: ${tokens.fontSans}; }`,
  );
  clone.insertBefore(styleEl, clone.firstChild);

  const xml = new XMLSerializer().serializeToString(clone);
  return `<?xml version="1.0" encoding="UTF-8"?>\n${xml}`;
}

/**
 * A `data:` address for SVG text. The app only lets pictures load from `self` and `data:`, so a
 * `blob:` address would never load in the desktop window.
 */
export function svgDataUrl(xml: string): string {
  return `data:image/svg+xml;charset=utf-8,${encodeURIComponent(xml)}`;
}

/**
 * Renders a chart SVG to a PNG Blob via an offscreen HTMLCanvasElement.
 * Works fully offline using a `data:` address, which the desktop window's content policy allows.
 */
export function exportChartPng(
  svg: SVGSVGElement,
  options?: PngExportOptions,
): Promise<Blob> {
  const { width, height } = readSvgSize(svg);
  const rawScale = options?.scale ?? 2;
  const scale = Number.isFinite(rawScale) && rawScale > 0 ? Math.min(4, rawScale) : 2;
  const background = options?.background ?? "#ffffff";
  const svgString = exportChartSvg(svg);

  return new Promise<Blob>((resolve, reject) => {
    const img = new Image();
    const cleanup = (): void => undefined;

    img.onload = (): void => {
      try {
        const canvas = document.createElement("canvas");
        canvas.width = Math.round(width * scale);
        canvas.height = Math.round(height * scale);
        const ctx = canvas.getContext("2d");
        if (!ctx) {
          cleanup();
          reject(new Error("Canvas 2D context is unavailable"));
          return;
        }
        ctx.fillStyle = background;
        ctx.fillRect(0, 0, canvas.width, canvas.height);
        ctx.drawImage(img, 0, 0, canvas.width, canvas.height);
        canvas.toBlob(
          (blob) => {
            cleanup();
            if (blob) {
              resolve(blob);
            } else {
              reject(new Error("Canvas failed to produce a PNG blob"));
            }
          },
          "image/png",
        );
      } catch (err) {
        cleanup();
        reject(err instanceof Error ? err : new Error(String(err)));
      }
    };

    img.onerror = (): void => {
      cleanup();
      reject(new Error("Failed to decode SVG for PNG export"));
    };

    img.src = svgDataUrl(svgString);
  });
}
