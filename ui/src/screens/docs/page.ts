// Drawing the document into the editable page, and keeping the caret and pictures in order.

import { t } from "../../i18n.js";
import { docsApi } from "./api.js";
import { parseEditor, renderBlocks, writeSelection } from "./model.js";
import { store } from "./store.js";

const pictureUrls = new Map<string, Promise<string | null>>();

export function forgetPictures(): void {
  pictureUrls.clear();
}

function pictureUrl(name: string): Promise<string | null> {
  const session = store.session;
  if (!session) return Promise.resolve(null);
  const key = `${session.sessionId}|${name}`;
  let found = pictureUrls.get(key);
  if (!found) {
    found = docsApi
      .pictureData(session.sessionId, name)
      .then((data) => `data:${data.mime};base64,${data.base64}`)
      .catch(() => null);
    pictureUrls.set(key, found);
  }
  return found;
}

function hydratePictures(root: HTMLElement): void {
  for (const figure of Array.from(root.querySelectorAll<HTMLElement>("figure.docs-figure"))) {
    const img = figure.querySelector("img");
    if (!img) continue;
    void pictureUrl(figure.dataset.name ?? "").then((url) => {
      if (url) {
        img.src = url;
        return;
      }
      img.remove();
      if (!figure.querySelector(".docs-picture-missing")) {
        figure.insertBefore(
          Object.assign(document.createElement("div"), {
            className: "docs-picture-missing",
            textContent: t("docs.pictureMissing"),
          }),
          figure.firstChild,
        );
      }
    });
  }
}

export function applyHit(): void {
  const root = store.editorEl;
  if (!root) return;
  for (const hit of Array.from(root.querySelectorAll(".docs-hit"))) hit.classList.remove("docs-hit");
  if (store.hitBlock === null) return;
  const node = root.childNodes[store.hitBlock];
  if (node instanceof HTMLElement) node.classList.add("docs-hit");
}

/** Redraw the page from the stored document. */
export function fillEditor(): void {
  const root = store.editorEl;
  if (!root) return;
  renderBlocks(root, store.doc, t("docs.pageBreakLabel"), t("docs.pictureCaption"));
  store.domDirty = false;
  hydratePictures(root);
  applyHit();
}

/** Read the page into the stored document. The page may already be out of the screen: that still works. */
export function syncFromDom(): void {
  if (!store.editorEl || !store.domDirty) return;
  store.doc = parseEditor(store.editorEl);
  store.domDirty = false;
  store.pendingSet = true;
}

export function restoreSelection(): void {
  const root = store.editorEl;
  if (!root) return;
  root.focus({ preventScroll: true });
  if (store.selection) writeSelection(root, store.selection);
}

export function goToPage(index: number, moveCaret: boolean): void {
  const root = store.editorEl;
  if (!root) return;
  const node = root.childNodes[Math.min(index, root.childNodes.length - 1)];
  if (!(node instanceof HTMLElement)) return;
  store.hitBlock = index;
  applyHit();
  node.scrollIntoView({ block: "center" });
  if (moveCaret) {
    root.focus({ preventScroll: true });
    store.selection = { anchor: { block: index, offset: 0 }, focus: { block: index, offset: 0 } };
    writeSelection(root, store.selection);
  }
}
