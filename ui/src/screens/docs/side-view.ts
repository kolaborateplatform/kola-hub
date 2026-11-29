// The panel beside the page: the outline of headings, and find and replace.

import { clear, el } from "../../dom.js";
import { t } from "../../i18n.js";
import { renderApp } from "../../state.js";
import {
  goToOutline,
  hooks,
  replaceAll,
  replaceOne,
  runFind,
  scheduleFind,
  selectMatch,
} from "./actions.js";
import { store, type SideTab } from "./store.js";
import { windowedList } from "./windowed.js";

const OUTLINE_ROW = 32;
const MATCH_ROW = 52;
const MAX_MATCHES = 10_000;

let outlineHost: HTMLElement | null = null;
let resultsHost: HTMLElement | null = null;
let findButtons: HTMLButtonElement[] = [];

function paintOutline(): void {
  if (!outlineHost) return;
  clear(outlineHost);
  const entries = store.state?.outline ?? [];
  if (entries.length === 0) {
    outlineHost.appendChild(el("p", "muted", t("docs.outlineEmpty")));
    return;
  }
  const list = windowedList(
    "outline",
    entries,
    OUTLINE_ROW,
    (entry) => {
      const row = el("button", "docs-outline-row");
      row.type = "button";
      row.style.paddingLeft = `${8 + (Math.min(entry.level, 6) - 1) * 14}px`;
      row.title = t("docs.outlineLevel", { level: entry.level });
      row.textContent = entry.text === "" ? "-" : entry.text;
      row.addEventListener("click", () => goToOutline(entry.block));
      return row;
    },
    "docs-side-list",
  );
  outlineHost.appendChild(list.host);
}

function paintResults(): void {
  if (!resultsHost) return;
  const f = store.find;
  const current = f.searched === f.query && f.query !== "";
  const status = el("p", "muted docs-find-status");
  status.setAttribute("role", "status");
  if (f.message) status.textContent = f.message;
  else if (current) {
    status.textContent =
      f.matches.length === 0 ? t("docs.findNone") : t("docs.findCount", undefined, f.matches.length);
  }
  const hadFocus = resultsHost.contains(document.activeElement) ? (document.activeElement as HTMLElement).dataset.row : undefined;
  clear(resultsHost);
  resultsHost.appendChild(status);
  if (current && f.matches.length >= MAX_MATCHES) {
    resultsHost.appendChild(el("p", "muted", t("docs.findTooMany", { count: MAX_MATCHES })));
  }
  const have = current && f.matches.length > 0;
  for (const btn of findButtons) btn.disabled = !have && btn.dataset.needs === "match";
  if (!have) return;
  const list = windowedList(
    "matches",
    f.matches,
    MATCH_ROW,
    (match, index) => {
      const row = el("button", index === f.selected ? "docs-match-row selected" : "docs-match-row");
      row.type = "button";
      row.setAttribute("aria-label", t("docs.findMatch", { n: index + 1, block: match.block + 1 }));
      row.textContent = match.context;
      row.addEventListener("click", () => selectMatch(index));
      return row;
    },
    "docs-side-list",
  );
  resultsHost.appendChild(list.host);
  if (f.selected >= 0) list.reveal(f.selected);
  if (hadFocus !== undefined) list.host.querySelector<HTMLElement>(`[data-row="${hadFocus}"]`)?.focus({ preventScroll: true });
}

function checkbox(label: string, value: boolean, set: (v: boolean) => void, key: string): HTMLElement {
  const row = el("label", "check-row");
  const box = el("input");
  box.type = "checkbox";
  box.checked = value;
  box.dataset.fk = key;
  box.addEventListener("change", () => {
    set(box.checked);
    void runFind();
  });
  row.append(box, el("span", "", label));
  return row;
}

function field(label: string, value: string, key: string, set: (v: string) => void): HTMLElement {
  const wrap = el("div");
  const id = `docs-${key}`;
  const lab = el("label", "field-label", label);
  lab.htmlFor = id;
  const input = el("input", "inp");
  input.type = "text";
  input.id = id;
  input.value = value;
  input.dataset.fk = key;
  input.addEventListener("input", () => {
    set(input.value);
    if (key === "find-q") scheduleFind();
  });
  input.addEventListener("keydown", (ev) => {
    if (ev.key !== "Enter" || key !== "find-q") return;
    ev.preventDefault();
    const f = store.find;
    if (f.searched === f.query && f.matches.length > 0) selectMatch(f.selected + (ev.shiftKey ? -1 : 1));
    else void runFind();
  });
  wrap.append(lab, input);
  return wrap;
}

function findPanel(): HTMLElement {
  const f = store.find;
  const panel = el("div", "docs-find");
  panel.append(
    field(t("docs.findLabel"), f.query, "find-q", (v) => {
      f.query = v;
    }),
    field(t("docs.replaceLabel"), f.replace, "find-r", (v) => {
      f.replace = v;
    }),
    checkbox(t("docs.matchCase"), f.matchCase, (v) => (f.matchCase = v), "find-case"),
    checkbox(t("docs.wholeWord"), f.wholeWord, (v) => (f.wholeWord = v), "find-word"),
  );
  const make = (label: string, run: () => void, needsMatch: boolean): HTMLButtonElement => {
    const b = el("button", "docs-tb", label);
    b.type = "button";
    if (needsMatch) b.dataset.needs = "match";
    b.addEventListener("click", run);
    return b;
  };
  findButtons = [
    make(t("docs.findPrev"), () => selectMatch(f.selected - 1), true),
    make(t("docs.findNext"), () => selectMatch(f.selected + 1), true),
    make(t("docs.replaceOne"), () => void replaceOne(), true),
    make(t("docs.replaceAll"), () => void replaceAll(), true),
  ];
  const row = el("div", "docs-find-buttons");
  row.append(...findButtons);
  panel.appendChild(row);
  resultsHost = el("div", "docs-results");
  panel.appendChild(resultsHost);
  return panel;
}

export function renderSide(): HTMLElement {
  const side = el("aside", "docs-side");
  side.setAttribute("aria-label", t("docs.sideLabel"));
  const tabs = el("div", "clean-tabs");
  tabs.setAttribute("role", "tablist");
  const items: [SideTab, string][] = [
    ["outline", "docs.tabOutline"],
    ["find", "docs.tabFind"],
  ];
  for (const [id, key] of items) {
    const active = store.sideTab === id;
    const btn = el("button", active ? "tab-btn active" : "tab-btn", t(key));
    btn.type = "button";
    btn.setAttribute("role", "tab");
    btn.setAttribute("aria-selected", String(active));
    btn.addEventListener("click", () => {
      store.sideTab = id;
      store.focusKey = id === "find" ? "find-q" : null;
      renderApp();
    });
    tabs.appendChild(btn);
  }
  side.appendChild(tabs);

  outlineHost = null;
  resultsHost = null;
  if (store.sideTab === "outline") {
    outlineHost = el("div", "docs-outline");
    side.appendChild(outlineHost);
  } else {
    side.appendChild(findPanel());
  }
  hooks.outline = paintOutline;
  hooks.results = paintResults;
  paintOutline();
  paintResults();
  return side;
}
