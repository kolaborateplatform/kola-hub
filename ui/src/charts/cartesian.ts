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

const AXIS_CHAR_WIDTH = 7.2;
const AXIS_LABEL_GAP = 10;
const ROTATE_DEG = -35;
const ROTATE_COS = Math.cos((Math.abs(ROTATE_DEG) * Math.PI) / 180);
const ROTATE_MIN_SPACING = 28;
const ROTATE_MAX_CHARS = 14;
const ROTATE_MIN_LEFT = 74;
const HORIZ_MAX_CHARS = 16;

function clampDims(options: ChartOptions): { width: number; height: number } {
  const w = Number.isFinite(options.width) && (options.width ?? 0) >= 240 ? Math.round(options.width!) : DEFAULT_CHART_WIDTH;
  const h = Number.isFinite(options.height) && (options.height ?? 0) >= 180 ? Math.round(options.height!) : DEFAULT_CHART_HEIGHT;
  return { width: w, height: h };
}

function selectStridedIndices(
  total: number,
  stride: number,
  catStep: number,
  minSpacing: number,
): number[] {
  if (total <= 0) return [];
  const indices: number[] = [];
  for (let i = 0; i < total; i += stride) {
    indices.push(i);
  }
  const last = total - 1;
  if (indices.length > 0 && indices[indices.length - 1] !== last) {
    if ((last - indices[indices.length - 1]) * catStep >= minSpacing) {
      indices.push(last);
    }
  }
  return indices;
}

function needsRotatedXLabels(categories: string[], plotWidth: number, pointMode: boolean): boolean {
  const count = categories.length;
  if (count <= 1) return false;
  let maxRawLen = 0;
  for (const cat of categories) {
    const len = cat.trim().length;
    if (len > maxRawLen) maxRawLen = len;
  }
  if (maxRawLen <= 6) return false;
  const catStep = pointMode ? plotWidth / (count - 1) : plotWidth / count;
  return maxRawLen * AXIS_CHAR_WIDTH + AXIS_LABEL_GAP > catStep;
}

interface XAxisPlan {
  rotate: boolean;
  tickIndices: number[];
  maxChars: number;
}

function planCategoryXAxis(categories: string[], plotWidth: number, pointMode: boolean): XAxisPlan {
  const count = categories.length;
  if (count === 0) return { rotate: false, tickIndices: [], maxChars: HORIZ_MAX_CHARS };

  let maxRawLen = 0;
  for (const cat of categories) {
    const len = cat.trim().length;
    if (len > maxRawLen) maxRawLen = len;
  }
  const catStep = count <= 1 ? plotWidth : pointMode ? plotWidth / (count - 1) : plotWidth / count;
  const rotate = needsRotatedXLabels(categories, plotWidth, pointMode);

  if (rotate) {
    const stride = Math.max(1, Math.ceil(ROTATE_MIN_SPACING / Math.max(1, catStep)));
    return {
      rotate: true,
      tickIndices: selectStridedIndices(count, stride, catStep, ROTATE_MIN_SPACING),
      maxChars: ROTATE_MAX_CHARS,
    };
  }

  const estWidth = Math.min(HORIZ_MAX_CHARS, Math.max(4, maxRawLen)) * AXIS_CHAR_WIDTH + AXIS_LABEL_GAP;
  const minSpacing = Math.max(32, estWidth);
  const stride = count <= 1 ? 1 : Math.max(1, Math.ceil(minSpacing / Math.max(1, catStep)));
  const tickIndices = selectStridedIndices(count, stride, catStep, minSpacing);
  let actualSpacing = plotWidth;
  for (let i = 1; i < tickIndices.length; i++) {
    const gap = (tickIndices[i] - tickIndices[i - 1]) * catStep;
    if (gap < actualSpacing) actualSpacing = gap;
  }
  const maxChars = Math.max(
    4,
    Math.min(HORIZ_MAX_CHARS, Math.floor((actualSpacing - AXIS_LABEL_GAP) / AXIS_CHAR_WIDTH)),
  );
  return { rotate: false, tickIndices, maxChars };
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
  svgWidth: number,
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

  const plan = planCategoryXAxis(categories, plot.w, pointMode);

  for (const idx of plan.tickIndices) {
    const px = mapX(idx);
    const raw = categories[idx] ?? "";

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

    if (plan.rotate) {
      const availLeft = Math.max(24, px - 8);
      const tickMaxChars = Math.max(
        4,
        Math.min(plan.maxChars, Math.floor(availLeft / ROTATE_COS / AXIS_CHAR_WIDTH)),
      );
      const text = truncateLabel(raw, tickMaxChars);
      const ly = plot.y + plot.h + 14;
      const lbl = svgEl(
        "text",
        {
          x: px.toFixed(1),
          y: ly.toFixed(1),
          "text-anchor": "end",
          fill: tokens.body,
          "font-size": 11,
          transform: `rotate(${ROTATE_DEG} ${px.toFixed(1)} ${ly.toFixed(1)})`,
        },
        text,
      );
      if (text !== raw) {
        appendTitle(lbl, raw);
      }
      g.appendChild(lbl);
    } else {
      const text = truncateLabel(raw, plan.maxChars);
      const halfW = (text.length * AXIS_CHAR_WIDTH) / 2;
      let anchor = "middle";
      let tx = px;
      if (px - halfW < 8) {
        anchor = "start";
        tx = Math.max(8, px - 4);
      } else if (px + halfW > svgWidth - 8) {
        anchor = "end";
        tx = Math.min(svgWidth - 8, px + 4);
      }
      const lbl = svgEl(
        "text",
        {
          x: tx.toFixed(1),
          y: plot.y + plot.h + 18,
          "text-anchor": anchor,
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
  }

  if (xLabel && xLabel.trim().length > 0) {
    const labelText = truncateLabel(xLabel, 40);
    const labelY = plan.rotate ? plot.y + plot.h + 82 : plot.y + plot.h + 36;
    const node = svgEl(
      "text",
      {
        x: (plot.x + plot.w / 2).toFixed(1),
        y: labelY,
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

function allCategoryValuesWhole(data: CategoryChartData): boolean {
  for (const s of data.series) {
    for (let i = 0; i < data.categories.length; i++) {
      const v = s.values[i];
      if (Number.isFinite(v) && !Number.isInteger(v)) {
        return false;
      }
    }
  }
  return true;
}

function computePlotBox(
  width: number,
  height: number,
  headerBottom: number,
  legendHeight: number,
  hasXLabel: boolean,
  hasYLabel: boolean,
  rotateX = false,
): PlotBox {
  // A tilted first label reaches left of its tick, so a whole date needs this much room.
  const left = hasYLabel ? 76 : rotateX ? ROTATE_MIN_LEFT : 62;
  const right = 20;
  const top = headerBottom + legendHeight + 10;
  const bottom = rotateX ? (hasXLabel ? 94 : 78) : hasXLabel ? 46 : 30;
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
  const estPlotW = Math.max(80, width - (options.yLabel ? 76 : 62) - 20);
  const rotateX = needsRotatedXLabels(data.categories, estPlotW, false);
  const plot = computePlotBox(
    width,
    height,
    headerBottom,
    legendH,
    Boolean(options.xLabel),
    Boolean(options.yLabel),
    rotateX,
  );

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

  const wholeY = options.wholeValues ?? allCategoryValuesWhole(data);
  const yScale = niceScale(minVal, maxVal, 5, wholeY);
  const mapY = drawYAxis(svg, plot, yScale, options.yLabel, formatVal, tokens);
  drawCategoryXAxis(svg, plot, width, data.categories, options.xLabel, tokens, false);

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
  const estPlotW = Math.max(80, width - (options.yLabel ? 76 : 62) - 20);
  const rotateX = needsRotatedXLabels(data.categories, estPlotW, false);
  const plot = computePlotBox(
    width,
    height,
    headerBottom,
    legendH,
    Boolean(options.xLabel),
    Boolean(options.yLabel),
    rotateX,
  );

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

  const wholeY = options.wholeValues ?? allCategoryValuesWhole(data);
  const yScale = niceScale(minTotal, maxTotal, 5, wholeY);
  const mapY = drawYAxis(svg, plot, yScale, options.yLabel, formatVal, tokens);
  drawCategoryXAxis(svg, plot, width, data.categories, options.xLabel, tokens, false);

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
  const estPlotW = Math.max(80, width - (options.yLabel ? 76 : 62) - 20);
  const rotateX = needsRotatedXLabels(data.categories, estPlotW, true);
  const plot = computePlotBox(
    width,
    height,
    headerBottom,
    legendH,
    Boolean(options.xLabel),
    Boolean(options.yLabel),
    rotateX,
  );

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

  const wholeY = options.wholeValues ?? allCategoryValuesWhole(data);
  const yScale = niceScale(minVal, maxVal, 5, wholeY);
  const mapY = drawYAxis(svg, plot, yScale, options.yLabel, formatVal, tokens);
  const mapX = drawCategoryXAxis(svg, plot, width, data.categories, options.xLabel, tokens, true);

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
  const yScale = niceScale(minY, maxY, 5, Boolean(options.wholeValues));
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

  let lastLabelRight = -Infinity;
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
    const label = formatVal(tick);
    const labelW = label.length * AXIS_CHAR_WIDTH;
    let anchor = "middle";
    let tx = px;
    let leftEdge = px - labelW / 2;
    let rightEdge = px + labelW / 2;
    if (leftEdge < 8) {
      anchor = "start";
      tx = Math.max(8, px - 4);
      leftEdge = tx;
      rightEdge = tx + labelW;
    } else if (rightEdge > width - 8) {
      anchor = "end";
      tx = Math.min(width - 8, px + 4);
      leftEdge = tx - labelW;
      rightEdge = tx;
    }
    if (leftEdge < lastLabelRight + AXIS_LABEL_GAP) {
      continue;
    }
    lastLabelRight = rightEdge;
    xAxis.appendChild(
      svgEl(
        "text",
        {
          x: tx.toFixed(1),
          y: plot.y + plot.h + 18,
          "text-anchor": anchor,
          fill: tokens.body,
          "font-size": 11,
        },
        label,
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
