import { button, el } from "../../dom.js";
import { t } from "../../i18n.js";
import { renderApp } from "../../state.js";
import {
  applyDashboard,
  dashStore,
  type ChartDraft,
  type EditorState,
  type FilterDraft,
  type FilterOp,
  type TileDraft,
} from "./store.js";
import type {
  Aggregate,
  Chart,
  ChartKind,
  Dashboard,
  Filter,
  GroupBy,
  Order,
  Test,
  Tile,
} from "./types.js";

const ISO_DATE_RE = /^\d{4}-\d{2}-\d{2}$/;

const AGGREGATES: [Aggregate, string][] = [
  ["sum", "dashboards.aggSum"],
  ["count", "dashboards.aggCount"],
  ["average", "dashboards.aggAverage"],
  ["smallest", "dashboards.aggSmallest"],
  ["largest", "dashboards.aggLargest"],
  ["middle", "dashboards.aggMiddle"],
];

const FILTER_OPS: [FilterOp, string][] = [
  ["equals", "dashboards.opEquals"],
  ["notEquals", "dashboards.opNotEquals"],
  ["oneOf", "dashboards.opOneOf"],
  ["contains", "dashboards.opContains"],
  ["atLeast", "dashboards.opAtLeast"],
  ["atMost", "dashboards.opAtMost"],
  ["between", "dashboards.opBetween"],
  ["dateBetween", "dashboards.opDateBetween"],
];

const CHART_KINDS: [ChartKind, string][] = [
  ["bar", "dashboards.kindBar"],
  ["stackedBar", "dashboards.kindStackedBar"],
  ["line", "dashboards.kindLine"],
  ["area", "dashboards.kindArea"],
  ["pie", "dashboards.kindPie"],
  ["donut", "dashboards.kindDonut"],
  ["scatter", "dashboards.kindScatter"],
];

const GROUP_BYS: [GroupBy, string][] = [
  ["value", "dashboards.groupValue"],
  ["month", "dashboards.groupMonth"],
  ["week", "dashboards.groupWeek"],
];

const ORDERS: [Order, string][] = [
  ["label", "dashboards.orderLabel"],
  ["largest", "dashboards.orderLargest"],
  ["smallest", "dashboards.orderSmallest"],
];

function field(labelText: string, control: HTMLElement): HTMLElement {
  const wrap = el("div", "dash-field");
  const id = control.id || `dash-f-${Math.random().toString(36).slice(2, 8)}`;
  control.id = id;
  const label = el("label", "field-label", labelText);
  label.htmlFor = id;
  wrap.append(label, control);
  return wrap;
}

function makeSelect(
  options: { value: string; label: string }[],
  value: string,
  focusKey: string,
  onChange: (next: string) => void,
): HTMLSelectElement {
  const sel = el("select", "inp");
  sel.dataset.focusKey = focusKey;
  for (const opt of options) {
    const node = el("option", "", opt.label);
    node.value = opt.value;
    sel.appendChild(node);
  }
  sel.value = value;
  sel.addEventListener("change", () => onChange(sel.value));
  return sel;
}

function columnOptions(
  columns: string[],
  current: string,
  emptyLabel?: string,
): { value: string; label: string }[] {
  const out: { value: string; label: string }[] = [];
  if (emptyLabel !== undefined) {
    out.push({ value: "", label: emptyLabel });
  }
  const seen = new Set<string>();
  for (const col of columns) {
    if (seen.has(col)) continue;
    seen.add(col);
    out.push({ value: col, label: col });
  }
  if (current && !seen.has(current)) {
    out.push({ value: current, label: current });
  }
  return out;
}

function makeTextInput(
  value: string,
  placeholder: string,
  focusKey: string,
  onInput: (next: string) => void,
  type: "text" | "number" = "text",
): HTMLInputElement {
  const inp = el("input", "inp");
  inp.type = type;
  if (type === "number") inp.step = "any";
  inp.value = value;
  inp.placeholder = placeholder;
  inp.dataset.focusKey = focusKey;
  inp.addEventListener("input", () => onInput(inp.value));
  return inp;
}

function isValidIsoDate(raw: string): boolean {
  if (!ISO_DATE_RE.test(raw)) return false;
  const [y, m, d] = raw.split("-").map(Number);
  const dt = new Date(Date.UTC(y, m - 1, d));
  return dt.getUTCFullYear() === y && dt.getUTCMonth() === m - 1 && dt.getUTCDate() === d;
}

function submitTile(index: number | null, draft: TileDraft): void {
  const session = dashStore.session;
  if (!session || dashStore.editor?.kind !== "tile") return;
  if (draft.aggregate !== "count" && !draft.column) {
    dashStore.editor.error = t("dashboards.errNeedColumn");
    renderApp();
    return;
  }
  const aggLabel = t(AGGREGATES.find(([a]) => a === draft.aggregate)?.[1] ?? "dashboards.aggCount");
  const title = draft.title.trim() || (draft.column ? `${aggLabel} (${draft.column})` : aggLabel);
  const tile: Tile = {
    title,
    aggregate: draft.aggregate,
    ...(draft.column ? { column: draft.column } : {}),
  };
  const next: Dashboard = structuredClone(session.state.dashboard);
  if (index === null) next.tiles.push(tile);
  else next.tiles[index] = tile;
  void applyDashboard(next).then((ok) => {
    if (ok) {
      dashStore.editor = null;
      renderApp();
    }
  });
}

function buildFilterTest(draft: FilterDraft): { test?: Test; error?: string } {
  switch (draft.op) {
    case "equals":
      return { test: { op: "equals", value: draft.value } };
    case "notEquals":
      return { test: { op: "notEquals", value: draft.value } };
    case "contains":
      return { test: { op: "contains", text: draft.value } };
    case "oneOf": {
      const values = draft.valuesText
        .split(/[\n,]/)
        .map((s) => s.trim())
        .filter((s) => s.length > 0);
      if (values.length === 0) return { error: t("dashboards.errNeedOneOf") };
      return { test: { op: "oneOf", values } };
    }
    case "atLeast": {
      const n = Number(draft.value.trim());
      if (!draft.value.trim() || !Number.isFinite(n)) return { error: t("dashboards.errNeedNumber") };
      return { test: { op: "atLeast", value: n } };
    }
    case "atMost": {
      const n = Number(draft.value.trim());
      if (!draft.value.trim() || !Number.isFinite(n)) return { error: t("dashboards.errNeedNumber") };
      return { test: { op: "atMost", value: n } };
    }
    case "between": {
      const min = Number(draft.min.trim());
      const max = Number(draft.max.trim());
      if (!draft.min.trim() || !draft.max.trim() || !Number.isFinite(min) || !Number.isFinite(max)) {
        return { error: t("dashboards.errNeedNumber") };
      }
      if (min > max) return { error: t("dashboards.errBetweenOrder") };
      return { test: { op: "between", min, max } };
    }
    case "dateBetween": {
      const from = draft.from.trim();
      const to = draft.to.trim();
      if (from && !isValidIsoDate(from)) return { error: t("dashboards.errBadDate") };
      if (to && !isValidIsoDate(to)) return { error: t("dashboards.errBadDate") };
      if (from && to && from > to) return { error: t("dashboards.errDateOrder") };
      return {
        test: {
          op: "dateBetween",
          ...(from ? { from } : {}),
          ...(to ? { to } : {}),
        },
      };
    }
  }
}

function submitFilter(index: number | null, draft: FilterDraft): void {
  const session = dashStore.session;
  if (!session || dashStore.editor?.kind !== "filter") return;
  if (!draft.column) {
    dashStore.editor.error = t("dashboards.errNeedColumn");
    renderApp();
    return;
  }
  const built = buildFilterTest(draft);
  if (!built.test) {
    dashStore.editor.error = built.error ?? t("error.dashboard-invalid");
    renderApp();
    return;
  }
  const filter: Filter = { column: draft.column, test: built.test };
  const next: Dashboard = structuredClone(session.state.dashboard);
  if (index === null) next.filters.push(filter);
  else next.filters[index] = filter;
  void applyDashboard(next).then((ok) => {
    if (ok) {
      dashStore.editor = null;
      renderApp();
    }
  });
}

function submitChart(index: number | null, draft: ChartDraft): void {
  const session = dashStore.session;
  if (!session || dashStore.editor?.kind !== "chart") return;
  let chart: Chart;
  if (draft.kind === "scatter") {
    if (!draft.x || !draft.y) {
      dashStore.editor.error = t("dashboards.errNeedXY");
      renderApp();
      return;
    }
    chart = {
      title: draft.title.trim() || `${draft.x} / ${draft.y}`,
      kind: "scatter",
      x: draft.x,
      y: draft.y,
    };
  } else {
    if (!draft.groupColumn) {
      dashStore.editor.error = t("dashboards.errNeedGroup");
      renderApp();
      return;
    }
    if (draft.measureAggregate !== "count" && !draft.measureColumn) {
      dashStore.editor.error = t("dashboards.errNeedColumn");
      renderApp();
      return;
    }
    if (draft.kind === "stackedBar" && !draft.stack) {
      dashStore.editor.error = t("dashboards.errNeedStack");
      renderApp();
      return;
    }
    const allowStack =
      draft.kind === "stackedBar" || draft.kind === "line" || draft.kind === "area";
    const defaultTitle = draft.measureColumn
      ? `${draft.measureColumn} (${draft.groupColumn})`
      : draft.groupColumn;
    chart = {
      title: draft.title.trim() || defaultTitle,
      kind: draft.kind,
      group: {
        column: draft.groupColumn,
        by: draft.groupBy,
        order: draft.groupBy === "value" ? draft.order : "label",
      },
      measure: {
        aggregate: draft.measureAggregate,
        ...(draft.measureColumn ? { column: draft.measureColumn } : {}),
      },
      ...(allowStack && draft.stack ? { stack: draft.stack } : {}),
    };
  }

  const next: Dashboard = structuredClone(session.state.dashboard);
  if (index === null) next.charts.push(chart);
  else next.charts[index] = chart;
  void applyDashboard(next).then((ok) => {
    if (ok) {
      dashStore.editor = null;
      renderApp();
    }
  });
}

function renderTileForm(
  columns: string[],
  editor: Extract<EditorState, { kind: "tile" }>,
): HTMLElement {
  const form = el("form", "card dash-editor-card dash-no-print");
  form.appendChild(
    el("h3", "card-title", t(editor.index === null ? "dashboards.tileFormAdd" : "dashboards.tileFormEdit")),
  );

  const grid = el("div", "dash-form-grid");
  grid.append(
    field(
      t("dashboards.tileTitleLabel"),
      makeTextInput(
        editor.draft.title,
        t("dashboards.tileTitlePlaceholder"),
        "editor-tile-title",
        (v) => {
          editor.draft.title = v;
        },
      ),
    ),
    field(
      t("dashboards.tileAggLabel"),
      makeSelect(
        AGGREGATES.map(([value, key]) => ({ value, label: t(key) })),
        editor.draft.aggregate,
        "editor-tile-agg",
        (v) => {
          editor.draft.aggregate = v as Aggregate;
          if (editor.draft.aggregate !== "count" && !editor.draft.column) {
            editor.draft.column = columns[0] ?? "";
          }
          editor.error = null;
          dashStore.pendingFocusKey = "editor-tile-agg";
          renderApp();
        },
      ),
    ),
    field(
      t("dashboards.tileColLabel"),
      makeSelect(
        columnOptions(
          columns,
          editor.draft.column,
          editor.draft.aggregate === "count" ? t("dashboards.tileColAllRows") : undefined,
        ),
        editor.draft.column,
        "editor-tile-col",
        (v) => {
          editor.draft.column = v;
          editor.error = null;
        },
      ),
    ),
  );
  form.appendChild(grid);

  if (editor.error) {
    const err = el("div", "note note-amber mt-sm", editor.error);
    err.setAttribute("role", "alert");
    form.appendChild(err);
  }

  const actions = el("div", "btn-row mt-md");
  const submitBtn = button(t("dashboards.apply"), "primary", () => submitTile(editor.index, editor.draft));
  submitBtn.type = "submit";
  actions.append(
    submitBtn,
    button(t("dashboards.cancel"), "outline", () => {
      dashStore.editor = null;
      renderApp();
    }),
  );
  form.appendChild(actions);

  form.addEventListener("submit", (ev) => {
    ev.preventDefault();
    submitTile(editor.index, editor.draft);
  });
  form.addEventListener("keydown", (ev) => {
    if (ev.key === "Escape") {
      dashStore.editor = null;
      renderApp();
    }
  });
  return form;
}

function renderFilterForm(
  columns: string[],
  editor: Extract<EditorState, { kind: "filter" }>,
): HTMLElement {
  const form = el("form", "card dash-editor-card dash-no-print");
  form.appendChild(
    el(
      "h3",
      "card-title",
      t(editor.index === null ? "dashboards.filterFormAdd" : "dashboards.filterFormEdit"),
    ),
  );

  const grid = el("div", "dash-form-grid");
  grid.append(
    field(
      t("dashboards.filterColLabel"),
      makeSelect(
        columnOptions(columns, editor.draft.column),
        editor.draft.column,
        "editor-filter-col",
        (v) => {
          editor.draft.column = v;
          editor.error = null;
        },
      ),
    ),
    field(
      t("dashboards.filterOpLabel"),
      makeSelect(
        FILTER_OPS.map(([value, key]) => ({ value, label: t(key) })),
        editor.draft.op,
        "editor-filter-op",
        (v) => {
          editor.draft.op = v as FilterOp;
          editor.error = null;
          dashStore.pendingFocusKey = "editor-filter-op";
          renderApp();
        },
      ),
    ),
  );

  const op = editor.draft.op;
  if (op === "equals" || op === "notEquals") {
    grid.appendChild(
      field(
        t("dashboards.filterValueLabel"),
        makeTextInput(editor.draft.value, "", "editor-filter-val", (v) => {
          editor.draft.value = v;
        }),
      ),
    );
  } else if (op === "contains") {
    grid.appendChild(
      field(
        t("dashboards.filterTextLabel"),
        makeTextInput(editor.draft.value, "", "editor-filter-val", (v) => {
          editor.draft.value = v;
        }),
      ),
    );
  } else if (op === "atLeast" || op === "atMost") {
    grid.appendChild(
      field(
        t("dashboards.filterValueLabel"),
        makeTextInput(
          editor.draft.value,
          "0",
          "editor-filter-val",
          (v) => {
            editor.draft.value = v;
          },
          "number",
        ),
      ),
    );
  } else if (op === "between") {
    grid.append(
      field(
        t("dashboards.filterMinLabel"),
        makeTextInput(
          editor.draft.min,
          "0",
          "editor-filter-min",
          (v) => {
            editor.draft.min = v;
          },
          "number",
        ),
      ),
      field(
        t("dashboards.filterMaxLabel"),
        makeTextInput(
          editor.draft.max,
          "100",
          "editor-filter-max",
          (v) => {
            editor.draft.max = v;
          },
          "number",
        ),
      ),
    );
  } else if (op === "dateBetween") {
    grid.append(
      field(
        t("dashboards.filterFromLabel"),
        makeTextInput(editor.draft.from, "2026-01-01", "editor-filter-from", (v) => {
          editor.draft.from = v;
        }),
      ),
      field(
        t("dashboards.filterToLabel"),
        makeTextInput(editor.draft.to, "2026-12-31", "editor-filter-to", (v) => {
          editor.draft.to = v;
        }),
      ),
    );
  } else if (op === "oneOf") {
    const area = el("textarea", "inp dash-textarea");
    area.rows = 3;
    area.value = editor.draft.valuesText;
    area.dataset.focusKey = "editor-filter-oneof";
    area.addEventListener("input", () => {
      editor.draft.valuesText = area.value;
    });
    grid.appendChild(field(t("dashboards.filterValuesLabel"), area));
  }

  form.appendChild(grid);

  if (editor.error) {
    const err = el("div", "note note-amber mt-sm", editor.error);
    err.setAttribute("role", "alert");
    form.appendChild(err);
  }

  const actions = el("div", "btn-row mt-md");
  const submitBtn = button(t("dashboards.apply"), "primary", () =>
    submitFilter(editor.index, editor.draft),
  );
  submitBtn.type = "submit";
  actions.append(
    submitBtn,
    button(t("dashboards.cancel"), "outline", () => {
      dashStore.editor = null;
      renderApp();
    }),
  );
  form.appendChild(actions);

  form.addEventListener("submit", (ev) => {
    ev.preventDefault();
    submitFilter(editor.index, editor.draft);
  });
  form.addEventListener("keydown", (ev) => {
    if (ev.key === "Escape") {
      dashStore.editor = null;
      renderApp();
    }
  });
  return form;
}

function renderChartForm(
  columns: string[],
  editor: Extract<EditorState, { kind: "chart" }>,
): HTMLElement {
  const form = el("form", "card dash-editor-card dash-no-print");
  form.appendChild(
    el(
      "h3",
      "card-title",
      t(editor.index === null ? "dashboards.chartFormAdd" : "dashboards.chartFormEdit"),
    ),
  );

  const d = editor.draft;
  const grid = el("div", "dash-form-grid");
  grid.append(
    field(
      t("dashboards.chartTitleLabel"),
      makeTextInput(d.title, t("dashboards.chartTitlePlaceholder"), "editor-chart-title", (v) => {
        d.title = v;
      }),
    ),
    field(
      t("dashboards.chartKindLabel"),
      makeSelect(
        CHART_KINDS.map(([value, key]) => ({ value, label: t(key) })),
        d.kind,
        "editor-chart-kind",
        (v) => {
          d.kind = v as ChartKind;
          if (d.kind === "stackedBar" && !d.stack) {
            d.stack = columns.find((c) => c !== d.groupColumn) ?? columns[0] ?? "";
          }
          editor.error = null;
          dashStore.pendingFocusKey = "editor-chart-kind";
          renderApp();
        },
      ),
    ),
  );

  if (d.kind === "scatter") {
    grid.append(
      field(
        t("dashboards.chartXLabel"),
        makeSelect(columnOptions(columns, d.x), d.x, "editor-chart-x", (v) => {
          d.x = v;
          editor.error = null;
        }),
      ),
      field(
        t("dashboards.chartYLabel"),
        makeSelect(columnOptions(columns, d.y), d.y, "editor-chart-y", (v) => {
          d.y = v;
          editor.error = null;
        }),
      ),
    );
  } else {
    grid.append(
      field(
        t("dashboards.chartGroupColLabel"),
        makeSelect(
          columnOptions(columns, d.groupColumn),
          d.groupColumn,
          "editor-chart-group-col",
          (v) => {
            d.groupColumn = v;
            editor.error = null;
          },
        ),
      ),
      field(
        t("dashboards.chartGroupByLabel"),
        makeSelect(
          GROUP_BYS.map(([value, key]) => ({ value, label: t(key) })),
          d.groupBy,
          "editor-chart-group-by",
          (v) => {
            d.groupBy = v as GroupBy;
            dashStore.pendingFocusKey = "editor-chart-group-by";
            renderApp();
          },
        ),
      ),
    );

    if (d.groupBy === "value") {
      grid.appendChild(
        field(
          t("dashboards.chartOrderLabel"),
          makeSelect(
            ORDERS.map(([value, key]) => ({ value, label: t(key) })),
            d.order,
            "editor-chart-order",
            (v) => {
              d.order = v as Order;
            },
          ),
        ),
      );
    }

    grid.append(
      field(
        t("dashboards.chartMeasureAggLabel"),
        makeSelect(
          AGGREGATES.map(([value, key]) => ({ value, label: t(key) })),
          d.measureAggregate,
          "editor-chart-agg",
          (v) => {
            d.measureAggregate = v as Aggregate;
            if (d.measureAggregate !== "count" && !d.measureColumn) {
              d.measureColumn = columns[0] ?? "";
            }
            editor.error = null;
            dashStore.pendingFocusKey = "editor-chart-agg";
            renderApp();
          },
        ),
      ),
      field(
        t("dashboards.chartMeasureColLabel"),
        makeSelect(
          columnOptions(
            columns,
            d.measureColumn,
            d.measureAggregate === "count" ? t("dashboards.tileColAllRows") : undefined,
          ),
          d.measureColumn,
          "editor-chart-mcol",
          (v) => {
            d.measureColumn = v;
            editor.error = null;
          },
        ),
      ),
    );

    if (d.kind === "stackedBar" || d.kind === "line" || d.kind === "area") {
      grid.appendChild(
        field(
          t("dashboards.chartStackLabel"),
          makeSelect(
            columnOptions(
              columns,
              d.stack,
              d.kind === "stackedBar" ? undefined : t("dashboards.chartStackNone"),
            ),
            d.stack,
            "editor-chart-stack",
            (v) => {
              d.stack = v;
              editor.error = null;
            },
          ),
        ),
      );
    }
  }

  form.appendChild(grid);

  if (editor.error) {
    const err = el("div", "note note-amber mt-sm", editor.error);
    err.setAttribute("role", "alert");
    form.appendChild(err);
  }

  const actions = el("div", "btn-row mt-md");
  const submitBtn = button(t("dashboards.apply"), "primary", () =>
    submitChart(editor.index, editor.draft),
  );
  submitBtn.type = "submit";
  actions.append(
    submitBtn,
    button(t("dashboards.cancel"), "outline", () => {
      dashStore.editor = null;
      renderApp();
    }),
  );
  form.appendChild(actions);

  form.addEventListener("submit", (ev) => {
    ev.preventDefault();
    submitChart(editor.index, editor.draft);
  });
  form.addEventListener("keydown", (ev) => {
    if (ev.key === "Escape") {
      dashStore.editor = null;
      renderApp();
    }
  });
  return form;
}

export function renderActiveEditor(
  columns: string[],
  kind: EditorState["kind"],
): HTMLElement | null {
  const editor = dashStore.editor;
  if (!editor || editor.kind !== kind) return null;
  if (editor.kind === "tile") return renderTileForm(columns, editor);
  if (editor.kind === "filter") return renderFilterForm(columns, editor);
  return renderChartForm(columns, editor);
}
