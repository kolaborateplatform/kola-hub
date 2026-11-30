// Printing draws every slide on its own page through the system print window.
import { el } from "../../dom.js";
import { t } from "../../i18n.js";
import { openPrintWindow } from "../../print.js";
import { loadSlidePictures, slideLook } from "./store.js";
import { slideElement } from "./slideview.js";
import type { SlideView } from "./types.js";

let sheet: HTMLElement | null = null;

function remove(): void {
  sheet?.remove();
  sheet = null;
}

export async function printSlides(views: SlideView[], title?: string): Promise<void> {
  // Printing happens at once, so the pictures must be there before the pages are drawn.
  await loadSlidePictures(views);
  remove();
  const root = el("div", "sl-print");
  views.forEach((view, i) => {
    const page = el("section", "sl-page");
    page.setAttribute("aria-label", t("slides.printTitle", { number: i + 1 }));
    page.appendChild(
      slideElement(view.slide, view.fit, slideLook(view)),
    );
    root.appendChild(page);
  });
  document.body.appendChild(root);
  sheet = root;
  window.addEventListener("afterprint", remove, { once: true });
  await openPrintWindow(title);
}
