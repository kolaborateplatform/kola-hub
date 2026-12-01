// PNG and PDF export for Posters. Fonts are loaded lazily only when exporting PNG.
import { svgDataUrl } from "../../charts/export.js";
import { el } from "../../dom.js";
import { t } from "../../i18n.js";
import { openPrintWindow } from "../../print.js";
import { refreshProjectData, setNotice } from "../../state.js";
import { designApi } from "./api.js";
import { pngPixelSize } from "./colours.js";
import { renderDesignSvg, type RenderPageData } from "./render.js";
import {
  effectiveItems,
  flushDraft,
  loadAllDesignPictures,
  redraw,
  resolvePictureUrl,
  run,
  ui,
  type OpenDesign,
} from "./store.js";

let fontCssPromise: Promise<string> | null = null;

function loadEmbeddedFontCss(): Promise<string> {
  if (!fontCssPromise) {
    fontCssPromise = import("./font-data.js").then(
      ({ POPPINS_400_WOFF2, POPPINS_600_WOFF2 }) =>
        `@font-face { font-family: "Poppins"; font-style: normal; font-weight: 400; src: url("data:font/woff2;base64,${POPPINS_400_WOFF2}") format("woff2"); }\n` +
        `@font-face { font-family: "Poppins"; font-style: normal; font-weight: 600; src: url("data:font/woff2;base64,${POPPINS_600_WOFF2}") format("woff2"); }`,
    );
  }
  return fontCssPromise;
}

function renderSvgToPngBase64(svg: SVGSVGElement, pxW: number, pxH: number): Promise<string> {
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
        ctx.drawImage(img, 0, 0, pxW, pxH);
        const dataUrl = canvas.toDataURL("image/png");
        const prefix = "data:image/png;base64,";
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
          embedFontCss,
          idPrefix: "png",
        },
      );
      const { width, height } = pngPixelSize(open.state.size, open.state.landscape);
      const base64 = await renderSvgToPngBase64(svg, width, height);
      const saved = await designApi.savePicture(open.sessionId, base64);
      await refreshProjectData().catch(() => undefined);
      setNotice("green", t("posters.pictureSaved", { name: saved.name }));
    } finally {
      ui.exportingPng = false;
    }
  });
}

let printSheet: HTMLElement | null = null;
let dynamicRuleIndex: { sheet: CSSStyleSheet; index: number } | null = null;

function findPostersSheet(): CSSStyleSheet | null {
  for (let i = document.styleSheets.length - 1; i >= 0; i--) {
    const sheet = document.styleSheets[i];
    try {
      if (sheet.href?.includes("posters.css")) return sheet;
    } catch {
      // Skip inaccessible sheets.
    }
  }
  for (let i = document.styleSheets.length - 1; i >= 0; i--) {
    const sheet = document.styleSheets[i];
    try {
      void sheet.cssRules.length;
      return sheet;
    } catch {
      // Skip inaccessible sheets.
    }
  }
  return null;
}

/** Sets `@page posters { size: Wmm Hmm; margin: 0; }` through CSSOM (no inline style HTML). */
export function setPrintPageSize(widthUnits: number, heightUnits: number): void {
  const sheet = findPostersSheet();
  if (!sheet) return;
  if (dynamicRuleIndex && dynamicRuleIndex.sheet === sheet) {
    try {
      sheet.deleteRule(dynamicRuleIndex.index);
    } catch {
      // Rule already gone.
    }
    dynamicRuleIndex = null;
  }
  const wMm = (widthUnits / 10).toFixed(1);
  const hMm = (heightUnits / 10).toFixed(1);
  const rule = `@page posters { size: ${wMm}mm ${hMm}mm; margin: 0; }`;
  try {
    const index = sheet.insertRule(rule, sheet.cssRules.length);
    dynamicRuleIndex = { sheet, index };
  } catch {
    // Fallback to static stylesheet @page rule if browser refuses insertRule.
  }
}

export function clearPrintSheet(): void {
  printSheet?.remove();
  printSheet = null;
}

export function buildPrintPage(page: RenderPageData, idPrefix: string): HTMLElement {
  const section = el("section", "ps-page");
  section.style.width = `${(page.width / 10).toFixed(1)}mm`;
  section.style.height = `${(page.height / 10).toFixed(1)}mm`;
  const { svg } = renderDesignSvg(page, {
    interactive: false,
    pictureUrl: resolvePictureUrl,
    idPrefix,
  });
  section.appendChild(svg);
  return section;
}

export async function mountAndPrint(
  root: HTMLElement,
  widthUnits: number,
  heightUnits: number,
  title: string,
): Promise<void> {
  clearPrintSheet();
  setPrintPageSize(widthUnits, heightUnits);
  document.body.appendChild(root);
  printSheet = root;
  window.addEventListener("afterprint", clearPrintSheet, { once: true });
  setNotice("green", t("posters.pdfHint"));
  await openPrintWindow(title);
}

export function exportPdf(): Promise<void> {
  return run(async () => {
    const open = ui.open;
    if (!open) return;
    if (!(await flushDraft())) return;
    if (!(await loadAllDesignPictures(open))) return;
    const root = el("div", "ps-print");
    const page: RenderPageData = {
      width: open.state.width,
      height: open.state.height,
      background: open.state.background,
      items: effectiveItems(open),
    };
    root.appendChild(buildPrintPage(page, "pdf-0"));
    await mountAndPrint(root, page.width, page.height, open.state.title || open.fileName);
  });
}

export function renderOpenDesignForBulk(open: OpenDesign): RenderPageData {
  return {
    width: open.state.width,
    height: open.state.height,
    background: open.state.background,
    items: effectiveItems(open),
  };
}
