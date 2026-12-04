// Shapes of the Dashboards commands. They follow the serde output of `kh-dash` and
// `kh_service::dashboards`; `scripts/check-contract.sh` compares them with real results.

export type Aggregate = "sum" | "count" | "average" | "smallest" | "largest" | "middle";
export type ChartKind = "bar" | "stackedBar" | "line" | "area" | "pie" | "donut" | "scatter";
export type GroupBy = "value" | "month" | "week";
export type Order = "label" | "largest" | "smallest";

export type Test =
  | { op: "equals"; value: string }
  | { op: "notEquals"; value: string }
  | { op: "oneOf"; values: string[] }
  | { op: "contains"; text: string }
  | { op: "atLeast"; value: number }
  | { op: "atMost"; value: number }
  | { op: "between"; min: number; max: number }
  | { op: "dateBetween"; from?: string; to?: string };

export interface Tile {
  title: string;
  aggregate: Aggregate;
  column?: string;
}

export interface Filter {
  column: string;
  test: Test;
}

export interface Group {
  column: string;
  by: GroupBy;
  order?: Order;
}

export interface Measure {
  aggregate: Aggregate;
  column?: string;
}

export interface Chart {
  title: string;
  kind: ChartKind;
  group?: Group;
  measure?: Measure;
  stack?: string;
  x?: string;
  y?: string;
}

export interface Dashboard {
  version: number;
  name: string;
  tiles: Tile[];
  filters: Filter[];
  charts: Chart[];
}

export type DashTableKind = "csv" | "xlsx";

export interface TableFile {
  id: string;
  name: string;
  sizeBytes: number;
  kind: DashTableKind;
}

export interface DashboardFile {
  id: string;
  name: string;
  sizeBytes: number;
}

export interface DashFiles {
  tables: TableFile[];
  dashboards: DashboardFile[];
}

export interface FileRef {
  id: string;
  name: string;
}

/** Columns the dashboard names that the table cannot give. */
export interface Problems {
  missing: string[];
  repeated: string[];
}

export interface DashState {
  dashboard: Dashboard;
  file: FileRef | null;
  unsaved: boolean;
  problems: Problems;
  journalFailed: boolean;
}

export interface DashSession {
  sessionId: string;
  sourceName: string;
  sheet: string | null;
  rowCount: number;
  columns: string[];
  state: DashState;
  recovered: boolean;
}

/** What reading the source file again gave. `reread` is true only when the file was read again. */
export interface Reread {
  reread: boolean;
  problem: string | null;
  rowCount: number;
  columns: string[];
  state: DashState;
}

export interface Skipped {
  emptyCells: number;
  notNumbers: number;
  emptyDates: number;
  unreadableDates: number;
  ambiguousDates: number;
  decimalCommas: number;
}

export interface FilterResult {
  empty: number;
  unreadable: number;
  ambiguous: number;
}

export interface TileResult {
  title: string;
  aggregate: Aggregate;
  column: string | null;
  value: number | null;
  counted: number;
  skipped: Skipped;
  blocked: Problems | null;
}

export type Role = "normal" | "empty" | "other";

export interface Category {
  label: string;
  role: Role;
}

export interface Series {
  name: string;
  role: Role;
  values?: (number | null)[];
  points?: [number, number][];
}

export interface ChartResult {
  title: string;
  kind: ChartKind;
  categories: Category[];
  series: Series[];
  groupsCombined: number;
  seriesCombined: number;
  pointsTotal: number;
  pointsShown: number;
  negativeDropped: number;
  skipped: Skipped;
  blocked: Problems | null;
}

export interface Evaluation {
  rowsInSource: number;
  rowsMatched: number;
  missingColumns: string[];
  repeatedColumns: string[];
  filters: FilterResult[];
  tiles: TileResult[];
  charts: ChartResult[];
}
