import {
  appendSeriesPatterns,
  buildSeriesPalette,
  resolveBrandTokens,
  seriesStyleAt,
} from "./palette.js";
import {
  appendTitle,
  createChartRoot,
  drawEmptyState,
  drawHeader,
  formatCompact,
  nextChartId,
  svgEl,
  truncateLabel,
} from "./svg.js";
import {
  DEFAULT_CHART_HEIGHT,
  DEFAULT_CHART_WIDTH,
  resolveLabels,
  type ChartOptions,
  type PieChartData,
  type SliceDatum,
} from "./types.js";

const DEFAULT_MAX_SLICES = 8;

export interface GroupedSlices {
  slices: SliceDatum[];
  total: number;
  groupedCount: number;
  skippedCount: number;
}

/**
 * Filters out non-finite or non-positive slices and groups tail slices beyond maxSlices
 * into a single "Other" slice so large category counts (e.g. 500) stay legible.
 */
export function prepareSlices(
  data: PieChartData,
  otherLabel: string,
): GroupedSlices {
  const valid: SliceDatum[] = [];
  let skippedCount = 0;

  for (const s of data.slices) {
    if (Number.isFinite(s.value) && s.value > 0) {
      valid.push({ label: s.label, value: s.value });
    } else {
      skippedCount += 1;
    }
  }

  const maxSlices = Math.max(2, Math.floor(data.maxSlices ?? DEFAULT_MAX_SLICES));
  if (valid.length <= maxSlices) {
    const total = valid.reduce((acc, s) => acc + s.value, 0);
    return { slices: valid, total, groupedCount: 0, skippedCount };
  }

  const sorted = [...valid].sort((a, b) => b.value - a.value);
  const kept = sorted.slice(0, maxSlices - 1);
  const rest = sorted.slice(maxSlices - 1);
  const otherSum = rest.reduce((acc, s) => acc + s.value, 0);
  kept.push({ label: `${otherLabel} (${rest.length})`, value: otherSum });
  const total = kept.reduce((acc, s) => acc + s.value, 0);
  return { slices: kept, total, groupedCount: rest.length, skippedCount };
}

function polarToCartesian(cx: number, cy: number, r: number, angleRad: number): { x: number; y: number } {
  return {
    x: cx + r * Math.cos(angleRad),
    y: cy + r * Math.sin(angleRad),
  };
}

function slicePath(
  cx: number,
  cy: number,
  outerR: number,
  innerR: number,
  startAngle: number,
  endAngle: number,
): string {
  const largeArc = endAngle - startAngle > Math.PI ? 1 : 0;
  const p1 = polarToCartesian(cx, cy, outerR, startAngle);
  const p2 = polarToCartesian(cx, cy, outerR, endAngle);

  if (innerR <= 0) {
    return [
      `M ${cx.toFixed(2)} ${cy.toFixed(2)}`,
      `L ${p1.x.toFixed(2)} ${p1.y.toFixed(2)}`,
      `A ${outerR.toFixed(2)} ${outerR.toFixed(2)} 0 ${largeArc} 1 ${p2.x.toFixed(2)} ${p2.y.toFixed(2)}`,
      "Z",
    ].join(" ");
  }

  const p3 = polarToCartesian(cx, cy, innerR, endAngle);
  const p4 = polarToCartesian(cx, cy, innerR, startAngle);
  return [
    `M ${p1.x.toFixed(2)} ${p1.y.toFixed(2)}`,
    `A ${outerR.toFixed(2)} ${outerR.toFixed(2)} 0 ${largeArc} 1 ${p2.x.toFixed(2)} ${p2.y.toFixed(2)}`,
    `L ${p3.x.toFixed(2)} ${p3.y.toFixed(2)}`,
    `A ${innerR.toFixed(2)} ${innerR.toFixed(2)} 0 ${largeArc} 0 ${p4.x.toFixed(2)} ${p4.y.toFixed(2)}`,
    "Z",
  ].join(" ");
}

function fullRingPath(cx: number, cy: number, outerR: number, innerR: number): string {
  // Two 180-degree arcs avoid SVG's degenerate 360-degree arc rule.
  const outer = [
    `M ${(cx - outerR).toFixed(2)} ${cy.toFixed(2)}`,
    `A ${outerR.toFixed(2)} ${outerR.toFixed(2)} 0 1 0 ${(cx + outerR).toFixed(2)} ${cy.toFixed(2)}`,
    `A ${outerR.toFixed(2)} ${outerR.toFixed(2)} 0 1 0 ${(cx - outerR).toFixed(2)} ${cy.toFixed(2)}`,
    "Z",
  ].join(" ");
  const inner = [
    `M ${(cx - innerR).toFixed(2)} ${cy.toFixed(2)}`,
    `A ${innerR.toFixed(2)} ${innerR.toFixed(2)} 0 1 1 ${(cx + innerR).toFixed(2)} ${cy.toFixed(2)}`,
    `A ${innerR.toFixed(2)} ${innerR.toFixed(2)} 0 1 1 ${(cx - innerR).toFixed(2)} ${cy.toFixed(2)}`,
    "Z",
  ].join(" ");
  return `${outer} ${inner}`;
}

function buildRadialChart(
  data: PieChartData,
  options: ChartOptions,
  isDonut: boolean,
): SVGSVGElement {
  const width =
    Number.isFinite(options.width) && (options.width ?? 0) >= 240
      ? Math.round(options.width!)
      : DEFAULT_CHART_WIDTH;
  const height =
    Number.isFinite(options.height) && (options.height ?? 0) >= 180
      ? Math.round(options.height!)
      : DEFAULT_CHART_HEIGHT;

  const tokens = resolveBrandTokens();
  const labels = resolveLabels(options.labels);
  const formatVal = options.valueFormat ?? formatCompact;
  const chartId = nextChartId();
  const prepared = prepareSlices(data, labels.other);

  const kindLabel = isDonut ? "donut" : "pie";
  const noteParts = [`${options.title}: ${kindLabel} chart with ${prepared.slices.length} slices.`];
  if (prepared.groupedCount > 0) {
    noteParts.push(`${prepared.groupedCount} smaller categories grouped into ${labels.other}.`);
  }
  if (prepared.skippedCount > 0) {
    noteParts.push(`${prepared.skippedCount} non-positive or invalid values omitted.`);
  }

  const { svg, defs } = createChartRoot(chartId, width, height, options.title, noteParts.join(" "), tokens);

  if (prepared.slices.length === 0 || prepared.total <= 0) {
    drawEmptyState(svg, width, height, options.title, options.subtitle, labels.empty, tokens);
    return svg;
  }

  const palette = buildSeriesPalette(tokens);
  const fillUrls = appendSeriesPatterns(defs, chartId, palette, prepared.slices.length);
  const headerBottom = drawHeader(svg, options.title, options.subtitle, width, tokens);

  const availH = height - headerBottom - 20;
  const showLegend = options.showLegend ?? true;
  const legendW = showLegend ? Math.min(240, Math.max(150, width * 0.42)) : 0;
  const chartAreaW = width - legendW - 36;
  const outerR = Math.max(44, Math.min(chartAreaW / 2 - 12, availH / 2 - 10));
  const innerR = isDonut ? outerR * 0.56 : 0;
  const cx = 20 + chartAreaW / 2;
  const cy = headerBottom + availH / 2;

  const slicesGroup = svgEl("g", { class: "kh-chart-slices" });
  const labelsGroup = svgEl("g", { class: "kh-chart-slice-labels" });
  const showDirect = options.showDirectLabels ?? true;

  let angle = -Math.PI / 2;
  for (let i = 0; i < prepared.slices.length; i++) {
    const slice = prepared.slices[i];
    const share = slice.value / prepared.total;
    const pct = Math.round(share * 100);
    const sweep = share * Math.PI * 2;
    const endAngle = angle + sweep;
    const style = seriesStyleAt(palette, i);

    let shape: SVGElement;
    if (prepared.slices.length === 1) {
      if (isDonut) {
        shape = svgEl("path", {
          d: fullRingPath(cx, cy, outerR, innerR),
          fill: fillUrls[i],
          "fill-rule": "evenodd",
          stroke: style.stroke,
          "stroke-width": 1.2,
        });
      } else {
        shape = svgEl("circle", {
          cx: cx.toFixed(2),
          cy: cy.toFixed(2),
          r: outerR.toFixed(2),
          fill: fillUrls[i],
          stroke: style.stroke,
          "stroke-width": 1.2,
        });
      }
    } else {
      shape = svgEl("path", {
        d: slicePath(cx, cy, outerR, innerR, angle, endAngle),
        fill: fillUrls[i],
        stroke: tokens.white,
        "stroke-width": 1.5,
      });
    }

    appendTitle(shape, `${slice.label}: ${formatVal(slice.value)} (${pct}%)`);
    slicesGroup.appendChild(shape);

    // Direct percentage badge on slices large enough to hold it cleanly.
    if (showDirect && share >= 0.08) {
      const mid = prepared.slices.length === 1 ? -Math.PI / 2 : (angle + endAngle) / 2;
      const labelR = isDonut ? (outerR + innerR) / 2 : outerR * 0.64;
      const pos = polarToCartesian(cx, cy, labelR, mid);
      const pillText = `${pct}%`;
      const pillW = pillText.length * 7 + 10;

      // White pill behind dark ink guarantees 4.5:1+ contrast over every brand shade and pattern.
      labelsGroup.appendChild(
        svgEl("rect", {
          x: (pos.x - pillW / 2).toFixed(1),
          y: (pos.y - 9).toFixed(1),
          width: pillW,
          height: 18,
          rx: 4,
          fill: tokens.white,
          stroke: tokens.border,
          "stroke-width": 0.8,
        }),
      );
      labelsGroup.appendChild(
        svgEl(
          "text",
          {
            x: pos.x.toFixed(1),
            y: (pos.y + 4).toFixed(1),
            "text-anchor": "middle",
            fill: tokens.ink,
            "font-size": 10.5,
            "font-weight": 600,
          },
          pillText,
        ),
      );
    }

    angle = endAngle;
  }

  svg.appendChild(slicesGroup);
  svg.appendChild(labelsGroup);

  if (isDonut) {
    svg.appendChild(
      svgEl(
        "text",
        {
          x: cx.toFixed(1),
          y: (cy - 4).toFixed(1),
          "text-anchor": "middle",
          fill: tokens.muted,
          "font-size": 11,
        },
        labels.total,
      ),
    );
    svg.appendChild(
      svgEl(
        "text",
        {
          x: cx.toFixed(1),
          y: (cy + 15).toFixed(1),
          "text-anchor": "middle",
          fill: tokens.ink,
          "font-size": 15,
          "font-weight": 600,
        },
        formatVal(prepared.total),
      ),
    );
  }

  if (showLegend) {
    const legX = width - legendW - 12;
    const rowH = 24;
    const totalLegH = prepared.slices.length * rowH;
    const legStartY = Math.max(headerBottom + 6, cy - totalLegH / 2);
    const maxNameChars = Math.max(10, Math.floor((legendW - 82) / 6.5));
    const legGroup = svgEl("g", { class: "kh-chart-legend" });

    for (let i = 0; i < prepared.slices.length; i++) {
      const slice = prepared.slices[i];
      const pct = Math.round((slice.value / prepared.total) * 100);
      const y = legStartY + i * rowH;
      const style = seriesStyleAt(palette, i);
      const row = svgEl("g");
      const shortName = truncateLabel(slice.label, maxNameChars);
      appendTitle(row, `${slice.label}: ${formatVal(slice.value)} (${pct}%)`);

      row.appendChild(
        svgEl("rect", {
          x: legX,
          y: y + 3,
          width: 14,
          height: 14,
          rx: 2,
          fill: fillUrls[i],
          stroke: style.stroke,
          "stroke-width": 1,
        }),
      );
      row.appendChild(
        svgEl(
          "text",
          {
            x: legX + 20,
            y: y + 14,
            fill: tokens.ink,
            "font-size": 11,
            "font-weight": 400,
          },
          shortName,
        ),
      );
      row.appendChild(
        svgEl(
          "text",
          {
            x: width - 16,
            y: y + 14,
            "text-anchor": "end",
            fill: tokens.body,
            "font-size": 11,
            "font-weight": 600,
          },
          `${pct}%`,
        ),
      );
      legGroup.appendChild(row);
    }
    svg.appendChild(legGroup);
  }

  return svg;
}

export function pieChart(data: PieChartData, options: ChartOptions): SVGSVGElement {
  return buildRadialChart(data, options, false);
}

export function donutChart(data: PieChartData, options: ChartOptions): SVGSVGElement {
  return buildRadialChart(data, options, true);
}
