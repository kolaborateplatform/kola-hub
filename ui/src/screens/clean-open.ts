import { button, el } from "../dom.js";
import { t } from "../i18n.js";
import { navigate, setNotice, showError } from "../state.js";
import type { SavedFile } from "../types.js";

/** The copy that was just saved, so the person can open it in another tool. */
let justSaved: { sessionId: string; file: SavedFile } | null = null;

const ANNOTATE_WAIT_STEP_MS = 50;
const ANNOTATE_WAIT_STEPS = 40;

export function rememberSavedCopy(sessionId: string, file: SavedFile): void {
  justSaved = { sessionId, file };
}

export function forgetSavedCopy(): void {
  justSaved = null;
}

async function openInSheets(fileId: string): Promise<void> {
  navigate("sheets");
  const { openSheetFile } = await import("./sheets/store.js");
  await openSheetFile(fileId);
}

async function openInDashboards(fileId: string): Promise<void> {
  navigate("dashboards");
  const { openDashSource } = await import("./dashboards/store.js");
  await openDashSource(fileId, null);
}

async function openInAnnotate(fileId: string): Promise<void> {
  navigate("annotate");
  const store = await import("./annotate/store.js");
  // The screen opens its own session as it is drawn, so give it a moment.
  for (let i = 0; i < ANNOTATE_WAIT_STEPS && !store.A.sessionId; i++) {
    await new Promise((done) => setTimeout(done, ANNOTATE_WAIT_STEP_MS));
  }
  if (!store.A.sessionId) {
    setNotice("amber", t("clean.openInAnnotateWait"));
    return;
  }
  store.startCreate();
  await store.chooseFile(fileId);
}

function openButton(labelKey: string, fileId: string, open: (id: string) => Promise<void>): HTMLElement {
  return button(t(labelKey), "outline", () => {
    void open(fileId).catch(showError);
  });
}

/** After a save: buttons that open the new copy in Sheets, Dashboards or Annotate. Null when nothing was saved. */
export function renderSavedCopyBar(sessionId: string, onClose: () => void): HTMLElement | null {
  if (!justSaved || justSaved.sessionId !== sessionId) return null;
  const { file } = justSaved;
  const bar = el("div", "card row-between clean-saved-bar");
  bar.setAttribute("role", "group");
  bar.setAttribute("aria-label", t("clean.openAfterSave", { name: file.name }));
  const buttons = el("div", "btn-row");
  buttons.append(
    openButton("clean.openInSheets", file.id, openInSheets),
    openButton("clean.openInDashboards", file.id, openInDashboards),
    openButton("clean.openInAnnotate", file.id, openInAnnotate),
    button(t("clean.openAfterSaveClose"), "ghost", () => {
      forgetSavedCopy();
      onClose();
    }),
  );
  bar.append(el("div", "bold", t("clean.openAfterSave", { name: file.name })), buttons);
  return bar;
}
