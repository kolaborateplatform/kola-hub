// Adds a table slide from the numbers of one chart of a saved dashboard. The numbers are copied.
import { button, el } from "../../dom.js";
import { t } from "../../i18n.js";
import { setNotice } from "../../state.js";
import { slidesApi } from "./api.js";
import { flushDraft, redraw, run, slidesError, ui, type OpenDeck } from "./store.js";
import type { ChartChoice, DashboardChoice } from "./types.js";

interface ChartPicker {
  sessionId: string;
  dashboards: DashboardChoice[];
  dashboardId: string;
  charts: ChartChoice[];
  chart: number | null;
  error: string | null;
}

let picker: ChartPicker | null = null;

function mark<T extends HTMLElement>(node: T, key: string): T {
  node.dataset.fk = key;
  return node;
}

/** Forgets the picker when the deck it belongs to is no longer the open one. */
function current(open: OpenDeck): ChartPicker | null {
  if (picker && picker.sessionId !== open.sessionId) picker = null;
  return picker;
}

function openChartPicker(open: OpenDeck): Promise<void> {
  return run(async () => {
    if (!(await flushDraft())) return;
    const dashboards = await slidesApi.dashboards(open.projectId);
    picker = { sessionId: open.sessionId, dashboards, dashboardId: "", charts: [], chart: null, error: null };
    ui.focusKey = "chart-dashboard";
  });
}

function chooseDashboard(open: OpenDeck, id: string): Promise<void> {
  return run(async () => {
    const p = current(open);
    if (!p) return;
    p.dashboardId = id;
    p.chart = null;
    p.error = null;
    p.charts = [];
    if (id !== "") {
      try {
        p.charts = await slidesApi.dashboardCharts(open.projectId, id);
      } catch (err) {
        p.error = slidesError(err);
      }
    }
    ui.focusKey = "chart-chart";
  });
}

function submit(open: OpenDeck): Promise<void> {
  return run(async () => {
    const p = current(open);
    if (!p) return;
    if (p.dashboardId === "" || p.chart === null) {
      p.error = t("slides.chartNeeded");
      ui.focusKey = "chart-dashboard";
      return;
    }
    if (!(await flushDraft())) return;
    try {
      const added = await slidesApi.addChart(open.sessionId, open.projectId, p.dashboardId, p.chart, open.selected);
      open.state = added.state;
      open.selected += 1;
      ui.live = t("slides.chartAdded", { number: open.selected + 1 });
      picker = null;
      ui.focusKey = "strip";
      if (added.notice) setNotice("amber", added.notice);
    } catch (err) {
      p.error = slidesError(err);
      ui.focusKey = "chart-use";
    }
  });
}

function select(label: string, id: string, key: string, options: [string, string][], value: string): HTMLElement {
  const wrap = el("div", "sl-field");
  const lab = el("label", "field-label", label);
  lab.htmlFor = id;
  const box = el("select", "inp");
  box.id = id;
  mark(box, key);
  for (const [v, text] of options) {
    const option = el("option", "", text);
    option.value = v;
    option.selected = v === value;
    box.appendChild(option);
  }
  wrap.append(lab, box);
  return wrap;
}

/** The button that opens the picker, or the picker itself while it is open. */
export function chartSection(open: OpenDeck): HTMLElement {
  const p = current(open);
  if (!p) {
    return mark(button(t("slides.chartAdd"), "outline", () => void openChartPicker(open)), "chart-add");
  }
  const card = el("div", "sl-picker");
  card.appendChild(el("h3", "card-title-sm", t("slides.chartHeading")));
  if (p.dashboards.length === 0) {
    card.appendChild(el("p", "muted", t("slides.chartNone")));
  } else {
    const dashboards: [string, string][] = [["", t("slides.chartPick")], ...p.dashboards.map((d): [string, string] => [d.id, d.name])];
    const dash = select(t("slides.chartDashboard"), "sl-chart-dash", "chart-dashboard", dashboards, p.dashboardId);
    dash.querySelector("select")?.addEventListener("change", (ev) => {
      void chooseDashboard(open, (ev.target as HTMLSelectElement).value);
    });
    card.appendChild(dash);
    if (p.dashboardId !== "") {
      const charts: [string, string][] = [
        ["", t("slides.chartPick")],
        ...p.charts.map((c): [string, string] => [
          String(c.index),
          c.usable ? c.title : `${c.title} ${t("slides.chartNoNumbers")}`,
        ]),
      ];
      const chart = select(t("slides.chartChoose"), "sl-chart-pick", "chart-chart", charts, p.chart === null ? "" : String(p.chart));
      chart.querySelector("select")?.addEventListener("change", (ev) => {
        const value = (ev.target as HTMLSelectElement).value;
        p.chart = value === "" ? null : Number(value);
        p.error = null;
      });
      card.appendChild(chart);
    }
    card.appendChild(el("p", "muted", t("slides.chartCopy")));
  }
  if (p.error) {
    const err = el("div", "note note-amber mt-sm", p.error);
    err.setAttribute("role", "alert");
    card.appendChild(err);
  }
  const row = el("div", "btn-row mt-sm");
  row.append(
    mark(button(t("slides.chartUse"), "primary", () => void submit(open)), "chart-use"),
    button(t("slides.chartCancel"), "outline", () => {
      picker = null;
      ui.focusKey = "chart-add";
      redraw();
    }),
  );
  card.appendChild(row);
  return card;
}
