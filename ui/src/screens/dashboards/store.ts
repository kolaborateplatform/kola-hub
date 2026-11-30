import { t } from "../../i18n.js";
import {
  clearSuccessNotice,
  dropNotice,
  refreshProjectData,
  renderApp,
  setNotice,
  showError,
  state,
} from "../../state.js";
import { dashApi } from "./api.js";
import type {
  Aggregate,
  ChartKind,
  Dashboard,
  DashFiles,
  DashSession,
  Evaluation,
  GroupBy,
  Order,
  Test,
} from "./types.js";

export const MAX_TILES = 24;
export const MAX_FILTERS = 12;
export const MAX_CHARTS = 24;
const MAX_HISTORY = 50;
const TABLE_PAGE_SIZE = 50;

export type FilterOp = Test["op"];

export interface TileDraft {
  title: string;
  aggregate: Aggregate;
  column: string;
}

export interface FilterDraft {
  column: string;
  op: FilterOp;
  value: string;
  valuesText: string;
  min: string;
  max: string;
  from: string;
  to: string;
}

export interface ChartDraft {
  title: string;
  kind: ChartKind;
  groupColumn: string;
  groupBy: GroupBy;
  order: Order;
  measureAggregate: Aggregate;
  measureColumn: string;
  stack: string;
  x: string;
  y: string;
}

export type EditorState =
  | { kind: "tile"; index: number | null; draft: TileDraft; error: string | null }
  | { kind: "filter"; index: number | null; draft: FilterDraft; error: string | null }
  | { kind: "chart"; index: number | null; draft: ChartDraft; error: string | null };

export interface DashStore {
  projectId: string | null;
  files: DashFiles | null;
  loadingFiles: boolean;
  visibleTables: number;
  sheetsByFile: Record<string, string[]>;
  selectedSheetByFile: Record<string, string>;
  loadingSheetsFor: string | null;
  session: DashSession | null;
  evaluation: Evaluation | null;
  nameDraft: string;
  selectedSavedId: string;
  undoStack: Dashboard[];
  redoStack: Dashboard[];
  editor: EditorState | null;
  scrollTop: number;
  pendingFocusKey: string | null;
  /** True while the screen asks whether to leave the table with unsaved changes. */
  confirmLeave: boolean;
  /** Set while the screen asks whether to replace unsaved changes with a saved or a new dashboard. */
  confirmReplace: { fileId: string | null } | null;
}

export const dashStore: DashStore = {
  projectId: null,
  files: null,
  loadingFiles: false,
  visibleTables: TABLE_PAGE_SIZE,
  sheetsByFile: {},
  selectedSheetByFile: {},
  loadingSheetsFor: null,
  session: null,
  evaluation: null,
  nameDraft: "",
  selectedSavedId: "",
  undoStack: [],
  redoStack: [],
  editor: null,
  scrollTop: 0,
  pendingFocusKey: null,
  confirmLeave: false,
  confirmReplace: null,
};

let filesRequest = 0;
let openRequest = 0;

export function syncProjectScope(): void {
  const currentId = state.activeProject?.id ?? null;
  if (dashStore.projectId === currentId) return;
  const oldSessionId = dashStore.session?.sessionId ?? null;
  dashStore.projectId = currentId;
  dashStore.files = null;
  dashStore.loadingFiles = false;
  dashStore.visibleTables = TABLE_PAGE_SIZE;
  dashStore.sheetsByFile = {};
  dashStore.selectedSheetByFile = {};
  dashStore.loadingSheetsFor = null;
  dashStore.session = null;
  dashStore.evaluation = null;
  dashStore.nameDraft = "";
  dashStore.selectedSavedId = "";
  dashStore.undoStack = [];
  dashStore.redoStack = [];
  dashStore.editor = null;
  dashStore.scrollTop = 0;
  dashStore.pendingFocusKey = null;
  dashStore.confirmLeave = false;
  if (oldSessionId) {
    void dashApi.close(oldSessionId).catch(() => undefined);
  }
}

export async function loadDashFiles(): Promise<void> {
  const pid = state.activeProject?.id;
  if (!pid) return;
  const req = ++filesRequest;
  dashStore.loadingFiles = true;
  try {
    const result = await dashApi.files(pid);
    if (req !== filesRequest || state.activeProject?.id !== pid) return;
    dashStore.files = result;
    dashStore.loadingFiles = false;
    if (
      dashStore.selectedSavedId &&
      !result.dashboards.some((d) => d.id === dashStore.selectedSavedId)
    ) {
      dashStore.selectedSavedId = "";
    }
    renderApp();
  } catch (err) {
    if (req !== filesRequest) return;
    dashStore.loadingFiles = false;
    showError(err);
  }
}

export async function loadSheetsForFile(fileId: string): Promise<void> {
  const pid = state.activeProject?.id;
  if (!pid) return;
  dashStore.loadingSheetsFor = fileId;
  renderApp();
  try {
    const sheets = await dashApi.sheets(pid, fileId);
    if (state.activeProject?.id !== pid) return;
    dashStore.sheetsByFile[fileId] = sheets;
    if (sheets.length > 0 && !dashStore.selectedSheetByFile[fileId]) {
      dashStore.selectedSheetByFile[fileId] = sheets[0];
    }
    dashStore.loadingSheetsFor = null;
    renderApp();
  } catch (err) {
    dashStore.loadingSheetsFor = null;
    showError(err);
  }
}

export async function openDashSource(fileId: string, sheet: string | null): Promise<void> {
  const pid = state.activeProject?.id;
  if (!pid) return;
  dropNotice();
  const req = ++openRequest;
  try {
    if (dashStore.session) {
      await dashApi.close(dashStore.session.sessionId).catch(() => undefined);
      dashStore.session = null;
      dashStore.evaluation = null;
    }
    const session = await dashApi.openSource(pid, fileId, sheet);
    const evaluation = await dashApi.refresh(session.sessionId);
    if (req !== openRequest || state.activeProject?.id !== pid) {
      await dashApi.close(session.sessionId).catch(() => undefined);
      return;
    }
    dashStore.session = session;
    dashStore.evaluation = evaluation;
    dashStore.nameDraft = session.state.dashboard.name;
    dashStore.undoStack = [];
    dashStore.redoStack = [];
    dashStore.editor = null;
    dashStore.scrollTop = 0;
    dashStore.confirmLeave = false;
    dashStore.confirmReplace = null;
    if (session.recovered) setNotice("amber", t("dashboards.recoveredNotice"));
    renderApp();
  } catch (err) {
    showError(err);
  }
}

/** "Change table": asks first when the dashboard has changes that are not saved. */
export function requestChangeTable(): void {
  if (dashStore.session?.state.unsaved) {
    dashStore.confirmLeave = true;
    renderApp();
    return;
  }
  void closeDashSession();
}

export function keepWorking(): void {
  dashStore.confirmLeave = false;
  dashStore.confirmReplace = null;
  renderApp();
}

export async function closeDashSession(): Promise<void> {
  clearSuccessNotice();
  openRequest += 1;
  dashStore.confirmLeave = false;
  dashStore.confirmReplace = null;
  const old = dashStore.session;
  dashStore.session = null;
  dashStore.evaluation = null;
  dashStore.nameDraft = "";
  dashStore.undoStack = [];
  dashStore.redoStack = [];
  dashStore.editor = null;
  dashStore.scrollTop = 0;
  if (old) {
    await dashApi.close(old.sessionId).catch(() => undefined);
  }
  await loadDashFiles();
  renderApp();
}

export async function applyDashboard(next: Dashboard, pushUndo = true): Promise<boolean> {
  const session = dashStore.session;
  if (!session) return false;
  const previous = structuredClone(session.state.dashboard);
  try {
    const nextState = await dashApi.set(session.sessionId, next);
    const evaluation = await dashApi.refresh(session.sessionId);
    if (dashStore.session?.sessionId !== session.sessionId) return false;
    if (pushUndo) {
      dashStore.undoStack.push(previous);
      if (dashStore.undoStack.length > MAX_HISTORY) dashStore.undoStack.shift();
      dashStore.redoStack = [];
    }
    session.state = nextState;
    dashStore.evaluation = evaluation;
    dashStore.nameDraft = nextState.dashboard.name;
    renderApp();
    return true;
  } catch (err) {
    showError(err);
    return false;
  }
}

export async function runDashUndo(): Promise<void> {
  const session = dashStore.session;
  if (!session || dashStore.undoStack.length === 0) return;
  const prev = dashStore.undoStack.pop()!;
  const current = structuredClone(session.state.dashboard);
  try {
    const nextState = await dashApi.set(session.sessionId, prev);
    const evaluation = await dashApi.refresh(session.sessionId);
    if (dashStore.session?.sessionId !== session.sessionId) return;
    dashStore.redoStack.push(current);
    session.state = nextState;
    dashStore.evaluation = evaluation;
    dashStore.nameDraft = nextState.dashboard.name;
    dashStore.editor = null;
    renderApp();
  } catch (err) {
    dashStore.undoStack.push(prev);
    showError(err);
  }
}

export async function runDashRedo(): Promise<void> {
  const session = dashStore.session;
  if (!session || dashStore.redoStack.length === 0) return;
  const next = dashStore.redoStack.pop()!;
  const current = structuredClone(session.state.dashboard);
  try {
    const nextState = await dashApi.set(session.sessionId, next);
    const evaluation = await dashApi.refresh(session.sessionId);
    if (dashStore.session?.sessionId !== session.sessionId) return;
    dashStore.undoStack.push(current);
    session.state = nextState;
    dashStore.evaluation = evaluation;
    dashStore.nameDraft = nextState.dashboard.name;
    dashStore.editor = null;
    renderApp();
  } catch (err) {
    dashStore.redoStack.push(next);
    showError(err);
  }
}

/**
 * Reads the table file again, then works out every number. The "refreshed" notice is shown only when
 * the file was really read again; otherwise the person is told the numbers are the earlier ones.
 */
export async function runDashRefresh(): Promise<void> {
  const session = dashStore.session;
  if (!session) return;
  try {
    const reread = await dashApi.reread(session.sessionId);
    const evaluation = await dashApi.refresh(session.sessionId);
    if (dashStore.session?.sessionId !== session.sessionId) return;
    session.state = reread.state;
    session.rowCount = reread.rowCount;
    session.columns = reread.columns;
    dashStore.evaluation = evaluation;
    if (reread.reread) {
      setNotice("green", t("dashboards.refreshedNotice", { source: session.sourceName }));
    } else {
      setNotice(
        "amber",
        t("dashboards.refreshFailedNotice", {
          source: session.sourceName,
          reason: reread.problem ?? "",
        }),
      );
    }
  } catch (err) {
    showError(err);
  }
}

/** Opens a saved dashboard together with the table it was made from. */
export async function openDashSaved(fileId: string): Promise<void> {
  const pid = state.activeProject?.id;
  if (!pid) return;
  dropNotice();
  const req = ++openRequest;
  try {
    if (dashStore.session) {
      await dashApi.close(dashStore.session.sessionId).catch(() => undefined);
      dashStore.session = null;
      dashStore.evaluation = null;
    }
    const session = await dashApi.openSaved(pid, fileId);
    const evaluation = await dashApi.refresh(session.sessionId);
    if (req !== openRequest || state.activeProject?.id !== pid) {
      await dashApi.close(session.sessionId).catch(() => undefined);
      return;
    }
    dashStore.session = session;
    dashStore.evaluation = evaluation;
    dashStore.nameDraft = session.state.dashboard.name;
    dashStore.undoStack = [];
    dashStore.redoStack = [];
    dashStore.editor = null;
    dashStore.scrollTop = 0;
    dashStore.confirmLeave = false;
    dashStore.confirmReplace = null;
    if (session.recovered) setNotice("amber", t("dashboards.recoveredNotice"));
    else setNotice("green", t("dashboards.loadedNotice", { name: session.state.dashboard.name }));
    renderApp();
  } catch (err) {
    // Chosen already, so that after picking a table the Load button is ready.
    dashStore.selectedSavedId = fileId;
    showError(err);
    renderApp();
  }
}

export async function runDashSave(): Promise<void> {
  const session = dashStore.session;
  if (!session) return;
  try {
    if (dashStore.nameDraft.trim() !== session.state.dashboard.name) {
      const renamed: Dashboard = {
        ...structuredClone(session.state.dashboard),
        name: dashStore.nameDraft.trim(),
      };
      session.state = await dashApi.set(session.sessionId, renamed);
    }
    const saved = await dashApi.save(session.sessionId);
    session.state = await dashApi.state(session.sessionId);
    dashStore.selectedSavedId = saved.id;
    await Promise.all([loadDashFiles(), refreshProjectData()]);
    setNotice("green", t("dashboards.savedNotice", { name: saved.name }));
  } catch (err) {
    showError(err);
  }
}

export async function runDashExportExcel(): Promise<void> {
  const session = dashStore.session;
  if (!session) return;
  try {
    const name = dashStore.nameDraft.trim();
    if (name && name !== session.state.dashboard.name) {
      session.state = await dashApi.set(session.sessionId, {
        ...structuredClone(session.state.dashboard),
        name,
      });
    }
    const saved = await dashApi.exportExcel(session.sessionId);
    await Promise.all([loadDashFiles(), refreshProjectData()]);
    setNotice("green", t("dashboards.excelSavedNotice", { name: saved.name }));
  } catch (err) {
    showError(err);
  }
}

/** "Load": asks first when the dashboard has changes that are not saved. */
export function requestDashLoad(fileId: string): void {
  if (!fileId) return;
  if (dashStore.session?.state.unsaved) {
    dashStore.confirmReplace = { fileId };
    renderApp();
    return;
  }
  void runDashLoad(fileId);
}

/** "New": asks first when the dashboard has changes that are not saved. */
export function requestDashNew(): void {
  if (dashStore.session?.state.unsaved) {
    dashStore.confirmReplace = { fileId: null };
    renderApp();
    return;
  }
  void runDashNew();
}

export function confirmDashReplace(): void {
  const ask = dashStore.confirmReplace;
  dashStore.confirmReplace = null;
  if (!ask) return;
  if (ask.fileId) void runDashLoad(ask.fileId);
  else void runDashNew();
}

export async function runDashLoad(fileId: string): Promise<void> {
  const session = dashStore.session;
  if (!session || !fileId) return;
  const previous = structuredClone(session.state.dashboard);
  try {
    const nextState = await dashApi.load(session.sessionId, fileId);
    const evaluation = await dashApi.refresh(session.sessionId);
    if (dashStore.session?.sessionId !== session.sessionId) return;
    dashStore.undoStack.push(previous);
    if (dashStore.undoStack.length > MAX_HISTORY) dashStore.undoStack.shift();
    dashStore.redoStack = [];
    session.state = nextState;
    dashStore.evaluation = evaluation;
    dashStore.nameDraft = nextState.dashboard.name;
    dashStore.editor = null;
    setNotice(
      "green",
      t("dashboards.loadedNotice", { name: nextState.file?.name ?? nextState.dashboard.name }),
    );
  } catch (err) {
    showError(err);
  }
}

export async function runDashNew(): Promise<void> {
  const session = dashStore.session;
  if (!session) return;
  const previous = structuredClone(session.state.dashboard);
  const defaultName = session.sourceName.replace(/\.[^.]+$/, "");
  try {
    const nextState = await dashApi.newDashboard(session.sessionId, defaultName);
    const evaluation = await dashApi.refresh(session.sessionId);
    if (dashStore.session?.sessionId !== session.sessionId) return;
    dashStore.undoStack.push(previous);
    if (dashStore.undoStack.length > MAX_HISTORY) dashStore.undoStack.shift();
    dashStore.redoStack = [];
    session.state = nextState;
    dashStore.evaluation = evaluation;
    dashStore.nameDraft = nextState.dashboard.name;
    dashStore.editor = null;
    setNotice("green", t("dashboards.newNotice"));
  } catch (err) {
    showError(err);
  }
}

export function showMoreTables(): void {
  dashStore.visibleTables += TABLE_PAGE_SIZE;
  renderApp();
}

export function defaultColumn(): string {
  return dashStore.session?.columns[0] ?? "";
}

export function openAddTile(): void {
  const col = defaultColumn();
  dashStore.editor = {
    kind: "tile",
    index: null,
    draft: { title: "", aggregate: "sum", column: col },
    error: null,
  };
  dashStore.pendingFocusKey = "editor-tile-title";
  renderApp();
}

export function openEditTile(index: number): void {
  const tile = dashStore.session?.state.dashboard.tiles[index];
  if (!tile) return;
  dashStore.editor = {
    kind: "tile",
    index,
    draft: {
      title: tile.title,
      aggregate: tile.aggregate,
      column: tile.column ?? "",
    },
    error: null,
  };
  dashStore.pendingFocusKey = "editor-tile-title";
  renderApp();
}

export function openAddFilter(): void {
  dashStore.editor = {
    kind: "filter",
    index: null,
    draft: {
      column: defaultColumn(),
      op: "equals",
      value: "",
      valuesText: "",
      min: "",
      max: "",
      from: "",
      to: "",
    },
    error: null,
  };
  dashStore.pendingFocusKey = "editor-filter-col";
  renderApp();
}

export function openEditFilter(index: number): void {
  const filter = dashStore.session?.state.dashboard.filters[index];
  if (!filter) return;
  const test = filter.test;
  dashStore.editor = {
    kind: "filter",
    index,
    draft: {
      column: filter.column,
      op: test.op,
      value:
        test.op === "equals" || test.op === "notEquals"
          ? test.value
          : test.op === "contains"
            ? test.text
            : test.op === "atLeast" || test.op === "atMost"
              ? String(test.value)
              : "",
      valuesText: test.op === "oneOf" ? test.values.join("\n") : "",
      min: test.op === "between" ? String(test.min) : "",
      max: test.op === "between" ? String(test.max) : "",
      from: test.op === "dateBetween" ? (test.from ?? "") : "",
      to: test.op === "dateBetween" ? (test.to ?? "") : "",
    },
    error: null,
  };
  dashStore.pendingFocusKey = "editor-filter-col";
  renderApp();
}

export function openAddChart(): void {
  const cols = dashStore.session?.columns ?? [];
  const first = cols[0] ?? "";
  const second = cols[1] ?? first;
  dashStore.editor = {
    kind: "chart",
    index: null,
    draft: {
      title: "",
      kind: "bar",
      groupColumn: first,
      groupBy: "value",
      order: "largest",
      measureAggregate: "count",
      measureColumn: "",
      stack: "",
      x: first,
      y: second,
    },
    error: null,
  };
  dashStore.pendingFocusKey = "editor-chart-title";
  renderApp();
}

export function openEditChart(index: number): void {
  const chart = dashStore.session?.state.dashboard.charts[index];
  if (!chart) return;
  const cols = dashStore.session?.columns ?? [];
  dashStore.editor = {
    kind: "chart",
    index,
    draft: {
      title: chart.title,
      kind: chart.kind,
      groupColumn: chart.group?.column ?? cols[0] ?? "",
      groupBy: chart.group?.by ?? "value",
      order: chart.group?.order ?? "label",
      measureAggregate: chart.measure?.aggregate ?? "count",
      measureColumn: chart.measure?.column ?? "",
      stack: chart.stack ?? "",
      x: chart.x ?? cols[0] ?? "",
      y: chart.y ?? cols[1] ?? cols[0] ?? "",
    },
    error: null,
  };
  dashStore.pendingFocusKey = "editor-chart-title";
  renderApp();
}
