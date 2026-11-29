import { chartDataTable, chartFigure } from "./a11y.js";
import { areaChart, barChart, lineChart, scatterChart, stackedBarChart } from "./cartesian.js";
import { exportChartPng, exportChartSvg, svgDataUrl, type PngExportOptions } from "./export.js";
import {
  buildSeriesPalette,
  mixHex,
  resolveBrandTokens,
  type BrandTokens,
  type MarkerShape,
  type PatternKind,
  type SeriesStyle,
} from "./palette.js";
import { donutChart, pieChart } from "./radial.js";
import {
  DEFAULT_CHART_HEIGHT,
  DEFAULT_CHART_WIDTH,
  type CategoryChartData,
  type CategorySeries,
  type ChartLabels,
  type ChartOptions,
  type ChartSpec,
  type PieChartData,
  type ScatterChartData,
  type ScatterPoint,
  type ScatterSeries,
  type SliceDatum,
} from "./types.js";

export {
  areaChart,
  barChart,
  buildSeriesPalette,
  chartDataTable,
  chartFigure,
  DEFAULT_CHART_HEIGHT,
  DEFAULT_CHART_WIDTH,
  donutChart,
  exportChartPng,
  exportChartSvg,
  svgDataUrl,
  lineChart,
  mixHex,
  pieChart,
  resolveBrandTokens,
  scatterChart,
  stackedBarChart,
};

export type {
  BrandTokens,
  CategoryChartData,
  CategorySeries,
  ChartLabels,
  ChartOptions,
  ChartSpec,
  MarkerShape,
  PatternKind,
  PieChartData,
  PngExportOptions,
  ScatterChartData,
  ScatterPoint,
  ScatterSeries,
  SeriesStyle,
  SliceDatum,
};

export function renderChart(spec: ChartSpec): SVGSVGElement {
  switch (spec.kind) {
    case "bar":
      return barChart(spec.data, spec.options);
    case "stackedBar":
      return stackedBarChart(spec.data, spec.options);
    case "line":
      return lineChart(spec.data, spec.options);
    case "area":
      return areaChart(spec.data, spec.options);
    case "pie":
      return pieChart(spec.data, spec.options);
    case "donut":
      return donutChart(spec.data, spec.options);
    case "scatter":
      return scatterChart(spec.data, spec.options);
  }
}
