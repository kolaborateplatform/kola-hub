import { button, clear, el } from "../../dom.js";
import { t } from "../../i18n.js";
import { setNotice } from "../../state.js";
import {
  colToLetters,
  findState,
  getSelectionRange,
  readFilterView,
  sheetsStore,
  sortSelectionBy,
} from "./store.js";
import type { FilterPage, FilterRule, FilterTest, SortKey } from "./types.js";

const MAX_SORT_ROWS = 3;
const PAGE_ROWS = 100;

function select(options: [string, string][], value: string, label: string): HTMLSelectElement {
  const node = el("select", "sh-panel-select");
  node.setAttribute("aria-label", label);
  for (const [v, text] of options) {
    const o = el("option", undefined, text);
    o.value = v;
    node.appendChild(o);
  }
  node.value = value;
  return node;
}

/** A small panel that sorts the selected rows by up to three columns. Starts closed. */
export function createSortPanel(): { node: HTMLElement; toggle: () => void } {
  const node = el("div", "sh-panel");
  node.hidden = true;
  const rows = el("div", "sh-panel-rows");
  const pickers: { col: HTMLSelectElement; order: HTMLSelectElement }[] = [];

  function fill(): void {
    clear(rows);
    pickers.length = 0;
    const range = getSelectionRange();
    const cols: [string, string][] = [];
    for (let c = range.col0; c <= range.col1; c++) cols.push([String(c), colToLetters(c)]);
    for (let i = 0; i < Math.min(MAX_SORT_ROWS, cols.length); i++) {
      const label = t(i === 0 ? "sheets.sortColumn" : "sheets.sortThenColumn");
      const col = select(cols, cols[i][0], label);
      const order = select(
        [
          ["up", t("sheets.sortAscending")],
          ["down", t("sheets.sortDescending")],
        ],
        "up",
        t("sheets.sortOrder"),
      );
      const line = el("div", "sh-panel-row");
      line.append(el("span", "sh-panel-label", label), col, order);
      rows.appendChild(line);
      pickers.push({ col, order });
    }
  }

  const apply = button(t("sheets.sortApply"), "primary", () => {
    const keys: SortKey[] = pickers.map((p) => ({
      col: Number(p.col.value),
      descending: p.order.value === "down",
    }));
    if (new Set(keys.map((k) => k.col)).size !== keys.length) {
      setNotice("amber", t("sheets.sortHint"));
      return;
    }
    void sortSelectionBy(keys).then((ok) => {
      if (ok) node.hidden = true;
    });
  });
  apply.classList.add("sh-btn-sm");
  const close = button(t("sheets.sortClose"), "outline", () => (node.hidden = true));
  close.classList.add("sh-btn-sm");
  node.append(el("p", "sh-panel-hint", t("sheets.sortHint")), rows, el("div", "sh-panel-row"));
  node.lastElementChild?.append(apply, close);

  return {
    node,
    toggle: () => {
      node.hidden = !node.hidden;
      if (!node.hidden) fill();
    },
  };
}

interface Draft {
  col: number;
  kind: FilterTest["test"];
  value: string;
}

function toRule(d: Draft): FilterRule | null {
  switch (d.kind) {
    case "contains":
    case "equals":
      return { col: d.col, test: { test: d.kind, text: d.value } };
    case "greater":
    case "less": {
      const number = Number(d.value);
      if (d.value.trim() === "" || !Number.isFinite(number)) return null;
      return { col: d.col, test: { test: d.kind, number } };
    }
    default:
      return { col: d.col, test: { test: d.kind } };
  }
}

/** A read-only filter view. It never changes the cells, the edit history or the saved file. */
export function createFilterPanel(): { node: HTMLElement; toggle: () => void } {
  const node = el("div", "sh-panel");
  node.hidden = true;
  const rulesBox = el("div", "sh-panel-rows");
  const result = el("div", "sh-filter-result");
  let drafts: Draft[] = [];
  let shown = 0;
  let query: FilterRule[] = [];

  const tests: [string, string][] = [
    ["contains", t("sheets.filterContains")],
    ["equals", t("sheets.filterEquals")],
    ["greater", t("sheets.filterGreater")],
    ["less", t("sheets.filterLess")],
    ["blank", t("sheets.filterBlank")],
    ["notBlank", t("sheets.filterNotBlank")],
  ];

  function columns(): number {
    const info = sheetsStore.session?.state.sheets[sheetsStore.activeSheet];
    return Math.max(1, Math.min(info?.columns ?? 1, 256));
  }

  function drawRules(): void {
    clear(rulesBox);
    const cols: [string, string][] = Array.from({ length: columns() }, (_, c) => [
      String(c),
      colToLetters(c),
    ]);
    drafts.forEach((d, i) => {
      const col = select(cols, String(d.col), t("sheets.filterColumn"));
      col.addEventListener("change", () => (d.col = Number(col.value)));
      const kind = select(tests, d.kind, t("sheets.filterTest"));
      const value = el("input", "sh-panel-input");
      value.type = "text";
      value.value = d.value;
      value.setAttribute("aria-label", t("sheets.filterValue"));
      const needsValue = () => !["blank", "notBlank"].includes(d.kind);
      const sync = () => (value.hidden = !needsValue());
      kind.addEventListener("change", () => {
        d.kind = kind.value as Draft["kind"];
        sync();
      });
      value.addEventListener("input", () => (d.value = value.value));
      sync();
      const remove = button(t("sheets.filterRemoveRule"), "ghost", () => {
        drafts.splice(i, 1);
        drawRules();
      });
      remove.classList.add("sh-btn-sm");
      const line = el("div", "sh-panel-row");
      line.append(col, kind, value, remove);
      rulesBox.appendChild(line);
    });
  }

  async function run(offset: number): Promise<void> {
    const page = await readFilterView({
      header: findState.header,
      rules: query,
      offset,
      count: PAGE_ROWS,
      col0: 0,
      cols: columns(),
    });
    if (!page) return;
    if (offset === 0) shown = 0;
    shown += page.rows.length;
    draw(page, offset === 0);
  }

  function draw(page: FilterPage, fresh: boolean): void {
    if (fresh) clear(result);
    let table = result.querySelector("table");
    if (!table) {
      table = el("table", "sh-filter-table");
      const head = el("tr");
      head.appendChild(el("th", undefined, t("sheets.filterRowNumber")));
      for (let c = 0; c < columns(); c++) {
        head.appendChild(el("th", undefined, colToLetters(c)));
      }
      table.appendChild(el("thead")).appendChild(head);
      table.appendChild(el("tbody"));
      const count = el("p", "sh-panel-hint");
      count.dataset.role = "count";
      result.append(count, table);
      if (page.heading) addRow(table.tBodies[0], page.heading.row, page.heading.cells, true);
    }
    for (const r of page.rows) addRow(table.tBodies[0], r.row, r.cells, false);
    const count = result.querySelector<HTMLElement>("[data-role=count]");
    if (count) {
      count.textContent =
        page.matching === 0
          ? t("sheets.filterNone")
          : t("sheets.filterCount", { shown, total: page.matching });
    }
    result.querySelector(".sh-filter-more")?.remove();
    if (page.offset + page.rows.length < page.matching) {
      const more = button(t("sheets.filterMore"), "outline", () => void run(page.offset + page.rows.length));
      more.classList.add("sh-btn-sm", "sh-filter-more");
      result.appendChild(more);
    }
  }

  function addRow(body: HTMLTableSectionElement, row: number, cells: { text: string }[], head: boolean): void {
    const tr = el("tr", head ? "sh-filter-head" : undefined);
    tr.appendChild(el("td", "sh-filter-num", String(row + 1)));
    for (const c of cells) tr.appendChild(el("td", undefined, c.text));
    body.appendChild(tr);
  }

  const add = button(t("sheets.filterAddRule"), "outline", () => {
    drafts.push({ col: 0, kind: "contains", value: "" });
    drawRules();
  });
  add.classList.add("sh-btn-sm");
  const show = button(t("sheets.filterShow"), "primary", () => {
    const rules = drafts.map(toRule);
    if (rules.some((r) => r === null)) {
      setNotice("amber", t("sheets.filterNeedNumber"));
      return;
    }
    query = rules as FilterRule[];
    clear(result);
    void run(0);
  });
  show.classList.add("sh-btn-sm");
  const close = button(t("sheets.filterClose"), "outline", () => (node.hidden = true));
  close.classList.add("sh-btn-sm");
  const actions = el("div", "sh-panel-row");
  actions.append(add, show, close);
  node.append(el("p", "sh-panel-hint", t("sheets.filterHint")), rulesBox, actions, result);

  return {
    node,
    toggle: () => {
      node.hidden = !node.hidden;
      if (!node.hidden && drafts.length === 0) {
        drafts = [{ col: 0, kind: "contains", value: "" }];
        drawRules();
      }
    },
  };
}
