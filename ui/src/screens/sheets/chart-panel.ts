import {
  chartFigure,
  renderChart,
  type ChartLabels,
  type ChartSpec,
} from "../../charts/index.js";
import { badge, button, clear, el } from "../../dom.js";
import { t } from "../../i18n.js";
import { downloadChartPng, downloadChartSvg, formatDashValue } from "../dashboards/charts.js";
import {
  addChartFromSelection,
  findState,
  getSelectionRange,
  loadSheetCharts,
  rangeRef,
  removeSheetChart,
} from "./store.js";
import type { SheetChartData, SheetChartKind } from "./types.js";

const CHART_KINDS: [SheetChartKind, string][] = [
  ["bar", "dashboards.kindBar"],
  ["stackedBar", "dashboards.kindStackedBar"],
  ["line", "dashboards.kindLine"],
  ["area", "dashboards.kindArea"],
  ["pie", "dashboards.kindPie"],
  ["donut", "dashboards.kindDonut"],
  ["scatter", "dashboards.kindScatter"],
];

function chartLabels(): ChartLabels {
  return {
    empty: t("dashboards.chartEmptyLabel"),
    other: t("dashboards.chartRoleOther"),
    category: t("dashboards.chartCategoryLabel"),
    value: t("dashboards.chartValueLabel"),
    series: t("dashboards.chartSeriesLabel"),
    share: t("dashboards.chartShareLabel"),
    total: t("dashboards.chartTotalLabel"),
    xAxis: t("dashboards.chartXAxisLabel"),
    yAxis: t("dashboards.chartYAxisLabel"),
  };
}

function toChartSpec(chart: SheetChartData): ChartSpec {
  const fallbackTitle = rangeRef(chart.range);
  const title = chart.title || fallbackTitle;
  const options = {
    title,
    xLabel: chart.xLabel ?? undefined,
    yLabel: chart.yLabel ?? undefined,
    valueFormat: formatDashValue,
    labels: chartLabels(),
  };

  if (chart.kind === "scatter") {
    return {
      kind: "scatter",
      data: {
        series: chart.series.map((s) => ({
          name: s.name,
          points: s.points.map(([x, y]) => ({ x, y })),
        })),
      },
      options,
    };
  }

  if (chart.kind === "pie" || chart.kind === "donut") {
    const first = chart.series[0];
    const slices = chart.categories.map((label, i) => ({
      label,
      value: first?.values[i] ?? 0,
    }));
    return {
      kind: chart.kind,
      data: { slices },
      options,
    };
  }

  return {
    kind: chart.kind,
    data: {
      categories: chart.categories,
      series: chart.series.map((s) => ({
        name: s.name,
        values: s.values.map((v) => (v === null ? Number.NaN : v)),
      })),
    },
    options,
  };
}

export interface SheetChartPanel {
  node: HTMLElement;
  toggle: () => void;
  open: () => void;
  syncSelection: () => void;
  refresh: () => void;
}

/** A collapsible panel for creating, viewing, exporting and removing charts on the active sheet. */
export function createChartPanel(): SheetChartPanel {
  const node = el("div", "sh-panel sh-chart-panel");
  node.hidden = true;

  const rangeBadge = el("span", "sh-panel-label");
  const kindSelect = el("select", "sh-select");
  kindSelect.setAttribute("aria-label", t("sheets.chartKindLabel"));
  for (const [kind, labelKey] of CHART_KINDS) {
    const opt = el("option", undefined, t(labelKey));
    opt.value = kind;
    kindSelect.appendChild(opt);
  }

  const titleInput = el("input", "sh-find-inp sh-chart-title-inp");
  titleInput.type = "text";
  titleInput.maxLength = 200;
  titleInput.placeholder = t("sheets.chartTitlePlaceholder");
  titleInput.setAttribute("aria-label", t("sheets.chartTitleLabel"));

  const headerWrap = el("label", "sh-check");
  const headerCheck = el("input");
  headerCheck.type = "checkbox";
  headerCheck.checked = findState.header;
  headerWrap.append(headerCheck, el("span", "", t("sheets.chartHeader")));

  const list = el("div", "sh-chart-list");
  let refreshGen = 0;

  function syncSelection(): void {
    rangeBadge.textContent = t("sheets.chartRange", { range: rangeRef(getSelectionRange()) });
  }

  async function refresh(): Promise<void> {
    if (node.hidden) return;
    const gen = ++refreshGen;
    const charts = await loadSheetCharts();
    if (gen !== refreshGen || !charts) return;
    draw(charts);
  }

  function draw(charts: SheetChartData[]): void {
    clear(list);
    if (charts.length === 0) {
      list.appendChild(el("p", "sh-panel-hint", t("sheets.chartEmpty")));
      return;
    }

    for (const chart of charts) {
      const card = el("article", "card sh-chart-card");
      const head = el("div", "sh-chart-card-head");
      const titleText = chart.title || rangeRef(chart.range);
      const left = el("div", "row-gap-sm min-w-0 grow");
      left.append(el("h3", "card-title-sm truncate", titleText), badge(rangeRef(chart.range), "grey"));

      const controls = el("div", "btn-row-tight");
      let renderedSvg: SVGSVGElement | null = null;
      let spec: ChartSpec | null = null;
      if (!chart.error) {
        spec = toChartSpec(chart);
        renderedSvg = renderChart(spec);
        const pngBtn = button(
          t("dashboards.chartSavePng"),
          "ghost",
          () => {
            if (renderedSvg) void downloadChartPng(renderedSvg, titleText);
          },
          "image",
        );
        pngBtn.classList.add("sh-btn-sm");
        const svgBtn = button(t("dashboards.chartSaveSvg"), "ghost", () => {
          if (renderedSvg) void downloadChartSvg(renderedSvg, titleText);
        });
        svgBtn.classList.add("sh-btn-sm");
        controls.append(pngBtn, svgBtn);
      }

      const removeBtn = button(t("sheets.chartRemove"), "ghost", () => {
        void removeSheetChart(chart.id).then((ok) => {
          if (ok) void refresh();
        });
      });
      removeBtn.classList.add("sh-btn-sm");
      controls.appendChild(removeBtn);

      head.append(left, controls);
      card.appendChild(head);

      if (chart.error) {
        card.appendChild(el("div", "note note-amber mt-sm", chart.error));
      } else if (renderedSvg && spec) {
        const wrap = el("div", "sh-chart-wrap");
        wrap.appendChild(chartFigure(renderedSvg, spec));
        card.appendChild(wrap);
      }

      const notes: string[] = [];
      if (chart.truncatedSeries > 0) {
        notes.push(t("sheets.chartTruncatedSeries", undefined, chart.truncatedSeries));
      }
      if (chart.skippedNonNumbers > 0) {
        notes.push(t("sheets.chartSkippedValues", undefined, chart.skippedNonNumbers));
      }
      if (notes.length > 0) {
        const foot = el("div", "sh-chart-notes");
        for (const text of notes) foot.appendChild(el("span", "muted", text));
        card.appendChild(foot);
      }

      list.appendChild(card);
    }
  }

  const addBtn = button(t("sheets.chartAdd"), "primary", () => {
    void addChartFromSelection(
      kindSelect.value as SheetChartKind,
      headerCheck.checked,
      titleInput.value,
    ).then((ok) => {
      if (ok) {
        titleInput.value = "";
        void refresh();
      }
    });
  });
  addBtn.classList.add("sh-btn-sm");

  const closeBtn = button(t("sheets.chartClose"), "outline", () => {
    node.hidden = true;
  });
  closeBtn.classList.add("sh-btn-sm");

  const formRow = el("div", "sh-panel-row");
  formRow.append(rangeBadge, kindSelect, titleInput, headerWrap, addBtn, closeBtn);
  node.append(el("p", "sh-panel-hint", t("sheets.chartHint")), formRow, list);

  function open(): void {
    node.hidden = false;
    syncSelection();
    void refresh();
  }

  return {
    node,
    open,
    toggle: () => {
      if (node.hidden) open();
      else node.hidden = true;
    },
    syncSelection,
    refresh: () => {
      void refresh();
    },
  };
}
