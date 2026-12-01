// Printing goes through Rust, because `window.print()` does nothing in the macOS web view.
import { invoke } from "./api.js";
import { t } from "./i18n.js";
import { setNotice } from "./state.js";

const PRINT_EXT = /\.(?:md|markdown|docx|khdeck|khslides|khdash|khdesign|csv|xlsx|json)$/i;

function suggestedTitle(raw?: string): string {
  const trimmed = raw?.trim() ?? "";
  if (!trimmed) return "";
  const stripped = trimmed.replace(PRINT_EXT, "").trim();
  return stripped || trimmed;
}

export async function openPrintWindow(title?: string): Promise<void> {
  const previous = document.title;
  const next = suggestedTitle(title);
  if (next) document.title = next;

  let restored = false;
  const restore = (): void => {
    if (restored) return;
    restored = true;
    window.removeEventListener("afterprint", restore);
    window.removeEventListener("focus", restore);
    document.title = previous;
  };

  // Native print sheets may stay open after invoke returns; wait until printing ends when unfocused.
  window.addEventListener("afterprint", restore, { once: true });
  try {
    await invoke<void>("app_print");
  } catch {
    restore();
    setNotice("red", t("app.printFailed"));
    return;
  }
  if (!restored) {
    if (document.hasFocus()) restore();
    else window.addEventListener("focus", restore, { once: true });
  }
}

export function printScreen(title?: string): Promise<void> {
  // A slide or poster print sheet left in the page would hide everything else on paper.
  document.querySelectorAll(".sl-print, .ps-print").forEach((sheet) => sheet.remove());
  return openPrintWindow(title);
}
