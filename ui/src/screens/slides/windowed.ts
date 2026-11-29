// A list that draws only the rows in view, so a long list stays quick on an old laptop.
import { el } from "../../dom.js";

const OVERSCAN = 4;
const FIRST_GUESS = 14;

export interface WindowOptions {
  count: number;
  rowHeight: number;
  role: "listbox" | "list";
  label: string;
  /** Builds row `index`. The helper places it. */
  row: (index: number) => HTMLElement;
  /** Row that must be in view after the list is drawn. */
  ensure: number | null;
  scrollTop: number;
  onScroll: (top: number) => void;
  className?: string;
}

export function windowedList(o: WindowOptions): HTMLElement {
  const box = el("div", `wl ${o.className ?? ""}`.trim());
  box.setAttribute("role", o.role);
  box.setAttribute("aria-label", o.label);
  const inner = el("div", "wl-inner");
  inner.style.height = `${o.count * o.rowHeight}px`;
  box.appendChild(inner);

  let first = -1;
  let last = -1;
  // Rows already drawn stay as they are, so a row that has the keyboard focus keeps it while scrolling.
  const drawn = new Map<number, HTMLElement>();
  const paint = (viewRows: number): void => {
    const top = Math.floor(box.scrollTop / o.rowHeight);
    const from = Math.max(0, top - OVERSCAN);
    const to = Math.min(o.count - 1, top + viewRows + OVERSCAN);
    if (from === first && to === last) return;
    first = from;
    last = to;
    for (const [i, node] of drawn) {
      if (i < from || i > to) {
        node.remove();
        drawn.delete(i);
      }
    }
    for (let i = from; i <= to; i += 1) {
      if (drawn.has(i)) continue;
      const row = o.row(i);
      row.style.position = "absolute";
      row.style.top = `${i * o.rowHeight}px`;
      row.style.height = `${o.rowHeight}px`;
      row.style.left = "0";
      row.style.right = "0";
      inner.appendChild(row);
      drawn.set(i, row);
    }
  };
  const viewRows = (): number => Math.ceil((box.clientHeight || FIRST_GUESS * o.rowHeight) / o.rowHeight);

  paint(FIRST_GUESS);
  box.addEventListener("scroll", () => {
    o.onScroll(box.scrollTop);
    paint(viewRows());
  });

  // Scrolling needs the list to be on the page, so it waits one frame.
  requestAnimationFrame(() => {
    let top = o.scrollTop;
    if (o.ensure !== null) {
      const rowTop = o.ensure * o.rowHeight;
      const height = box.clientHeight;
      if (rowTop < top) top = rowTop;
      else if (rowTop + o.rowHeight > top + height) top = rowTop + o.rowHeight - height;
    }
    box.scrollTop = Math.max(0, top);
    o.onScroll(box.scrollTop);
    paint(viewRows());
  });
  return box;
}
