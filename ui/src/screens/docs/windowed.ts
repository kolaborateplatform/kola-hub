// A list that draws only the rows in view, so ten thousand matches stay quick. Scroll position
// is kept in the store under `key`, so a redraw puts it back.

import { el } from "../../dom.js";
import { store } from "./store.js";

const OVERSCAN = 6;
const FALLBACK_HEIGHT = 320;

export interface Windowed {
  host: HTMLElement;
  /** Scroll so row `index` is visible. */
  reveal: (index: number) => void;
}

export function windowedList<T>(
  key: string,
  items: T[],
  rowHeight: number,
  drawRow: (item: T, index: number) => HTMLElement,
  className = "",
): Windowed {
  const host = el("div", `docs-window ${className}`.trim());
  const spacer = el("div", "docs-window-spacer");
  spacer.style.height = `${items.length * rowHeight}px`;
  host.appendChild(spacer);

  let frame = 0;
  let restored = false;
  const paint = (): void => {
    frame = 0;
    if (!restored && host.isConnected) {
      restored = true;
      host.scrollTop = store.scroll[key] ?? 0;
    }
    const height = host.clientHeight || FALLBACK_HEIGHT;
    const first = Math.max(0, Math.floor(host.scrollTop / rowHeight) - OVERSCAN);
    const last = Math.min(items.length, Math.ceil((host.scrollTop + height) / rowHeight) + OVERSCAN);
    const focused = host.contains(document.activeElement) ? document.activeElement : null;
    const keep = focused instanceof HTMLElement ? focused.dataset.row : undefined;
    spacer.textContent = "";
    for (let i = first; i < last; i++) {
      const row = drawRow(items[i], i);
      row.dataset.row = String(i);
      row.style.position = "absolute";
      row.style.top = `${i * rowHeight}px`;
      row.style.height = `${rowHeight}px`;
      row.style.left = "0";
      row.style.right = "0";
      spacer.appendChild(row);
    }
    if (keep !== undefined) {
      const again = spacer.querySelector<HTMLElement>(`[data-row="${keep}"]`);
      if (again && document.activeElement !== again) again.focus({ preventScroll: true });
    }
  };
  const schedule = (): void => {
    if (frame === 0) frame = requestAnimationFrame(paint);
  };

  host.addEventListener("scroll", () => {
    store.scroll[key] = host.scrollTop;
    schedule();
  });
  paint();
  // The list is not in the page yet, so its height is unknown until the next frame.
  schedule();

  return {
    host,
    reveal: (index: number) => {
      const height = host.clientHeight || FALLBACK_HEIGHT;
      const top = index * rowHeight;
      if (top < host.scrollTop) host.scrollTop = top;
      else if (top + rowHeight > host.scrollTop + height) host.scrollTop = top + rowHeight - height;
      store.scroll[key] = host.scrollTop;
      paint();
    },
  };
}
