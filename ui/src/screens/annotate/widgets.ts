// Small form pieces shared by the Annotate views. Each one writes to the store as the person types, so a
// redraw never loses anything, and remembers where the cursor was.
import { el } from "../../dom.js";
import { t } from "../../i18n.js";
import { A } from "./store.js";

function remember(node: HTMLInputElement | HTMLTextAreaElement, id: string): void {
  A.focus = { id, start: node.selectionStart, end: node.selectionEnd };
}

export function textField(
  id: string,
  label: string,
  value: string,
  onInput: (v: string) => void,
  opts: { multiline?: boolean; placeholder?: string; hint?: string } = {},
): HTMLElement {
  const wrap = el("div", "an-field");
  const lab = el("label", "field-label", label);
  lab.htmlFor = `an-${id}`;
  const input = opts.multiline ? el("textarea", "inp an-notes") : el("input", "inp");
  input.id = `an-${id}`;
  input.dataset.fid = id;
  input.value = value;
  if (opts.placeholder) input.placeholder = opts.placeholder;
  input.addEventListener("input", () => {
    onInput(input.value);
    remember(input, id);
  });
  for (const ev of ["keyup", "click", "focus"] as const) {
    input.addEventListener(ev, () => remember(input, id));
  }
  wrap.append(lab, input);
  if (opts.hint) wrap.appendChild(el("p", "muted", opts.hint));
  return wrap;
}

export function checkField(
  id: string,
  label: string,
  checked: boolean,
  onChange: (v: boolean) => void,
  disabled = false,
): HTMLElement {
  const row = el("label", "check-row");
  const box = el("input");
  box.type = "checkbox";
  box.checked = checked;
  box.disabled = disabled;
  box.dataset.fid = id;
  box.addEventListener("change", () => {
    A.focus = { id, start: null, end: null };
    onChange(box.checked);
  });
  box.addEventListener("focus", () => {
    A.focus = { id, start: null, end: null };
  });
  row.append(box, el("span", "", label));
  return row;
}

export function selectField(
  id: string,
  label: string,
  options: { value: string; text: string }[],
  value: string,
  onChange: (v: string) => void,
): HTMLElement {
  const wrap = el("div", "an-field");
  const lab = el("label", "field-label", label);
  lab.htmlFor = `an-${id}`;
  const sel = el("select", "inp");
  sel.id = `an-${id}`;
  sel.dataset.fid = id;
  for (const o of options) {
    const opt = el("option", "", o.text);
    opt.value = o.value;
    sel.appendChild(opt);
  }
  sel.value = value;
  sel.addEventListener("change", () => {
    A.focus = { id, start: null, end: null };
    onChange(sel.value);
  });
  sel.addEventListener("focus", () => {
    A.focus = { id, start: null, end: null };
  });
  wrap.append(lab, sel);
  return wrap;
}

/** Puts the cursor and scroll position back after the app redraws the screen. */
export function restoreAfterDraw(): void {
  requestAnimationFrame(() => {
    const body = document.querySelector<HTMLElement>(".page-body");
    if (body) {
      const top = A.scroll[A.tab];
      if (top !== undefined) body.scrollTop = top;
      if (!body.dataset.anScroll) {
        body.dataset.anScroll = "1";
        body.addEventListener("scroll", () => {
          A.scroll[A.tab] = body.scrollTop;
        });
      }
    }
    const focus = A.focus;
    if (!focus) return;
    const target = document.querySelector<HTMLInputElement>(`[data-fid="${focus.id}"]`);
    if (!target || document.activeElement === target) return;
    target.focus();
    if (focus.start !== null && focus.end !== null && "setSelectionRange" in target) {
      try {
        target.setSelectionRange(focus.start, focus.end);
      } catch {
        // Checkboxes and menus have no cursor.
      }
    }
  });
}

export function labelNames(keys: number[], labels: { key: number; name: string }[]): string {
  if (keys.length === 0) return t("annotate.noLabel");
  return keys
    .map((k) => labels.find((l) => l.key === k)?.name ?? String(k))
    .join(", ");
}
