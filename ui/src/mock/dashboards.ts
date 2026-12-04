import type {
  Aggregate,
  Category,
  Chart,
  ChartResult,
  Dashboard,
  DashFiles,
  DashSession,
  DashState,
  Evaluation,
  Filter,
  FilterResult,
  Problems,
  Reread,
  Role,
  Series,
  Skipped,
  Tile,
  TileResult,
} from "../screens/dashboards/types.js";
import type { MockHandlers } from "./types.js";

interface MockTable {
  columns: string[];
  rows: string[][];
}

const SALES_TABLE: MockTable = {
  columns: ["date", "market", "product", "quantity", "amount"],
  rows: [
    ["2026-01-05", "Kisenyi", "Beans", "20", "100"],
    ["2026-01-12", "Owino", "Beans", "10", "50"],
    ["2026-01-20", "Nakawa", "Maize", "18", "90"],
    ["2026-02-01", "Owino", "Maize", "15", "75"],
    ["2026-02-14", "Kisenyi", "Beans", "25", "125"],
    ["2026-02-22", "Nakawa", "Rice", "30", "210"],
    ["2026-03-02", "Kisenyi", "Maize", "12", "abc"],
    ["2026-03-09", "Nakawa", "Beans", "22", "140"],
    ["2026-03-15", "Owino", "Maize", "40", "300"],
    ["2026-03-21", "Kisenyi", "Rice", "16", "180"],
  ],
};

const STOCK_SHEETS: Record<string, MockTable> = {
  Stock: {
    columns: ["date", "market", "product", "bags", "value"],
    rows: [
      ["2026-01-08", "Kisenyi", "Beans", "14", "420"],
      ["2026-01-19", "Owino", "Maize", "22", "550"],
      ["2026-02-11", "Nakawa", "Rice", "18", "720"],
      ["2026-03-04", "Kisenyi", "Maize", "11", "275"],
      ["2026-03-18", "Owino", "Beans", "19", "570"],
    ],
  },
  Summary: {
    columns: ["market", "bags", "value"],
    rows: [
      ["Kisenyi", "25", "695"],
      ["Owino", "41", "1120"],
      ["Nakawa", "18", "720"],
    ],
  },
};

const MAX_OPEN = 3;
const ISO_DATE_RE = /^(\d{4})-(\d{2})-(\d{2})$/;

const files: DashFiles = {
  tables: [
    { id: "f-sales", name: "sales.csv", sizeBytes: 4_200, kind: "csv" },
    { id: "f-stock", name: "stock.xlsx", sizeBytes: 18_400, kind: "xlsx" },
  ],
  dashboards: [
    { id: "f-weekly", name: "Weekly.khdash", sizeBytes: 620 },
    { id: "f-old-cols", name: "Last quarter (missing column).khdash", sizeBytes: 480 },
  ],
};

const savedDashboards = new Map<string, Dashboard>([
  [
    "f-weekly",
    {
      version: 1,
      name: "Weekly sales",
      tiles: [
        { title: "Total sales", aggregate: "sum", column: "amount" },
        { title: "Average sale", aggregate: "average", column: "amount" },
        { title: "Rows", aggregate: "count" },
      ],
      filters: [],
      charts: [
        {
          title: "Sales by market",
          kind: "bar",
          group: { column: "market", by: "value", order: "largest" },
          measure: { aggregate: "sum", column: "amount" },
        },
        {
          title: "Monthly trend",
          kind: "line",
          group: { column: "date", by: "month", order: "label" },
          measure: { aggregate: "sum", column: "amount" },
        },
      ],
    },
  ],
  [
    "f-old-cols",
    {
      version: 1,
      name: "Last quarter",
      tiles: [
        { title: "Total revenue", aggregate: "sum", column: "revenue_ugx" },
        { title: "Total sales", aggregate: "sum", column: "amount" },
      ],
      filters: [],
      charts: [
        {
          title: "Revenue by region",
          kind: "bar",
          group: { column: "region", by: "value", order: "largest" },
          measure: { aggregate: "sum", column: "revenue_ugx" },
        },
      ],
    },
  ],
]);

const SHEETS: Record<string, string[]> = {
  "f-sales": [],
  "f-stock": ["Stock", "Summary"],
};

interface MockOpen {
  dashboard: Dashboard;
  file: { id: string; name: string } | null;
  unsaved: boolean;
  table: MockTable;
  /** The id of the table file the session was opened on. */
  source: string;
}

const open = new Map<string, MockOpen>();
let nextId = 1;
let savedCount = 0;
/** Which table each saved dashboard was made from, as the service remembers it beside the file. */
const savedSources = new Map<string, string>([["f-weekly", "f-sales"]]);

function blank(name: string): Dashboard {
  return { version: 1, name, tiles: [], filters: [], charts: [] };
}

function emptySkipped(): Skipped {
  return { emptyCells: 0, notNumbers: 0, emptyDates: 0, unreadableDates: 0, ambiguousDates: 0, decimalCommas: 0 };
}

function columnProblems(columns: string[], wanted: (string | undefined)[]): Problems {
  const missing: string[] = [];
  const repeated: string[] = [];
  for (const name of wanted) {
    if (!name) continue;
    const count = columns.filter((c) => c === name).length;
    if (count === 0 && !missing.includes(name)) missing.push(name);
    else if (count > 1 && !repeated.includes(name)) repeated.push(name);
  }
  return { missing, repeated };
}

function problemsFor(o: MockOpen): Problems {
  const names: string[] = [];
  for (const t of o.dashboard.tiles) if (t.column) names.push(t.column);
  for (const f of o.dashboard.filters) names.push(f.column);
  for (const c of o.dashboard.charts) {
    for (const n of [c.group?.column, c.measure?.column, c.stack, c.x, c.y]) {
      if (n) names.push(n);
    }
  }
  return columnProblems(o.table.columns, names);
}

function stateOf(o: MockOpen): DashState {
  return {
    dashboard: structuredClone(o.dashboard),
    file: o.file ? { ...o.file } : null,
    unsaved: o.unsaved,
    problems: problemsFor(o),
    journalFailed: false,
  };
}

function get(args: Record<string, unknown>): MockOpen {
  const found = open.get(String(args.sessionId));
  if (!found) throw { code: "not-found", message: "That item could not be found." };
  return found;
}

function parseIsoDate(raw: string): Date | null {
  const m = ISO_DATE_RE.exec(raw.trim());
  if (!m) return null;
  const y = Number(m[1]);
  const mo = Number(m[2]);
  const d = Number(m[3]);
  const dt = new Date(Date.UTC(y, mo - 1, d));
  if (dt.getUTCFullYear() !== y || dt.getUTCMonth() !== mo - 1 || dt.getUTCDate() !== d) {
    return null;
  }
  return dt;
}

function isoWeekKey(dt: Date): string {
  const copy = new Date(Date.UTC(dt.getUTCFullYear(), dt.getUTCMonth(), dt.getUTCDate()));
  const day = copy.getUTCDay() || 7;
  copy.setUTCDate(copy.getUTCDate() + 4 - day);
  const yearStart = new Date(Date.UTC(copy.getUTCFullYear(), 0, 1));
  const weekNo = Math.ceil(((copy.getTime() - yearStart.getTime()) / 86_400_000 + 1) / 7);
  return `${copy.getUTCFullYear()}-W${String(weekNo).padStart(2, "0")}`;
}

function parseNum(raw: string): { kind: "empty" | "bad" | "ok"; value: number } {
  const trimmed = raw.trim();
  if (!trimmed) return { kind: "empty", value: 0 };
  const n = Number(trimmed);
  if (!Number.isFinite(n)) return { kind: "bad", value: 0 };
  return { kind: "ok", value: n };
}

function aggregateNums(agg: Aggregate, nums: number[], rowCount: number, hasColumn: boolean): number | null {
  if (agg === "count") {
    return hasColumn ? nums.length : rowCount;
  }
  if (nums.length === 0) return null;
  if (agg === "sum") return nums.reduce((a, b) => a + b, 0);
  if (agg === "average") return nums.reduce((a, b) => a + b, 0) / nums.length;
  if (agg === "smallest") return Math.min(...nums);
  if (agg === "largest") return Math.max(...nums);
  const sorted = [...nums].sort((a, b) => a - b);
  const mid = Math.floor(sorted.length / 2);
  return sorted.length % 2 === 1 ? sorted[mid] : (sorted[mid - 1] + sorted[mid]) / 2;
}

function applyFilters(table: MockTable, filters: Filter[]): { rows: string[][]; results: FilterResult[] } {
  let rows = table.rows;
  const results: FilterResult[] = [];
  for (const f of filters) {
    const colIdx = table.columns.indexOf(f.column);
    const res: FilterResult = { empty: 0, unreadable: 0, ambiguous: 0 };
    if (colIdx < 0) {
      results.push(res);
      continue;
    }
    const next: string[][] = [];
    for (const row of rows) {
      const cell = (row[colIdx] ?? "").trim();
      const test = f.test;
      let keep = false;
      if (test.op === "equals") {
        keep = cell === test.value;
      } else if (test.op === "notEquals") {
        keep = cell !== test.value;
      } else if (test.op === "oneOf") {
        keep = test.values.includes(cell);
      } else if (test.op === "contains") {
        keep = cell.toLowerCase().includes(test.text.toLowerCase());
      } else if (test.op === "atLeast" || test.op === "atMost" || test.op === "between") {
        const parsed = parseNum(cell);
        if (parsed.kind === "empty") res.empty += 1;
        else if (parsed.kind === "bad") res.unreadable += 1;
        else if (test.op === "atLeast") keep = parsed.value >= test.value;
        else if (test.op === "atMost") keep = parsed.value <= test.value;
        else keep = parsed.value >= test.min && parsed.value <= test.max;
      } else if (test.op === "dateBetween") {
        if (!cell) {
          res.empty += 1;
        } else if (!parseIsoDate(cell)) {
          res.unreadable += 1;
        } else {
          const afterFrom = !test.from || cell >= test.from;
          const beforeTo = !test.to || cell <= test.to;
          keep = afterFrom && beforeTo;
        }
      }
      if (keep) next.push(row);
    }
    rows = next;
    results.push(res);
  }
  return { rows, results };
}

function evalTile(table: MockTable, rows: string[][], t: Tile): TileResult {
  const probs = columnProblems(table.columns, [t.column]);
  const blocked = probs.missing.length > 0 || probs.repeated.length > 0 ? probs : null;
  const skipped = emptySkipped();
  if (blocked) {
    return {
      title: t.title,
      aggregate: t.aggregate,
      column: t.column ?? null,
      value: null,
      counted: 0,
      skipped,
      blocked,
    };
  }
  if (!t.column) {
    return {
      title: t.title,
      aggregate: t.aggregate,
      column: null,
      value: rows.length,
      counted: rows.length,
      skipped,
      blocked: null,
    };
  }
  const idx = table.columns.indexOf(t.column);
  const nums: number[] = [];
  let filled = 0;
  for (const row of rows) {
    const raw = (row[idx] ?? "").trim();
    if (!raw) {
      skipped.emptyCells += 1;
      continue;
    }
    filled += 1;
    if (t.aggregate === "count") continue;
    const parsed = parseNum(raw);
    if (parsed.kind === "ok") nums.push(parsed.value);
    else skipped.notNumbers += 1;
  }
  const value =
    t.aggregate === "count" ? filled : aggregateNums(t.aggregate, nums, rows.length, true);
  return {
    title: t.title,
    aggregate: t.aggregate,
    column: t.column,
    value,
    counted: t.aggregate === "count" ? filled : nums.length,
    skipped,
    blocked: null,
  };
}

function evalChart(table: MockTable, rows: string[][], c: Chart): ChartResult {
  const skipped = emptySkipped();
  const wanted = [c.group?.column, c.measure?.column, c.stack, c.x, c.y];
  const probs = columnProblems(table.columns, wanted);
  const blocked = probs.missing.length > 0 || probs.repeated.length > 0 ? probs : null;
  const base: ChartResult = {
    title: c.title,
    kind: c.kind,
    categories: [],
    series: [],
    groupsCombined: 0,
    seriesCombined: 0,
    pointsTotal: 0,
    pointsShown: 0,
    negativeDropped: 0,
    skipped,
    blocked,
  };
  if (blocked) return base;

  if (c.kind === "scatter") {
    const xIdx = table.columns.indexOf(c.x ?? "");
    const yIdx = table.columns.indexOf(c.y ?? "");
    const points: [number, number][] = [];
    for (const row of rows) {
      const px = parseNum(row[xIdx] ?? "");
      const py = parseNum(row[yIdx] ?? "");
      if (px.kind === "empty" || py.kind === "empty") {
        skipped.emptyCells += 1;
        continue;
      }
      if (px.kind === "bad" || py.kind === "bad") {
        skipped.notNumbers += 1;
        continue;
      }
      points.push([px.value, py.value]);
    }
    return {
      ...base,
      series: [{ name: c.title || `${c.x} vs ${c.y}`, role: "normal", points }],
      pointsTotal: points.length,
      pointsShown: points.length,
    };
  }

  const group = c.group;
  if (!group) return base;
  const gIdx = table.columns.indexOf(group.column);
  const sIdx = c.stack ? table.columns.indexOf(c.stack) : -1;
  const mAgg: Aggregate = c.measure?.aggregate ?? "count";
  const mCol = c.measure?.column;
  const mIdx = mCol ? table.columns.indexOf(mCol) : -1;

  interface Bucket {
    label: string;
    role: Role;
    bySeries: Map<string, { role: Role; nums: number[]; rows: number }>;
  }
  const buckets = new Map<string, Bucket>();
  const seriesOrder = new Map<string, Role>();

  for (const row of rows) {
    const rawGroup = (row[gIdx] ?? "").trim();
    let gKey = rawGroup;
    let gRole: Role = "normal";
    if (group.by === "month" || group.by === "week") {
      if (!rawGroup) {
        skipped.emptyDates += 1;
        continue;
      }
      const dt = parseIsoDate(rawGroup);
      if (!dt) {
        skipped.unreadableDates += 1;
        continue;
      }
      gKey = group.by === "month" ? rawGroup.slice(0, 7) : isoWeekKey(dt);
    } else if (!rawGroup) {
      gKey = "__empty__";
      gRole = "empty";
    }

    let sKey = c.title || mCol || "Rows";
    let sRole: Role = "normal";
    if (sIdx >= 0) {
      const rawSeries = (row[sIdx] ?? "").trim();
      if (!rawSeries) {
        sKey = "__empty__";
        sRole = "empty";
      } else {
        sKey = rawSeries;
      }
    }
    if (!seriesOrder.has(sKey)) seriesOrder.set(sKey, sRole);

    let bucket = buckets.get(gKey);
    if (!bucket) {
      bucket = { label: gRole === "empty" ? "(empty)" : gKey, role: gRole, bySeries: new Map() };
      buckets.set(gKey, bucket);
    }
    let cell = bucket.bySeries.get(sKey);
    if (!cell) {
      cell = { role: sRole, nums: [], rows: 0 };
      bucket.bySeries.set(sKey, cell);
    }

    if (mIdx < 0) {
      cell.rows += 1;
    } else {
      const rawVal = (row[mIdx] ?? "").trim();
      if (!rawVal) {
        skipped.emptyCells += 1;
      } else if (mAgg === "count") {
        cell.nums.push(1);
        cell.rows += 1;
      } else {
        const parsed = parseNum(rawVal);
        if (parsed.kind === "ok") {
          cell.nums.push(parsed.value);
          cell.rows += 1;
        } else {
          skipped.notNumbers += 1;
        }
      }
    }
  }

  const bucketList = [...buckets.values()];
  const bucketTotal = (b: Bucket): number => {
    let sum = 0;
    for (const s of b.bySeries.values()) {
      const v = aggregateNums(mAgg, s.nums, s.rows, mIdx >= 0);
      if (v !== null) sum += v;
    }
    return sum;
  };

  if (group.by === "month" || group.by === "week" || (group.order ?? "label") === "label") {
    bucketList.sort((a, b) => a.label.localeCompare(b.label));
  } else if (group.order === "largest") {
    bucketList.sort((a, b) => bucketTotal(b) - bucketTotal(a));
  } else {
    bucketList.sort((a, b) => bucketTotal(a) - bucketTotal(b));
  }

  const categories: Category[] = bucketList.map((b) => ({ label: b.label, role: b.role }));
  const series: Series[] = [...seriesOrder.entries()].map(([sKey, sRole]) => ({
    name: sRole === "empty" ? "(empty)" : sKey,
    role: sRole,
    values: bucketList.map((b) => {
      const entry = b.bySeries.get(sKey);
      if (!entry) return null;
      return aggregateNums(mAgg, entry.nums, entry.rows, mIdx >= 0);
    }),
  }));

  let negativeDropped = 0;
  if (c.kind === "pie" || c.kind === "donut") {
    const first = series[0];
    if (first?.values) {
      for (const v of first.values) {
        if (v !== null && v < 0) negativeDropped += 1;
      }
    }
  }

  return { ...base, categories, series, negativeDropped };
}

function evaluate(o: MockOpen): Evaluation {
  const { rows, results: filterResults } = applyFilters(o.table, o.dashboard.filters);
  const probs = problemsFor(o);
  return {
    rowsInSource: o.table.rows.length,
    rowsMatched: rows.length,
    missingColumns: probs.missing,
    repeatedColumns: probs.repeated,
    filters: filterResults,
    tiles: o.dashboard.tiles.map((t) => evalTile(o.table, rows, t)),
    charts: o.dashboard.charts.map((c) => evalChart(o.table, rows, c)),
  };
}

export const dashboardsHandlers: MockHandlers = {
  dash_files: () => structuredClone(files),
  dash_sheets: (args) => [...(SHEETS[String(args.fileId)] ?? [])],
  dash_open_source: (args): DashSession => {
    if (open.size >= MAX_OPEN) {
      throw { code: "too-many-dashboards", message: "Too many dashboards are open. Close one first." };
    }
    const file = files.tables.find((f) => f.id === args.fileId);
    if (!file) throw { code: "not-found", message: "That item could not be found." };
    let sheet: string | null = null;
    let table: MockTable = SALES_TABLE;
    if (file.kind === "xlsx") {
      const sheetNames = SHEETS[file.id] ?? ["Stock"];
      sheet = typeof args.sheet === "string" && args.sheet ? args.sheet : sheetNames[0];
      table = STOCK_SHEETS[sheet] ?? STOCK_SHEETS.Stock;
    }
    const sessionId = `d${nextId++}`;
    const o: MockOpen = {
      dashboard: blank(file.name.replace(/\.[^.]+$/, "")),
      file: null,
      unsaved: false,
      table,
      source: file.id,
    };
    open.set(sessionId, o);
    return {
      sessionId,
      sourceName: file.name,
      sheet,
      rowCount: table.rows.length,
      columns: [...table.columns],
      state: stateOf(o),
      recovered: false,
    };
  },
  dash_close: (args) => {
    open.delete(String(args.sessionId));
  },
  dash_state: (args) => stateOf(get(args)),
  dash_columns: (args) => problemsFor(get(args)),
  dash_new: (args) => {
    const o = get(args);
    o.dashboard = blank(String(args.name ?? "").trim());
    o.file = null;
    o.unsaved = true;
    return stateOf(o);
  },
  dash_load: (args) => {
    const o = get(args);
    const file = files.dashboards.find((f) => f.id === args.fileId);
    const loaded = file ? savedDashboards.get(file.id) : undefined;
    if (!file || !loaded) {
      throw { code: "not-a-dashboard", message: "That file is not a Kola Hub dashboard." };
    }
    o.dashboard = structuredClone(loaded);
    o.file = { id: file.id, name: file.name };
    o.unsaved = false;
    return stateOf(o);
  },
  dash_set: (args) => {
    const o = get(args);
    o.dashboard = structuredClone(args.dashboard as Dashboard);
    o.unsaved = true;
    return stateOf(o);
  },
  dash_save: (args) => {
    const o = get(args);
    const name = o.file
      ? `${o.file.name.replace(/\.khdash$/, "")} (saved${savedCount++ > 0 ? ` ${savedCount}` : ""}).khdash`
      : `${o.dashboard.name || "Dashboard"}.khdash`;
    const saved = { id: `f-dash-${nextId++}`, name };
    if (!o.file) o.file = saved;
    savedDashboards.set(saved.id, structuredClone(o.dashboard));
    savedSources.set(saved.id, o.source);
    files.dashboards.push({ id: saved.id, name, sizeBytes: 600 });
    o.unsaved = false;
    return saved;
  },
  dash_export_xlsx: (args) => {
    const o = get(args);
    const name = `${o.dashboard.name || "Dashboard"}.xlsx`;
    const saved = { id: `f-xlsx-${nextId++}`, name };
    files.tables.push({ id: saved.id, name, sizeBytes: 4000, kind: "xlsx" });
    return saved;
  },
  dash_refresh: (args) => evaluate(get(args)),
  dash_open_saved: (args): DashSession => {
    const file = files.dashboards.find((f) => f.id === args.fileId);
    const loaded = file ? savedDashboards.get(file.id) : undefined;
    if (!file || !loaded) {
      throw { code: "not-a-dashboard", message: "That file is not a Kola Hub dashboard." };
    }
    const sourceId = savedSources.get(file.id);
    if (!sourceId) {
      throw {
        code: "source-unknown",
        message:
          "This dashboard does not remember its table. Open the table first, then load the dashboard on it.",
      };
    }
    const session = dashboardsHandlers.dash_open_source({ fileId: sourceId, sheet: null }) as DashSession;
    const o = get({ sessionId: session.sessionId });
    o.dashboard = structuredClone(loaded);
    o.file = { id: file.id, name: file.name };
    session.state = stateOf(o);
    return session;
  },
  dash_reread: (args): Reread => {
    const o = get(args);
    return {
      reread: true,
      problem: null,
      rowCount: o.table.rows.length,
      columns: [...o.table.columns],
      state: stateOf(o),
    };
  },
  dash_save_picture: (args) => {
    const kind = args.kind === "svg" ? "svg" : "png";
    const base = String(args.suggestedName || "dashboard").replace(/\.(png|svg)$/, "");
    return `${base}.${kind}`;
  },
};
