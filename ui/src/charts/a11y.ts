import { prepareSlices } from "./radial.js";
import { formatCompact } from "./svg.js";
import { resolveLabels, type ChartSpec } from "./types.js";

function cell(tag: "th" | "td", text: string, scope?: "col" | "row"): HTMLTableCellElement {
  const node = document.createElement(tag);
  if (scope) {
    node.scope = scope;
  }
  node.textContent = text;
  return node;
}

/**
 * Builds a semantic HTML table of the chart's underlying values for screen readers.
 * Untruncated labels are always preserved here even when visual SVG labels are shortened.
 */
export function chartDataTable(spec: ChartSpec): HTMLTableElement {
  const labels = resolveLabels(spec.options.labels);
  const formatVal = spec.options.valueFormat ?? formatCompact;

  const table = document.createElement("table");
  table.className = "kh-chart-sr-table";

  const caption = document.createElement("caption");
  caption.textContent = spec.options.title;
  table.appendChild(caption);

  const thead = document.createElement("thead");
  const headRow = document.createElement("tr");
  const tbody = document.createElement("tbody");

  if (spec.kind === "pie" || spec.kind === "donut") {
    const prepared = prepareSlices(spec.data, labels.other);
    headRow.appendChild(cell("th", labels.category, "col"));
    headRow.appendChild(cell("th", labels.value, "col"));
    headRow.appendChild(cell("th", labels.share, "col"));
    thead.appendChild(headRow);

    if (prepared.slices.length === 0) {
      const tr = document.createElement("tr");
      const td = cell("td", labels.empty);
      td.colSpan = 3;
      tr.appendChild(td);
      tbody.appendChild(tr);
    } else {
      for (const slice of prepared.slices) {
        const pct = prepared.total > 0 ? `${Math.round((slice.value / prepared.total) * 100)}%` : "0%";
        const tr = document.createElement("tr");
        tr.appendChild(cell("th", slice.label, "row"));
        tr.appendChild(cell("td", formatVal(slice.value)));
        tr.appendChild(cell("td", pct));
        tbody.appendChild(tr);
      }
    }
  } else if (spec.kind === "scatter") {
    const xHeading = spec.options.xLabel ?? labels.xAxis;
    const yHeading = spec.options.yLabel ?? labels.yAxis;
    headRow.appendChild(cell("th", labels.series, "col"));
    headRow.appendChild(cell("th", labels.category, "col"));
    headRow.appendChild(cell("th", xHeading, "col"));
    headRow.appendChild(cell("th", yHeading, "col"));
    thead.appendChild(headRow);

    let rowCount = 0;
    for (let sIdx = 0; sIdx < spec.data.series.length; sIdx++) {
      const s = spec.data.series[sIdx];
      const sName = s.name || `${labels.series} ${sIdx + 1}`;
      for (let i = 0; i < s.points.length; i++) {
        const pt = s.points[i];
        if (!Number.isFinite(pt.x) || !Number.isFinite(pt.y)) {
          continue;
        }
        const tr = document.createElement("tr");
        tr.appendChild(cell("th", sName, "row"));
        tr.appendChild(cell("td", pt.label ?? String(i + 1)));
        tr.appendChild(cell("td", formatVal(pt.x)));
        tr.appendChild(cell("td", formatVal(pt.y)));
        tbody.appendChild(tr);
        rowCount += 1;
      }
    }
    if (rowCount === 0) {
      const tr = document.createElement("tr");
      const td = cell("td", labels.empty);
      td.colSpan = 4;
      tr.appendChild(td);
      tbody.appendChild(tr);
    }
  } else {
    const catHeading = spec.options.xLabel ?? labels.category;
    headRow.appendChild(cell("th", catHeading, "col"));
    for (let sIdx = 0; sIdx < spec.data.series.length; sIdx++) {
      const sName = spec.data.series[sIdx].name || `${labels.series} ${sIdx + 1}`;
      headRow.appendChild(cell("th", sName, "col"));
    }
    thead.appendChild(headRow);

    if (spec.data.categories.length === 0 || spec.data.series.length === 0) {
      const tr = document.createElement("tr");
      const td = cell("td", labels.empty);
      td.colSpan = Math.max(1, spec.data.series.length + 1);
      tr.appendChild(td);
      tbody.appendChild(tr);
    } else {
      for (let c = 0; c < spec.data.categories.length; c++) {
        const tr = document.createElement("tr");
        tr.appendChild(cell("th", spec.data.categories[c], "row"));
        for (const s of spec.data.series) {
          const v = s.values[c];
          tr.appendChild(cell("td", Number.isFinite(v) ? formatVal(v) : "-"));
        }
        tbody.appendChild(tr);
      }
    }
  }

  table.appendChild(thead);
  table.appendChild(tbody);
  return table;
}

/**
 * Wraps a chart SVG with its screen-reader data table in a `<figure>`.
 */
export function chartFigure(svg: SVGSVGElement, spec: ChartSpec): HTMLElement {
  const figure = document.createElement("figure");
  figure.className = "kh-chart-figure";
  figure.appendChild(svg);
  figure.appendChild(chartDataTable(spec));
  return figure;
}
