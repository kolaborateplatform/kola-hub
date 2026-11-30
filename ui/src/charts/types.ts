export interface ChartLabels {
  empty?: string;
  other?: string;
  category?: string;
  value?: string;
  series?: string;
  share?: string;
  total?: string;
  xAxis?: string;
  yAxis?: string;
}

export interface ChartOptions {
  title: string;
  subtitle?: string;
  width?: number;
  height?: number;
  xLabel?: string;
  yLabel?: string;
  showLegend?: boolean;
  showDirectLabels?: boolean;
  wholeValues?: boolean;
  valueFormat?: (value: number) => string;
  labels?: ChartLabels;
}

export interface CategorySeries {
  name: string;
  values: number[];
}

export interface CategoryChartData {
  categories: string[];
  series: CategorySeries[];
}

export interface SliceDatum {
  label: string;
  value: number;
}

export interface PieChartData {
  slices: SliceDatum[];
  maxSlices?: number;
}

export interface ScatterPoint {
  x: number;
  y: number;
  label?: string;
}

export interface ScatterSeries {
  name: string;
  points: ScatterPoint[];
}

export interface ScatterChartData {
  series: ScatterSeries[];
}

export type ChartSpec =
  | { kind: "bar"; data: CategoryChartData; options: ChartOptions }
  | { kind: "stackedBar"; data: CategoryChartData; options: ChartOptions }
  | { kind: "line"; data: CategoryChartData; options: ChartOptions }
  | { kind: "area"; data: CategoryChartData; options: ChartOptions }
  | { kind: "pie"; data: PieChartData; options: ChartOptions }
  | { kind: "donut"; data: PieChartData; options: ChartOptions }
  | { kind: "scatter"; data: ScatterChartData; options: ChartOptions };

export interface ResolvedLabels {
  empty: string;
  other: string;
  category: string;
  value: string;
  series: string;
  share: string;
  total: string;
  xAxis: string;
  yAxis: string;
}

export const DEFAULT_CHART_WIDTH = 620;
export const DEFAULT_CHART_HEIGHT = 360;

export function resolveLabels(labels?: ChartLabels): ResolvedLabels {
  return {
    empty: labels?.empty ?? "No data to show",
    other: labels?.other ?? "Other",
    category: labels?.category ?? "Category",
    value: labels?.value ?? "Value",
    series: labels?.series ?? "Series",
    share: labels?.share ?? "Share",
    total: labels?.total ?? "Total",
    xAxis: labels?.xAxis ?? "X",
    yAxis: labels?.yAxis ?? "Y",
  };
}
