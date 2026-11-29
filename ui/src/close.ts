// Closing the window without losing typing. The app asks the screens to send whatever is still
// being typed, then tells Rust it is ready. A screen that is slow or fails never holds the window.

import { invoke } from "./api.js";
import { t } from "./i18n.js";
import { setNotice } from "./state.js";

type Flusher = () => Promise<void>;

const ASK_EVENT = "kh-before-close";
const FLUSH_LIMIT_MS = 2000;

const flushers = new Set<Flusher>();
let listening = false;

function withLimit(job: Promise<void>): Promise<void> {
  const limit = new Promise<void>((resolve) => setTimeout(resolve, FLUSH_LIMIT_MS));
  return Promise.race([job, limit]);
}

async function onBeforeClose(): Promise<void> {
  await Promise.all([...flushers].map((f) => withLimit(f().catch(() => undefined))));
  try {
    const notKept = await invoke<string[]>("app_close_ready");
    if (notKept.length > 0) {
      setNotice("amber", t("app.closeNotKept", { names: notKept.join(", ") }));
    }
  } catch {
    // Rust closes the window by itself after a short wait.
  }
}

/** A screen says how to send what it still holds when the window closes. */
export function registerCloseFlusher(flusher: Flusher): void {
  flushers.add(flusher);
}

/** Listens from the start, so a close with nothing to send happens at once. */
export function startCloseListener(): void {
  if (listening) return;
  const listen = window.__TAURI__?.event?.listen;
  if (!listen) return;
  listening = true;
  void listen<null>(ASK_EVENT, () => void onBeforeClose()).catch(() => {
    listening = false;
  });
}
