// PNG export for Posters, and the page drawing the PDF export shares. Fonts are loaded lazily.
import { svgDataUrl } from "../../charts/export.js";
import { t } from "../../i18n.js";
import { refreshProjectData, setNotice } from "../../state.js";
import { designApi } from "./api.js";
import { pngPixelSize } from "./colours.js";
import { shownPageNumber } from "./pages.js";
import { renderDesignSvg } from "./render.js";
import {
  effectiveItems,
  flushDraft,
  loadAllDesignPictures,
  redraw,
  resolvePictureSize,
  resolvePictureUrl,
  run,
  ui,
  type OpenDesign,
} from "./store.js";

let fontCssPromise: Promise<string> | null = null;

export function loadEmbeddedFontCss(): Promise<string> {
  if (!fontCssPromise) {
    fontCssPromise = import("./font-data.js").then(
      ({ POPPINS_400_WOFF2, POPPINS_600_WOFF2 }) =>
        `@font-face { font-family: "Poppins"; font-style: normal; font-weight: 400; src: url("data:font/woff2;base64,${POPPINS_400_WOFF2}") format("woff2"); }\n` +
        `@font-face { font-family: "Poppins"; font-style: normal; font-weight: 600; src: url("data:font/woff2;base64,${POPPINS_600_WOFF2}") format("woff2"); }`,
    );
  }
  return fontCssPromise;
}

const PNG_MIME = "image/png";
const JPEG_MIME = "image/jpeg";
const JPEG_QUALITY = 0.92;

function renderSvgToBase64(
  svg: SVGSVGElement,
  pxW: number,
  pxH: number,
  mime: typeof PNG_MIME | typeof JPEG_MIME,
): Promise<string> {
  const xml = `<?xml version="1.0" encoding="UTF-8"?>\n${new XMLSerializer().serializeToString(svg)}`;
  return new Promise<string>((resolve, reject) => {
    const img = new Image();
    img.onload = (): void => {
      try {
        const canvas = document.createElement("canvas");
        canvas.width = pxW;
        canvas.height = pxH;
        const ctx = canvas.getContext("2d");
        if (!ctx) {
          reject(new Error(t("posters.pictureExportFailed")));
          return;
        }
        if (mime === JPEG_MIME) {
          // A JPEG has no see-through parts; they would turn black.
          ctx.fillStyle = "#ffffff";
          ctx.fillRect(0, 0, pxW, pxH);
        }
        ctx.drawImage(img, 0, 0, pxW, pxH);
        const dataUrl = canvas.toDataURL(mime, JPEG_QUALITY);
        const prefix = `data:${mime};base64,`;
        if (!dataUrl.startsWith(prefix)) {
          reject(new Error(t("posters.pictureExportFailed")));
          return;
        }
        resolve(dataUrl.slice(prefix.length));
      } catch (err) {
        reject(err instanceof Error ? err : new Error(String(err)));
      }
    };
    img.onerror = (): void => reject(new Error(t("posters.pictureExportFailed")));
    img.src = svgDataUrl(xml);
  });
}

/** Says which page was saved when the design has more than one. */
function savedNote(key: string, name: string, open: OpenDesign): string {
  const many = open.state.pages.length > 1;
  return t(many ? `${key}Page` : key, { name, page: shownPageNumber(open) });
}

/** One page of a PDF: the page drawn at the PNG pixel size, as JPEG text. */
export function renderSvgToJpegBase64(svg: SVGSVGElement, pxW: number, pxH: number): Promise<string> {
  return renderSvgToBase64(svg, pxW, pxH, JPEG_MIME);
}

export function exportPng(): Promise<void> {
  return run(async () => {
    const open = ui.open;
    if (!open || ui.exportingPng) return;
    if (!(await flushDraft())) return;
    ui.exportingPng = true;
    redraw();
    try {
      if (!(await loadAllDesignPictures(open))) return;
      const embedFontCss = await loadEmbeddedFontCss();
      const { svg } = renderDesignSvg(
        {
          width: open.state.width,
          height: open.state.height,
          background: open.state.background,
          items: effectiveItems(open),
        },
        {
          interactive: false,
          pictureUrl: resolvePictureUrl,
          pictureSize: resolvePictureSize,
          embedFontCss,
          idPrefix: "png",
        },
      );
      const { width, height } = pngPixelSize(open.state.size, open.state.landscape);
      const base64 = await renderSvgToBase64(svg, width, height, PNG_MIME);
      const saved = await designApi.savePicture(open.sessionId, base64);
      await refreshProjectData().catch(() => undefined);
      setNotice("green", savedNote("posters.pictureSaved", saved.name, open));
    } finally {
      ui.exportingPng = false;
    }
  });
}

/** Saves the current page as a self-contained SVG (fonts and pictures embedded) beside the design. */
export function exportSvg(): Promise<void> {
  return run(async () => {
    const open = ui.open;
    if (!open || ui.exportingSvg) return;
    if (!(await flushDraft())) return;
    ui.exportingSvg = true;
    redraw();
    try {
      if (!(await loadAllDesignPictures(open))) return;
      const embedFontCss = await loadEmbeddedFontCss();
      const { svg } = renderDesignSvg(
        {
          width: open.state.width,
          height: open.state.height,
          background: open.state.background,
          items: effectiveItems(open),
        },
        {
          interactive: false,
          pictureUrl: resolvePictureUrl,
          pictureSize: resolvePictureSize,
          embedFontCss,
          idPrefix: "svg",
        },
      );
      // Set physical size in mm so vector editors and browsers open it at the exact page size.
      svg.setAttribute("width", `${open.state.width / 10}mm`);
      svg.setAttribute("height", `${open.state.height / 10}mm`);
      const xml = `<?xml version="1.0" encoding="UTF-8"?>\n${new XMLSerializer().serializeToString(svg)}`;
      const saved = await designApi.saveSvg(open.sessionId, xml);
      await refreshProjectData().catch(() => undefined);
      setNotice("green", savedNote("posters.svgSaved", saved.name, open));
    } finally {
      ui.exportingSvg = false;
    }
  });
}
