import type {
  Dashboard,
  DashFiles,
  DashSession,
  DashState,
  Evaluation,
  Problems,
} from "../screens/dashboards/types.js";
import type { MockHandlers } from "./types.js";

const TABLE_COLUMNS = ["date", "market", "product", "amount"];
const TABLE_ROWS: string[][] = [
  ["2026-01-05", "Kisenyi", "Beans", "100"],
  ["2026-01-20", "Owino", "Beans", "50"],
  ["2026-02-01", "Owino", "Maize", "75"],
  ["2026-02-14", "Kisenyi", "Beans", "125"],
  ["2026-03-02", "Kisenyi", "Maize", "abc"],
  ["2026-03-15", "Owino", "Maize", "300"],
];
const MAX_OPEN = 3;

const files: DashFiles = {
  tables: [
    { id: "f-sales", name: "sales.csv", sizeBytes: 4_200, kind: "csv" },
    { id: "f-stock", name: "stock.xlsx", sizeBytes: 18_400, kind: "xlsx" },
  ],
  dashboards: [{ id: "f-weekly", name: "Weekly.khdash", sizeBytes: 620 }],
};

const SHEETS: Record<string, string[]> = { "f-sales": [], "f-stock": ["Stock", "Other"] };

interface MockOpen {
  dashboard: Dashboard;
  file: { id: string; name: string } | null;
  unsaved: boolean;
  columns: string[];
}

const open = new Map<string, MockOpen>();
let nextId = 1;
let savedCount = 0;

function blank(name: string): Dashboard {
  return { version: 1, name, tiles: [], filters: [], charts: [] };
}

function problemsFor(o: MockOpen): Problems {
  const names = new Set<string>();
  for (const t of o.dashboard.tiles) if (t.column) names.add(t.column);
  for (const f of o.dashboard.filters) names.add(f.column);
  for (const c of o.dashboard.charts) {
    for (const n of [c.group?.column, c.measure?.column, c.stack, c.x, c.y]) {
      if (n) names.add(n);
    }
  }
  return { missing: [...names].filter((n) => !o.columns.includes(n)), repeated: [] };
}

function stateOf(o: MockOpen): DashState {
  return {
    dashboard: o.dashboard,
    file: o.file,
    unsaved: o.unsaved,
    problems: problemsFor(o),
  };
}

function get(args: Record<string, unknown>): MockOpen {
  const found = open.get(String(args.sessionId));
  if (!found) throw { code: "not-found", message: "That item could not be found." };
  return found;
}

function numberAt(column: string): number[] {
  const at = TABLE_COLUMNS.indexOf(column);
  return TABLE_ROWS.map((r) => Number(r[at])).filter((n) => Number.isFinite(n));
}

function evaluate(o: MockOpen): Evaluation {
  const skipped = { emptyCells: 0, notNumbers: 0, emptyDates: 0, unreadableDates: 0 };
  const missing = problemsFor(o).missing;
  return {
    rowsInSource: TABLE_ROWS.length,
    rowsMatched: TABLE_ROWS.length,
    missingColumns: missing,
    repeatedColumns: [],
    filters: o.dashboard.filters.map(() => ({ empty: 0, unreadable: 0 })),
    tiles: o.dashboard.tiles.map((t) => {
      const blocked = t.column && missing.includes(t.column) ? { missing: [t.column], repeated: [] } : null;
      const nums = t.column && !blocked ? numberAt(t.column) : [];
      const total = nums.reduce((a, b) => a + b, 0);
      const value =
        blocked || nums.length === 0
          ? t.aggregate === "count" && !blocked
            ? TABLE_ROWS.length
            : null
          : t.aggregate === "average"
            ? total / nums.length
            : t.aggregate === "smallest"
              ? Math.min(...nums)
              : t.aggregate === "largest"
                ? Math.max(...nums)
                : t.aggregate === "count"
                  ? nums.length
                  : total;
      return {
        title: t.title,
        aggregate: t.aggregate,
        column: t.column ?? null,
        value,
        counted: nums.length,
        skipped: { ...skipped, notNumbers: t.column === "amount" ? 1 : 0 },
        blocked,
      };
    }),
    charts: o.dashboard.charts.map((c) => ({
      title: c.title,
      kind: c.kind,
      categories: [
        { label: "Kisenyi", role: "normal" as const },
        { label: "Owino", role: "normal" as const },
      ],
      series: [{ name: c.title, role: "normal" as const, values: [225, 425] }],
      groupsCombined: 0,
      seriesCombined: 0,
      pointsTotal: 0,
      pointsShown: 0,
      negativeDropped: 0,
      skipped,
      blocked: null,
    })),
  };
}

export const dashboardsHandlers: MockHandlers = {
  dash_files: () => structuredClone(files),
  dash_sheets: (args) => SHEETS[String(args.fileId)] ?? [],
  dash_open_source: (args): DashSession => {
    if (open.size >= MAX_OPEN) {
      throw { code: "too-many-dashboards", message: "Too many dashboards are open. Close one first." };
    }
    const file = files.tables.find((f) => f.id === args.fileId);
    if (!file) throw { code: "not-found", message: "That item could not be found." };
    const sheet = file.kind === "xlsx" ? String(args.sheet ?? SHEETS[file.id]?.[0] ?? "") : null;
    const sessionId = `d${nextId++}`;
    const o: MockOpen = {
      dashboard: blank(file.name.replace(/\.[^.]+$/, "")),
      file: null,
      unsaved: false,
      columns: [...TABLE_COLUMNS],
    };
    open.set(sessionId, o);
    return {
      sessionId,
      sourceName: file.name,
      sheet,
      rowCount: TABLE_ROWS.length,
      columns: [...TABLE_COLUMNS],
      state: stateOf(o),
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
    if (!file) {
      throw { code: "not-a-dashboard", message: "That file is not a Kola Hub dashboard." };
    }
    o.dashboard = blank("Weekly");
    o.dashboard.tiles.push({ title: "Total", aggregate: "sum", column: "amount" });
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
    files.dashboards.push({ id: saved.id, name, sizeBytes: 600 });
    o.unsaved = false;
    return saved;
  },
  dash_refresh: (args) => evaluate(get(args)),
};
