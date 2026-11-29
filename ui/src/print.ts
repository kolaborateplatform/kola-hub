// Printing goes through Rust, because `window.print()` does nothing in the macOS web view.
import { invoke } from "./api.js";
import { t } from "./i18n.js";
import { setNotice } from "./state.js";

export async function openPrintWindow(): Promise<void> {
  try {
    await invoke<void>("app_print");
  } catch {
    setNotice("red", t("app.printFailed"));
  }
}

export function printScreen(): Promise<void> {
  // A slide print sheet left in the page would hide everything else on paper.
  document.querySelectorAll(".sl-print").forEach((sheet) => sheet.remove());
  return openPrintWindow();
}
