import {
  appendSeriesPatterns,
  buildSeriesPalette,
  resolveBrandTokens,
  seriesStyleAt,
  type BrandTokens,
} from "./palette.js";
import {
  appendTitle,
  createChartRoot,
  drawEmptyState,
  drawHeader,
  drawLegend,
  drawMarker,
  formatCompact,
  nextChartId,
  niceScale,
  svgEl,
  truncateLabel,
  type LegendItem,
  type NiceScale,
} from "./svg.js";
import {
  DEFAULT_CHART_HEIGHT,
  DEFAULT_CHART_WIDTH,
  resolveLabels,
  type CategoryChartData,
  type ChartOptions,
  type ScatterChartData,
} from "./types.js";

interface PlotBox {
  x: number;
  y: number;
  w: number;
  h: number;
}

function clampDims(options: ChartOptions): { width: number; height: number } {
  const w = Number.isFinite(options.width) && (options.width ?? 0) >= 240 ? Math.round(options.width!) : DEFAULT_CHART_WIDTH;
  const h = Number.isFinite(options.height) && (options.height ?? 0) >= 180 ? Math.round(options.height!) : DEFAULT_CHART_HEIGHT;
  return { width: w, height: h };
}

function selectTickIndices(total: number, maxTicks: number): number[] {
  if (total <= 0) return [];
  if (total <= maxTicks) {
    return Array.from({ length: total }, (_, i) => i);
  }
  const indices: number[] = [];
  const step = (total - 1) / (maxTicks - 1);
  for (let i = 0; i < maxTicks; i++) {
    const idx = Math.round(i * step);
    if (indices[indices.length - 1] !== idx) {
      indices.push(idx);
    }
  }
  return indices;
}

function drawYAxis(
  svg: SVGSVGElement,
  plot: PlotBox,
  yScale: NiceScale,
  yLabel: string | undefined,
  formatVal: (v: number) => string,
  tokens: BrandTokens,
): (value: number) => number {
  const span = yScale.max - yScale.min || 1;
  const mapY = (v: number): number => plot.y + plot.h - ((v - yScale.min) / span) * plot.h;

  const g = svgEl("g", { class: "kh-chart-yaxis" });
  for (const tick of yScale.ticks) {
    const py = mapY(tick);
    const isZero = tick === 0;
    g.appendChild(
      svgEl("line", {
        x1: plot.x,
        y1: py.toFixed(1),
        x2: plot.x + plot.w,
        y2: py.toFixed(1),
        stroke: isZero ? tokens.grey : tokens.border,
        "stroke-width": isZero ? 1.2 : 1,
      }),
    );
    g.appendChild(
      svgEl(
        "text",
        {
          x: plot.x - 8,
          y: (py + 4).toFixed(1),
          "text-anchor": "end",
          fill: tokens.body,
          "font-size": 11,
        },
        formatVal(tick),
      ),
    );
  }

  g.appendChild(
    svgEl("line", {
      x1: plot.x,
      y1: plot.y,
      x2: plot.x,
      y2: plot.y + plot.h,
      stroke: tokens.borderStrong,
      "stroke-width": 1,
    }),
  );

  if (yLabel && yLabel.trim().length > 0) {
    const labelText = truncateLabel(yLabel, 28);
    const midY = plot.y + plot.h / 2;
    const node = svgEl(
      "text",
      {
        x: 16,
        y: midY.toFixed(1),
        "text-anchor": "middle",
        fill: tokens.body,
        "font-size": 11,
        "font-weight": 600,
        transform: `rotate(-90 16 ${midY.toFixed(1)})`,
      },
      labelText,
    );
    if (labelText !== yLabel) {
      appendTitle(node, yLabel);
    }
    g.appendChild(node);
  }

  svg.appendChild(g);
  return mapY;
}

function drawCategoryXAxis(
  svg: SVGSVGElement,
  plot: PlotBox,
  categories: string[],
  xLabel: string | undefined,
  tokens: BrandTokens,
  pointMode: boolean,
): (index: number) => number {
  const count = categories.length;
  const mapX = (index: number): number => {
    if (count <= 1) {
      return plot.x + plot.w / 2;
    }
    if (pointMode) {
      return plot.x + (index / (count - 1)) * plot.w;
    }
    return plot.x + ((index + 0.5) / count) * plot.w;
  };

  const g = svgEl("g", { class: "kh-chart-xaxis" });
  g.appendChild(
    svgEl("line", {
      x1: plot.x,
      y1: plot.y + plot.h,
      x2: plot.x + plot.w,
      y2: plot.y + plot.h,
      stroke: tokens.borderStrong,
      "stroke-width": 1,
    }),
  );

  const maxTicks = Math.max(2, Math.floor(plot.w / 72));
  const tickIndices = selectTickIndices(count, maxTicks);
  const maxChars = Math.max(6, Math.min(16, Math.floor(plot.w / Math.max(1, tickIndices.length) / 6.8)));

  for (const idx of tickIndices) {
    const px = mapX(idx);
    const raw = categories[idx] ?? "";
    const text = truncateLabel(raw, maxChars);

    g.appendChild(
      svgEl("line", {
        x1: px.toFixed(1),
        y1: plot.y + plot.h,
        x2: px.toFixed(1),
        y2: plot.y + plot.h + 4,
        stroke: tokens.borderStrong,
        "stroke-width": 1,
      }),
    );

    const lbl = svgEl(
      "text",
      {
        x: px.toFixed(1),
        y: plot.y + plot.h + 18,
        "text-anchor": "middle",
        fill: tokens.body,
        "font-size": 11,
      },
      text,
    );
    if (text !== raw) {
      appendTitle(lbl, raw);
    }
    g.appendChild(lbl);
  }

  if (xLabel && xLabel.trim().length > 0) {
    const labelText = truncateLabel(xLabel, 40);
    const node = svgEl(
      "text",
      {
        x: (plot.x + plot.w / 2).toFixed(1),
        y: plot.y + plot.h + 36,
        "text-anchor": "middle",
        fill: tokens.body,
        "font-size": 11,
        "font-weight": 600,
      },
      labelText,
    );
    if (labelText !== xLabel) {
      appendTitle(node, xLabel);
    }
    g.appendChild(node);
  }

  svg.appendChild(g);
  return mapX;
}

function hasAnyFiniteCategoryValue(data: CategoryChartData): boolean {
  if (data.categories.length === 0 || data.series.length === 0) {
    return false;
  }
  for (const s of data.series) {
    for (let i = 0; i < data.categories.length; i++) {
      if (Number.isFinite(s.values[i])) {
        return true;
      }
    }
  }
  return false;
}

function computePlotBox(
  width: number,
  height: number,
  headerBottom: number,
  legendHeight: number,
  hasXLabel: boolean,
  hasYLabel: boolean,
): PlotBox {
  const left = hasYLabel ? 76 : 62;
  const right = 20;
  const top = headerBottom + legendHeight + 10;
  const bottom = hasXLabel ? 46 : 30;
  return {
    x: left,
    y: top,
    w: Math.max(80, width - left - right),
    h: Math.max(60, height - top - bottom),
  };
}

export function barChart(data: CategoryChartData, options: ChartOptions): SVGSVGElement {
  const { width, height } = clampDims(options);
  const tokens = resolveBrandTokens();
  const labels = resolveLabels(options.labels);
  const formatVal = options.valueFormat ?? formatCompact;
  const chartId = nextChartId();

  const desc = `${options.title}: bar chart with ${data.categories.length} categories and ${data.series.length} series.`;
  const { svg, defs } = createChartRoot(chartId, width, height, options.title, desc, tokens);

  if (!hasAnyFiniteCategoryValue(data)) {
    drawEmptyState(svg, width, height, options.title, options.subtitle, labels.empty, tokens);
    return svg;
  }

  const palette = buildSeriesPalette(tokens);
  const fillUrls = appendSeriesPatterns(defs, chartId, palette, data.series.length);
  const headerBottom = drawHeader(svg, options.title, options.subtitle, width, tokens);

  const showLegend = options.showLegend ?? data.series.length > 1;
  const legendItems: LegendItem[] = showLegend
    ? data.series.map((s, i) => ({
        label: s.name || `${labels.series} ${i + 1}`,
        fillUrl: fillUrls[i],
        style: seriesStyleAt(palette, i),
        mode: "swatch",
      }))
    : [];
  const legendH = drawLegend(svg, legendItems, 20, headerBottom, width - 40, tokens);
  const plot = computePlotBox(width, height, headerBottom, legendH, Boolean(options.xLabel), Boolean(options.yLabel));

  let minVal = 0;
  let maxVal = 0;
  for (const s of data.series) {
    for (let i = 0; i < data.categories.length; i++) {
      const v = s.values[i];
      if (Number.isFinite(v)) {
        if (v < minVal) minVal = v;
        if (v > maxVal) maxVal = v;
      }
    }
  }

  const yScale = niceScale(minVal, maxVal, 5);
  const mapY = drawYAxis(svg, plot, yScale, options.yLabel, formatVal, tokens);
  drawCategoryXAxis(svg, plot, data.categories, options.xLabel, tokens, false);

  const zeroY = mapY(0);
  const catCount = data.categories.length;
  const seriesCount = data.series.length;
  const slotW = plot.w / catCount;
  const groupPad = catCount > 40 ? 0 : Math.min(12, slotW * 0.22);
  const usableW = Math.max(1, slotW - groupPad);
  const rawBarW = usableW / seriesCount;
  const barW = Math.max(0.8, Math.min(64, rawBarW - (seriesCount > 1 && rawBarW > 4 ? 2 : 0)));
  const groupW = barW * seriesCount + (seriesCount > 1 && rawBarW > 4 ? 2 * (seriesCount - 1) : 0);
  const drawBorder = barW >= 3;
  const showDirect = (options.showDirectLabels ?? (seriesCount === 1 && catCount <= 12)) && catCount <= 16;

  const barsGroup = svgEl("g", { class: "kh-chart-bars" });
  for (let c = 0; c < catCount; c++) {
    const slotCenter = plot.x + (c + 0.5) * slotW;
    const groupStart = slotCenter - groupW / 2;

    for (let sIdx = 0; sIdx < seriesCount; sIdx++) {
      const v = data.series[sIdx].values[c];
      if (!Number.isFinite(v)) {
        continue;
      }
      const style = seriesStyleAt(palette, sIdx);
      const bx = groupStart + sIdx * (barW + (seriesCount > 1 && rawBarW > 4 ? 2 : 0));
      const vy = mapY(v);
      const by = v >= 0 ? vy : zeroY;
      const bh = Math.max(1, Math.abs(vy - zeroY));

      const rect = svgEl("rect", {
        x: bx.toFixed(2),
        y: by.toFixed(2),
        width: barW.toFixed(2),
        height: bh.toFixed(2),
        fill: fillUrls[sIdx],
        ...(drawBorder ? { stroke: style.stroke, "stroke-width": 1 } : {}),
      });
      const sName = data.series[sIdx].name || `${labels.series} ${sIdx + 1}`;
      appendTitle(rect, `${data.categories[c]} - ${sName}: ${formatVal(v)}`);
      barsGroup.appendChild(rect);

      if (showDirect) {
        const labelY = v >= 0 ? Math.max(plot.y + 10, by - 4) : Math.min(plot.y + plot.h - 2, by + bh + 12);
        barsGroup.appendChild(
          svgEl(
            "text",
            {
              x: (bx + barW / 2).toFixed(1),
              y: labelY.toFixed(1),
              "text-anchor": "middle",
              fill: tokens.ink,
              "font-size": 10,
              "font-weight": 600,
            },
            formatVal(v),
          ),
        );
      }
    }
  }
  svg.appendChild(barsGroup);
  return svg;
}

export function stackedBarChart(data: CategoryChartData, options: ChartOptions): SVGSVGElement {
  const { width, height } = clampDims(options);
  const tokens = resolveBrandTokens();
  const labels = resolveLabels(options.labels);
  const formatVal = options.valueFormat ?? formatCompact;
  const chartId = nextChartId();

  const desc = `${options.title}: stacked bar chart with ${data.categories.length} categories and ${data.series.length} series.`;
  const { svg, defs } = createChartRoot(chartId, width, height, options.title, desc, tokens);

  if (!hasAnyFiniteCategoryValue(data)) {
    drawEmptyState(svg, width, height, options.title, options.subtitle, labels.empty, tokens);
    return svg;
  }

  const palette = buildSeriesPalette(tokens);
  const fillUrls = appendSeriesPatterns(defs, chartId, palette, data.series.length);
  const headerBottom = drawHeader(svg, options.title, options.subtitle, width, tokens);

  const showLegend = options.showLegend ?? true;
  const legendItems: LegendItem[] = showLegend
    ? data.series.map((s, i) => ({
        label: s.name || `${labels.series} ${i + 1}`,
        fillUrl: fillUrls[i],
        style: seriesStyleAt(palette, i),
        mode: "swatch",
      }))
    : [];
  const legendH = drawLegend(svg, legendItems, 20, headerBottom, width - 40, tokens);
  const plot = computePlotBox(width, height, headerBottom, legendH, Boolean(options.xLabel), Boolean(options.yLabel));

  const catCount = data.categories.length;
  let minTotal = 0;
  let maxTotal = 0;
  for (let c = 0; c < catCount; c++) {
    let pos = 0;
    let neg = 0;
    for (const s of data.series) {
      const v = s.values[c];
      if (!Number.isFinite(v)) continue;
      if (v >= 0) pos += v;
      else neg += v;
    }
    if (pos > maxTotal) maxTotal = pos;
    if (neg < minTotal) minTotal = neg;
  }

  const yScale = niceScale(minTotal, maxTotal, 5);
  const mapY = drawYAxis(svg, plot, yScale, options.yLabel, formatVal, tokens);
  drawCategoryXAxis(svg, plot, data.categories, options.xLabel, tokens, false);

  const slotW = plot.w / catCount;
  const pad = catCount > 40 ? 0 : Math.min(14, slotW * 0.25);
  const barW = Math.max(0.8, Math.min(72, slotW - pad));
  const drawBorder = barW >= 3;

  const barsGroup = svgEl("g", { class: "kh-chart-bars" });
  for (let c = 0; c < catCount; c++) {
    const bx = plot.x + (c + 0.5) * slotW - barW / 2;
    let posBase = 0;
    let negBase = 0;

    for (let sIdx = 0; sIdx < data.series.length; sIdx++) {
      const v = data.series[sIdx].values[c];
      if (!Number.isFinite(v) || v === 0) {
        continue;
      }
      const style = seriesStyleAt(palette, sIdx);
      let yTop: number;
      let yBot: number;
      if (v > 0) {
        yBot = mapY(posBase);
        posBase += v;
        yTop = mapY(posBase);
      } else {
        yTop = mapY(negBase);
        negBase += v;
        yBot = mapY(negBase);
      }
      const bh = Math.max(1, Math.abs(yBot - yTop));
      const rect = svgEl("rect", {
        x: bx.toFixed(2),
        y: Math.min(yTop, yBot).toFixed(2),
        width: barW.toFixed(2),
        height: bh.toFixed(2),
        fill: fillUrls[sIdx],
        ...(drawBorder ? { stroke: style.stroke, "stroke-width": 1 } : {}),
      });
      const sName = data.series[sIdx].name || `${labels.series} ${sIdx + 1}`;
      appendTitle(rect, `${data.categories[c]} - ${sName}: ${formatVal(v)}`);
      barsGroup.appendChild(rect);
    }
  }
  svg.appendChild(barsGroup);
  return svg;
}

function buildLineOrAreaChart(
  data: CategoryChartData,
  options: ChartOptions,
  filled: boolean,
): SVGSVGElement {
  const { width, height } = clampDims(options);
  const tokens = resolveBrandTokens();
  const labels = resolveLabels(options.labels);
  const formatVal = options.valueFormat ?? formatCompact;
  const chartId = nextChartId();

  const kindLabel = filled ? "area" : "line";
  const desc = `${options.title}: ${kindLabel} chart with ${data.categories.length} categories and ${data.series.length} series.`;
  const { svg, defs } = createChartRoot(chartId, width, height, options.title, desc, tokens);

  if (!hasAnyFiniteCategoryValue(data)) {
    drawEmptyState(svg, width, height, options.title, options.subtitle, labels.empty, tokens);
    return svg;
  }

  const palette = buildSeriesPalette(tokens);
  const fillUrls = appendSeriesPatterns(defs, chartId, palette, data.series.length);
  const headerBottom = drawHeader(svg, options.title, options.subtitle, width, tokens);

  const showLegend = options.showLegend ?? true;
  const legendItems: LegendItem[] = showLegend
    ? data.series.map((s, i) => ({
        label: s.name || `${labels.series} ${i + 1}`,
        fillUrl: fillUrls[i],
        style: seriesStyleAt(palette, i),
        mode: filled ? "swatch" : "line",
      }))
    : [];
  const legendH = drawLegend(svg, legendItems, 20, headerBottom, width - 40, tokens);
  const plot = computePlotBox(width, height, headerBottom, legendH, Boolean(options.xLabel), Boolean(options.yLabel));

  let minVal = filled ? 0 : Infinity;
  let maxVal = filled ? 0 : -Infinity;
  for (const s of data.series) {
    for (let i = 0; i < data.categories.length; i++) {
      const v = s.values[i];
      if (Number.isFinite(v)) {
        if (v < minVal) minVal = v;
        if (v > maxVal) maxVal = v;
      }
    }
  }

  const yScale = niceScale(minVal, maxVal, 5);
  const mapY = drawYAxis(svg, plot, yScale, options.yLabel, formatVal, tokens);
  const mapX = drawCategoryXAxis(svg, plot, data.categories, options.xLabel, tokens, true);

  const baselineY = mapY(Math.max(yScale.min, Math.min(yScale.max, 0)));
  const catCount = data.categories.length;
  const markerStride = catCount > 36 ? Math.ceil(catCount / 18) : 1;

  const seriesGroup = svgEl("g", { class: filled ? "kh-chart-areas" : "kh-chart-lines" });

  for (let sIdx = 0; sIdx < data.series.length; sIdx++) {
    const s = data.series[sIdx];
    const style = seriesStyleAt(palette, sIdx);
    const sName = s.name || `${labels.series} ${sIdx + 1}`;

    // Split into contiguous finite runs so NaN/Infinity creates clean gaps.
    const runs: Array<Array<{ idx: number; x: number; y: number; v: number }>> = [];
    let current: Array<{ idx: number; x: number; y: number; v: number }> = [];
    for (let i = 0; i < catCount; i++) {
      const v = s.values[i];
      if (Number.isFinite(v)) {
        current.push({ idx: i, x: mapX(i), y: mapY(v), v });
      } else if (current.length > 0) {
        runs.push(current);
        current = [];
      }
    }
    if (current.length > 0) {
      runs.push(current);
    }

    for (const run of runs) {
      if (run.length >= 2) {
        const lineD = run
          .map((pt, idx) => `${idx === 0 ? "M" : "L"}${pt.x.toFixed(1)},${pt.y.toFixed(1)}`)
          .join(" ");

        if (filled) {
          const first = run[0];
          const last = run[run.length - 1];
          const areaD = `${lineD} L${last.x.toFixed(1)},${baselineY.toFixed(1)} L${first.x.toFixed(1)},${baselineY.toFixed(1)} Z`;
          seriesGroup.appendChild(
            svgEl("path", {
              d: areaD,
              fill: fillUrls[sIdx],
              "fill-opacity": 0.42,
              stroke: "none",
            }),
          );
        }

        const linePath = svgEl("path", {
          d: lineD,
          fill: "none",
          stroke: style.stroke,
          "stroke-width": 2.2,
          "stroke-linejoin": "round",
          "stroke-linecap": "round",
          ...(style.dashArray ? { "stroke-dasharray": style.dashArray } : {}),
        });
        appendTitle(linePath, sName);
        seriesGroup.appendChild(linePath);
      } else if (filled && run.length === 1) {
        // Single-point area: draw a vertical stem to baseline so area context is visible.
        seriesGroup.appendChild(
          svgEl("line", {
            x1: run[0].x.toFixed(1),
            y1: run[0].y.toFixed(1),
            x2: run[0].x.toFixed(1),
            y2: baselineY.toFixed(1),
            stroke: style.stroke,
            "stroke-width": 2,
            ...(style.dashArray ? { "stroke-dasharray": style.dashArray } : {}),
          }),
        );
      }

      for (let j = 0; j < run.length; j++) {
        const pt = run[j];
        const isEdge = j === 0 || j === run.length - 1;
        if (markerStride > 1 && !isEdge && pt.idx % markerStride !== 0) {
          continue;
        }
        const marker = drawMarker(style.marker, pt.x, pt.y, 4, style.fill, style.stroke);
        appendTitle(marker, `${data.categories[pt.idx]} - ${sName}: ${formatVal(pt.v)}`);
        seriesGroup.appendChild(marker);
      }
    }
  }

  svg.appendChild(seriesGroup);
  return svg;
}

export function lineChart(data: CategoryChartData, options: ChartOptions): SVGSVGElement {
  return buildLineOrAreaChart(data, options, false);
}

export function areaChart(data: CategoryChartData, options: ChartOptions): SVGSVGElement {
  return buildLineOrAreaChart(data, options, true);
}

export function scatterChart(data: ScatterChartData, options: ChartOptions): SVGSVGElement {
  const { width, height } = clampDims(options);
  const tokens = resolveBrandTokens();
  const labels = resolveLabels(options.labels);
  const formatVal = options.valueFormat ?? formatCompact;
  const chartId = nextChartId();

  const validSeries = data.series.map((s) => ({
    name: s.name,
    points: s.points.filter((p) => Number.isFinite(p.x) && Number.isFinite(p.y)),
  }));
  const totalPoints = validSeries.reduce((acc, s) => acc + s.points.length, 0);

  const desc = `${options.title}: scatter plot with ${totalPoints} points across ${data.series.length} series.`;
  const { svg, defs } = createChartRoot(chartId, width, height, options.title, desc, tokens);

  if (totalPoints === 0) {
    drawEmptyState(svg, width, height, options.title, options.subtitle, labels.empty, tokens);
    return svg;
  }

  const palette = buildSeriesPalette(tokens);
  const fillUrls = appendSeriesPatterns(defs, chartId, palette, validSeries.length);
  const headerBottom = drawHeader(svg, options.title, options.subtitle, width, tokens);

  const showLegend = options.showLegend ?? true;
  const legendItems: LegendItem[] = showLegend
    ? validSeries.map((s, i) => ({
        label: s.name || `${labels.series} ${i + 1}`,
        fillUrl: fillUrls[i],
        style: seriesStyleAt(palette, i),
        mode: "marker",
      }))
    : [];
  const legendH = drawLegend(svg, legendItems, 20, headerBottom, width - 40, tokens);
  const plot = computePlotBox(width, height, headerBottom, legendH, Boolean(options.xLabel), Boolean(options.yLabel));

  let minX = Infinity;
  let maxX = -Infinity;
  let minY = Infinity;
  let maxY = -Infinity;
  for (const s of validSeries) {
    for (const p of s.points) {
      if (p.x < minX) minX = p.x;
      if (p.x > maxX) maxX = p.x;
      if (p.y < minY) minY = p.y;
      if (p.y > maxY) maxY = p.y;
    }
  }

  const xScale = niceScale(minX, maxX, 6);
  const yScale = niceScale(minY, maxY, 5);
  const mapY = drawYAxis(svg, plot, yScale, options.yLabel, formatVal, tokens);
  const xSpan = xScale.max - xScale.min || 1;
  const mapX = (v: number): number => plot.x + ((v - xScale.min) / xSpan) * plot.w;

  // Numeric X axis and vertical gridlines
  const xAxis = svgEl("g", { class: "kh-chart-xaxis" });
  xAxis.appendChild(
    svgEl("line", {
      x1: plot.x,
      y1: plot.y + plot.h,
      x2: plot.x + plot.w,
      y2: plot.y + plot.h,
      stroke: tokens.borderStrong,
      "stroke-width": 1,
    }),
  );

  for (const tick of xScale.ticks) {
    const px = mapX(tick);
    const isZero = tick === 0;
    xAxis.appendChild(
      svgEl("line", {
        x1: px.toFixed(1),
        y1: plot.y,
        x2: px.toFixed(1),
        y2: plot.y + plot.h,
        stroke: isZero ? tokens.grey : tokens.border,
        "stroke-width": isZero ? 1.2 : 1,
      }),
    );
    xAxis.appendChild(
      svgEl(
        "text",
        {
          x: px.toFixed(1),
          y: plot.y + plot.h + 18,
          "text-anchor": "middle",
          fill: tokens.body,
          "font-size": 11,
        },
        formatVal(tick),
      ),
    );
  }

  if (options.xLabel && options.xLabel.trim().length > 0) {
    const labelText = truncateLabel(options.xLabel, 40);
    const node = svgEl(
      "text",
      {
        x: (plot.x + plot.w / 2).toFixed(1),
        y: plot.y + plot.h + 36,
        "text-anchor": "middle",
        fill: tokens.body,
        "font-size": 11,
        "font-weight": 600,
      },
      labelText,
    );
    if (labelText !== options.xLabel) {
      appendTitle(node, options.xLabel);
    }
    xAxis.appendChild(node);
  }
  svg.appendChild(xAxis);

  const radius = totalPoints > 200 ? 3 : 4.5;
  const ptsGroup = svgEl("g", { class: "kh-chart-points" });
  for (let sIdx = 0; sIdx < validSeries.length; sIdx++) {
    const s = validSeries[sIdx];
    const style = seriesStyleAt(palette, sIdx);
    const sName = s.name || `${labels.series} ${sIdx + 1}`;
    for (const p of s.points) {
      const cx = mapX(p.x);
      const cy = mapY(p.y);
      const marker = drawMarker(style.marker, cx, cy, radius, style.fill, style.stroke);
      const prefix = p.label ? `${p.label} (${sName})` : sName;
      appendTitle(marker, `${prefix}: ${formatVal(p.x)}, ${formatVal(p.y)}`);
      ptsGroup.appendChild(marker);
    }
  }
  svg.appendChild(ptsGroup);
  return svg;
}
