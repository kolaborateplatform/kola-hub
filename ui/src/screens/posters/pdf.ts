// Save as PDF for Posters. The app writes the file; this draws each page at the PNG pixel size, makes a JPEG and
// sends the pages one at a time, so no print window is involved and the page size is exact.
import { t } from "../../i18n.js";
import { refreshProjectData, setNotice } from "../../state.js";
import { designApi } from "./api.js";
import { pngPixelSize } from "./colours.js";
import { loadEmbeddedFontCss, renderSvgToJpegBase64 } from "./export.js";
import { collectPdfPages, type PdfPage } from "./pages.js";
import { renderDesignSvg } from "./render.js";
import {
  copyValue,
  effectiveItems,
  flushDraft,
  loadAllDesignPictures,
  postersError,
  redraw,
  resolvePictureSize,
  resolvePictureUrl,
  run,
  ui,
  type PdfRun,
} from "./store.js";
import type { Colour, ItemView, PageSize } from "./types.js";

/** Makes the items of page `index` from the items of the design as they were when the PDF started. */
export type PageItems = (items: ItemView[], index: number) => ItemView[];

interface PdfSnapshot {
  size: PageSize;
  landscape: boolean;
  width: number;
  height: number;
  background: Colour;
  items: ItemView[];
}

async function drive(job: PdfRun, snap: PdfSnapshot, pageItems: PageItems, pages?: PdfPage[]): Promise<void> {
  let saved = false;
  try {
    const embedFontCss = await loadEmbeddedFontCss();
    const { width, height } = pngPixelSize(snap.size, snap.landscape);
    await designApi.pdfBegin(job.sessionId, job.total);
    for (let i = 0; i < job.total; i++) {
      if (job.cancelled) return;
      const { svg } = renderDesignSvg(
        {
          width: snap.width,
          height: snap.height,
          background: pages?.[i].background ?? snap.background,
          items: pages?.[i].items ?? pageItems(snap.items, i),
        },
        { interactive: false, pictureUrl: resolvePictureUrl, pictureSize: resolvePictureSize, embedFontCss, idPrefix: `pdf-${i}` },
      );
      const page = await renderSvgToJpegBase64(svg, width, height);
      if (job.cancelled) return;
      await designApi.pdfPage(job.sessionId, page);
      job.done = i + 1;
      redraw();
    }
    if (job.cancelled) return;
    job.finishing = true;
    redraw();
    const file = await designApi.pdfFinish(job.sessionId);
    saved = true;
    await refreshProjectData().catch(() => undefined);
    setNotice("green", t("posters.pdfSaved", { name: file.name }));
  } catch (err) {
    if (!job.cancelled) setNotice("red", postersError(err));
  } finally {
    // Whatever stopped the run, the app must not keep a half made PDF.
    if (!saved) await designApi.pdfCancel(job.sessionId).catch(() => undefined);
    if (job.cancelled) setNotice("amber", t("posters.pdfCancelled"));
    if (ui.pdf === job) ui.pdf = null;
    redraw();
  }
}

/** Starts a PDF of `count` pages. Only one runs at a time. The pages are drawn after this returns. */
export function startPdf(count: number, pageItems: PageItems, pages?: PdfPage[]): Promise<void> {
  return run(async () => {
    const open = ui.open;
    if (!open || ui.pdf || count < 1) return;
    if (!(await flushDraft())) return;
    if (!(await loadAllDesignPictures(open))) return;
    // Edits made while the pages are drawn must not reach later pages.
    const snap: PdfSnapshot = {
      size: open.state.size,
      landscape: open.state.landscape,
      width: open.state.width,
      height: open.state.height,
      background: open.state.background,
      items: copyValue(effectiveItems(open)),
    };
    const job: PdfRun = { sessionId: open.sessionId, total: count, done: 0, cancelled: false };
    ui.pdf = job;
    void drive(job, snap, pageItems, pages);
  });
}

/** Saves every page of the design, in order. */
export async function exportPdf(): Promise<void> {
  const got: { pages: PdfPage[] | null } = { pages: null };
  await run(async () => {
    if (ui.open && !ui.pdf) got.pages = await collectPdfPages(ui.open);
  });
  const pages = got.pages;
  if (pages) await startPdf(pages.length, (items) => items, pages);
}
