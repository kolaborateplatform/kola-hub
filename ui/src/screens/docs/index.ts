import { t } from "../../i18n.js";
import type { PaletteCommand } from "../../palette.js";
import { shortcutHint } from "../../shortcuts.js";
import { renderApp, state } from "../../state.js";
import type { ScreenParts } from "../types.js";
import {
  closeDoc,
  exportWord,
  followProject,
  leaveDocs,
  loadRows,
  printDoc,
  redo,
  save,
  scheduleFlush,
  undo,
} from "./actions.js";
import { renderEditor, trackSelection } from "./editor-view.js";
import { renderDocList } from "./list-view.js";
import { restoreSelection, syncFromDom } from "./page.js";
import { store } from "./store.js";

let installed = false;

function install(): void {
  if (installed) return;
  installed = true;
  trackSelection();
  // The app redraws the whole screen, so remember which box had the cursor.
  document.addEventListener("focusin", (ev) => {
    const target = ev.target instanceof HTMLElement ? ev.target : null;
    if (target?.dataset.fk) store.focusKey = target.dataset.fk;
  });
  document.addEventListener("focusout", (ev) => {
    const target = ev.target instanceof HTMLElement ? ev.target : null;
    if (!target?.dataset.fk) return;
    // A redraw also takes focus away. Only a click on empty space counts as leaving.
    setTimeout(() => {
      if (target.isConnected && document.activeElement === document.body && store.focusKey === target.dataset.fk) {
        store.focusKey = null;
      }
    }, 0);
  });
  document.addEventListener("input", (ev) => {
    const target = ev.target;
    if (target instanceof HTMLInputElement && target.dataset.fk && target.type === "text") {
      store.focusRange = [target.selectionStart ?? 0, target.selectionEnd ?? 0];
    }
  });
}

function afterDraw(): void {
  const key = store.focusKey;
  if (!key || state.route !== "docs") return;
  if (key === "editor") {
    if (store.editorEl?.isConnected) restoreSelection();
    return;
  }
  const node = document.querySelector<HTMLElement>(`[data-fk="${key}"]`);
  if (!node) return;
  node.focus({ preventScroll: true });
  if (node instanceof HTMLInputElement && node.type === "text") {
    node.setSelectionRange(store.focusRange[0], store.focusRange[1]);
  }
}

export function renderDocsScreen(): ScreenParts {
  install();
  // What was typed lives in the old page, which is out of the screen by now but still readable.
  syncFromDom();
  followProject();
  if (store.session && store.pendingSet) scheduleFlush();
  const parts = store.session ? renderEditor() : renderDocList();
  if (!store.session && state.activeProject && store.rows === null && !store.loadingRows) {
    void loadRows();
  }
  queueMicrotask(afterDraw);
  return parts;
}

export function leaveDocsScreen(): void {
  leaveDocs();
}

export function docsUndo(): void {
  if (store.session) void undo();
}

export function docsRedo(): void {
  if (store.session) void redo();
}

export function docsCommands(): PaletteCommand[] {
  if (!store.session) return [];
  return [
    { id: "docs-undo", label: t("docs.palUndo"), shortcut: shortcutHint("Z"), run: () => void undo() },
    { id: "docs-redo", label: t("docs.palRedo"), shortcut: shortcutHint("Y"), run: () => void redo() },
    { id: "docs-save", label: t("docs.palSave"), shortcut: shortcutHint("S"), run: () => void save() },
    {
      id: "docs-find",
      label: t("docs.palFind"),
      shortcut: shortcutHint("F"),
      run: () => {
        store.sideTab = "find";
        store.focusKey = "find-q";
        renderApp();
      },
    },
    { id: "docs-export", label: t("docs.palExport"), run: () => void exportWord() },
    { id: "docs-print", label: t("docs.palPrint"), run: () => void printDoc() },
    { id: "docs-close", label: t("docs.palClose"), run: () => void closeDoc() },
  ];
}
