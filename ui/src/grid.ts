import { api } from "./api.js";
import { clear, el } from "./dom.js";
import {
  computeScrollMetrics,
  createVirtualScrollController,
  firstRowAtScroll,
  rowBlockOffsetInSpacer,
  type ScrollMetrics,
} from "./grid-scroll.js";
import { t } from "./i18n.js";
import type { CleanWindow, ColumnProfile, Preview, PreviewCell, Step } from "./types.js";

const ROW_HEIGHT = 34;
const PREVIEW_ROW_HEIGHT = 54;
const ROWNUM_WIDTH = 54;
const COL_WIDTH = 150;
const PREVIEW_COL_WIDTH = 220;
const SCROLL_MARGIN = 40;
const WINDOW_SIZE = 100;
const OVERSCAN = 4;

interface GridMemory {
  sessionId: string;
  scrollTop: number;
  scrollLeft: number;
  row: number;
  col: number;
}

// The app redraws the whole screen, so the place in the table is kept here between redraws.
let gridMemory: GridMemory | null = null;
let gridCounter = 0;

export interface ActivatedCell {
  row: number;
  col: number;
  value: string | null;
}

export interface VirtualGridOptions {
  sessionId: string;
  rowCount: number;
  columns: string[];
  columnProfiles?: ColumnProfile[];
  issueCells?: Set<string>;
  previewStep?: Step | null;
  focusKey?: string;
  onActivateCell?: (cell: ActivatedCell) => void;
}

export interface VirtualGridHandle {
  element: HTMLElement;
  refresh: () => void;
  destroy: () => void;
}

function previewColumnNames(step: Step, columns: string[]): string[] {
  if (step.type === "setCell") return [];
  if (step.type === "renameColumn") return [step.from];
  if (step.type === "trimSpaces") return step.columns ?? columns;
  if (step.type === "joinColumns") return step.columns;
  return "column" in step ? [step.column] : [];
}

function previewTargetIndices(step: Step | null | undefined, columns: string[]): Set<number> {
  const targets = new Set<number>();
  if (!step) return targets;
  for (const name of previewColumnNames(step, columns)) {
    const idx = columns.indexOf(name);
    if (idx >= 0) targets.add(idx);
  }
  return targets;
}

function columnLeftOffset(colIdx: number, previewTargets: Set<number>): number {
  let offset = ROWNUM_WIDTH;
  for (let c = 0; c < colIdx; c++) {
    offset += previewTargets.has(c) ? PREVIEW_COL_WIDTH : COL_WIDTH;
  }
  return offset;
}

function buildHeader(
  headerEl: HTMLElement,
  columns: string[],
  profiles: ColumnProfile[] | undefined,
  previewTargets: Set<number>,
  previewStep?: Step | null,
): void {
  clear(headerEl);
  const rowEl = el("div", "vgrid-header-row");
  rowEl.setAttribute("role", "row");
  rowEl.setAttribute("aria-rowindex", "1");

  const numHead = el("div", "vgrid-cell vgrid-rownum", "#");
  numHead.setAttribute("role", "columnheader");
  numHead.setAttribute("aria-label", t("clean.gridRowNumber"));
  rowEl.appendChild(numHead);

  for (let c = 0; c < columns.length; c++) {
    const isTarget = previewTargets.has(c);
    const cls = isTarget
      ? "vgrid-cell vgrid-head-cell vgrid-col-preview"
      : "vgrid-cell vgrid-head-cell";
    const cell = el("div", cls);
    cell.setAttribute("role", "columnheader");

    const label =
      previewStep?.type === "renameColumn" && previewStep.from === columns[c]
        ? `${columns[c]} -> ${previewStep.to}`
        : columns[c];
    const name = el("span", "vgrid-col-name", label);
    name.title = label;
    cell.appendChild(name);

    const prof = profiles?.[c];
    if (prof) {
      const typeKey = `clean.colType${prof.detectedType[0].toUpperCase()}${prof.detectedType.slice(1)}`;
      const subText =
        prof.notFitting > 0
          ? t("clean.colHeaderBad", { type: t(typeKey), notFitting: prof.notFitting })
          : t("clean.colHeaderSub", { type: t(typeKey), distinct: prof.distinct });
      cell.appendChild(el("span", "vgrid-col-sub", subText));
    }
    rowEl.appendChild(cell);
  }
  headerEl.appendChild(rowEl);
}

function renderPreviewCell(cellEl: HTMLElement, cell: PreviewCell): void {
  if (cell.needsPerson) {
    cellEl.classList.add("cell-bad");
    const text = cell.old || t("clean.needsPersonCellBadge");
    cellEl.textContent = text;
    cellEl.title = text;
    return;
  }
  if (cell.changed) {
    cellEl.classList.add("vgrid-cell-diff");
    const stack = el("div", "cell-diff-stack");
    const oldSpan = el("span", "cell-gone", cell.old);
    const newSpan = el("span", "cell-fixed", cell.new);
    stack.append(oldSpan, newSpan);
    cellEl.appendChild(stack);
    cellEl.title = `${cell.old} -> ${cell.new}`;
    return;
  }
  cellEl.textContent = cell.old;
  cellEl.title = cell.old;
}

export function createVirtualGrid(opts: VirtualGridOptions): VirtualGridHandle {
  const uid = `vg${++gridCounter}`;
  const previewTargets = previewTargetIndices(opts.previewStep, opts.columns);
  const rowHeight = opts.previewStep && previewTargets.size > 0 ? PREVIEW_ROW_HEIGHT : ROW_HEIGHT;

  const wrap = el("div", opts.previewStep ? "vgrid vgrid-preview" : "vgrid");
  wrap.setAttribute("role", "table");
  wrap.setAttribute("aria-label", t("clean.gridLabel"));
  wrap.setAttribute("aria-rowcount", String(opts.rowCount + 1));
  wrap.setAttribute("aria-colcount", String(opts.columns.length + 1));

  const headerEl = el("div", "vgrid-header");
  headerEl.setAttribute("role", "rowgroup");
  const viewportEl = el("div", "vgrid-viewport");
  viewportEl.tabIndex = 0;
  viewportEl.setAttribute("aria-label", t("clean.gridLabel"));
  if (opts.focusKey) {
    viewportEl.dataset.focus = opts.focusKey;
  }

  const scrollCtrl = createVirtualScrollController();
  const scrollMetrics = (): ScrollMetrics =>
    computeScrollMetrics(opts.rowCount, rowHeight, viewportEl.clientHeight || 360);

  const spacerEl = el("div", "vgrid-spacer");
  spacerEl.style.height = `${Math.max(rowHeight, scrollMetrics().domTotalHeight)}px`;
  const rowsEl = el("div", "vgrid-rows");
  rowsEl.setAttribute("role", "rowgroup");
  spacerEl.appendChild(rowsEl);
  viewportEl.appendChild(spacerEl);
  const detailEl = el("div", "vgrid-detail");
  detailEl.setAttribute("role", "status");
  detailEl.setAttribute("aria-live", "polite");
  const detailPlace = el("div", "vgrid-detail-place");
  const detailValue = el("div", "vgrid-detail-value");
  detailValue.tabIndex = 0;
  detailValue.setAttribute("aria-label", t("clean.cellDetailLabel"));
  detailEl.append(detailPlace, detailValue);
  viewportEl.setAttribute("aria-describedby", `${uid}-detail`);
  detailEl.id = `${uid}-detail`;
  wrap.append(headerEl, viewportEl, detailEl);

  const memory = gridMemory && gridMemory.sessionId === opts.sessionId ? gridMemory : null;
  let activeRow = memory && memory.row < opts.rowCount ? memory.row : -1;
  let activeCol = memory && memory.col < opts.columns.length ? memory.col : 0;
  const remember = (): void => {
    gridMemory = {
      sessionId: opts.sessionId,
      scrollTop: scrollCtrl.virtualTop,
      scrollLeft: viewportEl.scrollLeft,
      row: activeRow,
      col: activeCol,
    };
  };

  buildHeader(headerEl, opts.columns, opts.columnProfiles, previewTargets, opts.previewStep);

  let winCache: CleanWindow | null = null;
  let prevCache: { start: number; data: Preview } | null = null;
  let seq = 0;
  let destroyed = false;

  const cellEntry = (r: number, c: number): PreviewCell | null => {
    if (opts.previewStep) {
      const cell = prevCache?.data.rows[r - prevCache.start]?.cells[c];
      return cell ?? null;
    }
    const val = winCache?.rows[r - winCache.start]?.[c];
    return val === undefined ? null : { old: val, new: val, changed: false, needsPerson: false };
  };

  const updateDetail = (): void => {
    if (activeRow < 0) {
      detailPlace.textContent = t("clean.cellDetailHint");
      detailValue.textContent = "";
      return;
    }
    detailPlace.textContent = t("clean.cellDetailPlace", {
      row: activeRow + 1,
      column: opts.columns[activeCol] ?? "",
    });
    const entry = cellEntry(activeRow, activeCol);
    if (!entry) {
      detailValue.textContent = t("common.loading");
    } else if (entry.changed) {
      detailValue.textContent = t("clean.cellDetailChange", { old: entry.old, new: entry.new });
    } else {
      detailValue.textContent = entry.old === "" ? t("clean.cellDetailEmpty") : entry.old;
    }
  };

  const markActive = (cellEl: HTMLElement, r: number, c: number): void => {
    cellEl.id = `${uid}-${r}-${c}`;
    cellEl.dataset.r = String(r);
    cellEl.dataset.c = String(c);
    if (r === activeRow && c === activeCol) {
      cellEl.classList.add("vgrid-cell-active");
      viewportEl.setAttribute("aria-activedescendant", cellEl.id);
    }
  };

  const visibleRange = (): { first: number; last: number; metrics: ScrollMetrics } => {
    const metrics = scrollMetrics();
    if (opts.rowCount === 0) return { first: 0, last: -1, metrics };
    const rawFirst = firstRowAtScroll(scrollCtrl.virtualTop, metrics);
    const count = Math.ceil(metrics.viewportHeight / rowHeight);
    const first = Math.max(0, rawFirst - OVERSCAN);
    const last = Math.min(opts.rowCount - 1, rawFirst + count + OVERSCAN);
    return { first, last, metrics };
  };

  const drawNormal = (first: number, last: number, metrics: ScrollMetrics): void => {
    if (!winCache || last < first) {
      clear(rowsEl);
      return;
    }
    const blockY = rowBlockOffsetInSpacer(first, scrollCtrl.virtualTop, viewportEl.scrollTop, metrics);
    rowsEl.style.transform = `translateY(${blockY}px)`;
    const frag = document.createDocumentFragment();
    for (let r = first; r <= last; r++) {
      const rowData = winCache.rows[r - winCache.start];
      const rowEl = el("div", "vgrid-row");
      rowEl.setAttribute("role", "row");
      rowEl.setAttribute("aria-rowindex", String(r + 2));

      const numCell = el("div", "vgrid-cell vgrid-rownum", String(r + 1));
      numCell.setAttribute("role", "rowheader");
      rowEl.appendChild(numCell);

      for (let c = 0; c < opts.columns.length; c++) {
        const val = rowData ? (rowData[c] ?? "") : "";
        const cellEl = el("div", "vgrid-cell", val);
        cellEl.setAttribute("role", "cell");
        if (opts.issueCells?.has(`${r}:${c}`)) {
          cellEl.classList.add("cell-bad");
        }
        cellEl.title = val;
        markActive(cellEl, r, c);
        rowEl.appendChild(cellEl);
      }
      frag.appendChild(rowEl);
    }
    clear(rowsEl);
    rowsEl.appendChild(frag);
    updateDetail();
  };

  const drawPreview = (first: number, last: number, metrics: ScrollMetrics): void => {
    if (!prevCache || last < first) {
      clear(rowsEl);
      return;
    }
    const blockY = rowBlockOffsetInSpacer(first, scrollCtrl.virtualTop, viewportEl.scrollTop, metrics);
    rowsEl.style.transform = `translateY(${blockY}px)`;
    const frag = document.createDocumentFragment();
    const rowCls = rowHeight === PREVIEW_ROW_HEIGHT ? "vgrid-row vgrid-row-tall" : "vgrid-row";

    for (let r = first; r <= last; r++) {
      const pRow = prevCache.data.rows[r - prevCache.start];
      const rowEl = el("div", pRow?.removed ? `${rowCls} row-removed` : rowCls);
      rowEl.setAttribute("role", "row");
      rowEl.setAttribute("aria-rowindex", String(r + 2));

      const numCell = el("div", "vgrid-cell vgrid-rownum", String(r + 1));
      numCell.setAttribute("role", "rowheader");
      rowEl.appendChild(numCell);

      for (let c = 0; c < opts.columns.length; c++) {
        const cls = previewTargets.has(c) ? "vgrid-cell vgrid-col-preview" : "vgrid-cell";
        const cellEl = el("div", cls);
        cellEl.setAttribute("role", "cell");
        const pCell = pRow?.cells[c];
        if (pCell) {
          renderPreviewCell(cellEl, pCell);
        }
        markActive(cellEl, r, c);
        rowEl.appendChild(cellEl);
      }
      frag.appendChild(rowEl);
    }
    clear(rowsEl);
    rowsEl.appendChild(frag);
    updateDetail();
  };

  // Runs once the first preview rows exist. Before that the grid is no wider than its window,
  // so a sideways scroll would be ignored.
  let targetShown = false;
  const showTargetColumn = (): void => {
    if (targetShown || previewTargets.size === 0) return;
    targetShown = true;
    requestAnimationFrame(() => {
      if (destroyed) return;
      const colLeft = columnLeftOffset(Math.min(...previewTargets), previewTargets);
      const colRight = colLeft + PREVIEW_COL_WIDTH;
      const left = viewportEl.scrollLeft;
      if (colRight <= left + viewportEl.clientWidth && colLeft >= left) return;
      viewportEl.scrollLeft = Math.max(0, colLeft - SCROLL_MARGIN);
      headerEl.scrollLeft = viewportEl.scrollLeft;
    });
  };

  const renderVisible = async (): Promise<void> => {
    if (destroyed) return;
    const { first, last, metrics } = visibleRange();
    if (last < first) {
      clear(rowsEl);
      return;
    }
    if (opts.previewStep) {
      const hit =
        prevCache &&
        first >= prevCache.start &&
        last < prevCache.start + prevCache.data.rows.length;
      if (!hit) {
        const req = ++seq;
        const start = Math.max(0, first - 10);
        const data = await api.cleanPreview(opts.sessionId, opts.previewStep, start, WINDOW_SIZE);
        if (destroyed || req !== seq) return;
        prevCache = { start, data };
      }
      drawPreview(first, last, metrics);
      showTargetColumn();
      return;
    }
    const hit =
      winCache && first >= winCache.start && last < winCache.start + winCache.rows.length;
    if (!hit) {
      const req = ++seq;
      const start = Math.max(0, first - 10);
      const data = await api.cleanWindow(opts.sessionId, start, WINDOW_SIZE);
      if (destroyed || req !== seq) return;
      winCache = data;
    }
    drawNormal(first, last, metrics);
  };

  const onScroll = (): void => {
    headerEl.scrollLeft = viewportEl.scrollLeft;
    scrollCtrl.syncFromDom(viewportEl.scrollTop, scrollMetrics());
    remember();
    void renderVisible();
  };

  const onWheel = (ev: WheelEvent): void => {
    if (!scrollCtrl.applyWheel(ev, viewportEl, scrollMetrics())) return;
    headerEl.scrollLeft = viewportEl.scrollLeft;
    remember();
    void renderVisible();
  };

  const colWidth = (c: number): number => (previewTargets.has(c) ? PREVIEW_COL_WIDTH : COL_WIDTH);

  // Keeps the chosen cell on screen after an arrow key.
  const scrollToActive = (): void => {
    if (activeRow >= 0) {
      scrollCtrl.revealRow(activeRow, viewportEl, scrollMetrics());
    }
    const left = columnLeftOffset(activeCol, previewTargets);
    if (left < viewportEl.scrollLeft + ROWNUM_WIDTH) {
      viewportEl.scrollLeft = Math.max(0, left - ROWNUM_WIDTH);
    } else if (left + colWidth(activeCol) > viewportEl.scrollLeft + viewportEl.clientWidth) {
      viewportEl.scrollLeft = left + colWidth(activeCol) - viewportEl.clientWidth;
    }
  };

  const moveActive = (dRow: number, dCol: number): void => {
    if (opts.rowCount === 0 || opts.columns.length === 0) return;
    activeRow = Math.min(opts.rowCount - 1, Math.max(0, activeRow < 0 ? 0 : activeRow + dRow));
    activeCol = Math.min(opts.columns.length - 1, Math.max(0, activeCol + dCol));
    scrollToActive();
    remember();
    void renderVisible().then(() => {
      if (!destroyed) updateDetail();
    });
  };

  const activateActiveCell = (): void => {
    if (!opts.onActivateCell) return;
    if (
      activeRow < 0 ||
      activeRow >= opts.rowCount ||
      activeCol < 0 ||
      activeCol >= opts.columns.length
    ) {
      return;
    }
    const entry = cellEntry(activeRow, activeCol);
    opts.onActivateCell({
      row: activeRow,
      col: activeCol,
      value: entry ? entry.old : null,
    });
  };

  const onKeydown = (ev: KeyboardEvent): void => {
    if (ev.altKey) return;
    if (ev.ctrlKey || ev.metaKey) {
      if (ev.key === "Home") {
        ev.preventDefault();
        moveActive(-opts.rowCount, -opts.columns.length);
      } else if (ev.key === "End") {
        ev.preventDefault();
        moveActive(opts.rowCount, opts.columns.length);
      }
      return;
    }
    if (!ev.shiftKey && ev.key === "Enter" && opts.onActivateCell) {
      if (
        activeRow >= 0 &&
        activeRow < opts.rowCount &&
        activeCol >= 0 &&
        activeCol < opts.columns.length
      ) {
        ev.preventDefault();
        activateActiveCell();
      }
      return;
    }
    const page = Math.max(1, Math.floor((viewportEl.clientHeight || 360) / rowHeight) - 1);
    const moves: Record<string, [number, number]> = {
      ArrowDown: [1, 0],
      ArrowUp: [-1, 0],
      ArrowRight: [0, 1],
      ArrowLeft: [0, -1],
      PageDown: [page, 0],
      PageUp: [-page, 0],
      Home: [0, -opts.columns.length],
      End: [0, opts.columns.length],
    };
    const move = moves[ev.key];
    if (!move) return;
    ev.preventDefault();
    moveActive(move[0], move[1]);
  };

  const onClick = (ev: MouseEvent): void => {
    const target = ev.target instanceof HTMLElement ? ev.target.closest<HTMLElement>(".vgrid-cell[data-r]") : null;
    if (!target) return;
    activeRow = Number(target.dataset.r);
    activeCol = Number(target.dataset.c);
    remember();
    viewportEl.focus();
    void renderVisible().then(() => {
      if (!destroyed) updateDetail();
    });
  };

  const onDblClick = (ev: MouseEvent): void => {
    if (!opts.onActivateCell) return;
    const target = ev.target instanceof HTMLElement ? ev.target.closest<HTMLElement>(".vgrid-cell[data-r]") : null;
    if (!target) return;
    activeRow = Number(target.dataset.r);
    activeCol = Number(target.dataset.c);
    remember();
    activateActiveCell();
  };

  viewportEl.addEventListener("scroll", onScroll);
  viewportEl.addEventListener("wheel", onWheel, { passive: false });
  viewportEl.addEventListener("keydown", onKeydown);
  viewportEl.addEventListener("click", onClick);
  viewportEl.addEventListener("dblclick", onDblClick);
  updateDetail();
  void renderVisible();
  if (memory) {
    requestAnimationFrame(() => {
      if (destroyed) return;
      scrollCtrl.setVirtualTop(memory.scrollTop, viewportEl, scrollMetrics());
      viewportEl.scrollLeft = memory.scrollLeft;
      headerEl.scrollLeft = memory.scrollLeft;
      void renderVisible();
    });
  }

  return {
    element: wrap,
    refresh: () => {
      winCache = null;
      prevCache = null;
      void renderVisible();
    },
    destroy: () => {
      destroyed = true;
      viewportEl.removeEventListener("scroll", onScroll);
      viewportEl.removeEventListener("wheel", onWheel);
      viewportEl.removeEventListener("keydown", onKeydown);
      viewportEl.removeEventListener("click", onClick);
      viewportEl.removeEventListener("dblclick", onDblClick);
    },
  };
}
