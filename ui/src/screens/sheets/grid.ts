import { clear, el } from "../../dom.js";
import {
  computeScrollMetrics,
  createVirtualScrollController,
  firstRowAtScroll,
  type ScrollMetrics,
} from "../../grid-scroll.js";
import { t } from "../../i18n.js";
import { showError } from "../../state.js";
import { sheetsApi } from "./api.js";
import {
  applyColWidth,
  charsToPx,
  clearSelection,
  colToLetters,
  commitCellEdit,
  copySelection,
  DEFAULT_COL_CHARS,
  fillSelection,
  getSelectionRange,
  getSheetView,
  MAX_GRID_COLS,
  MAX_GRID_ROWS,
  pasteTextOrBlock,
  pxToChars,
  sheetsStore,
} from "./store.js";
import type { CellView, WindowView } from "./types.js";

const ROW_HEIGHT = 28;
const HEADER_HEIGHT = 28;
const ROWNUM_WIDTH = 52;
const DEFAULT_COL_PX = charsToPx(DEFAULT_COL_CHARS);
const OVERSCAN_ROWS = 8;
const OVERSCAN_COLS = 4;
const MAX_FETCH_ROWS = 120;
const MAX_FETCH_COLS = 40;

export interface SheetsGridHandle {
  element: HTMLElement;
  refresh: (reloadWindow: boolean) => void;
  focusGrid: () => void;
  destroy: () => void;
}

export interface SheetsGridCallbacks {
  onSelectionChange: () => void;
  onEditDraftChange: () => void;
  onExitGrid: () => void;
}

export function createSheetsGrid(callbacks: SheetsGridCallbacks): SheetsGridHandle {
  const viewport = el("div", "sh-grid-viewport");
  viewport.tabIndex = 0;
  viewport.dataset.fk = "grid";
  viewport.setAttribute("role", "grid");

  const sizer = el("div", "sh-grid-sizer");
  const canvas = el("div", "sh-grid-canvas");

  const corner = el("div", "sh-corner");
  const colHeaders = el("div", "sh-col-headers");
  const frozenRownums = el("div", "sh-frozen-rownums");
  const frozenCells = el("div", "sh-frozen-cells");
  const bodyRownums = el("div", "sh-body-rownums");
  const bodyCells = el("div", "sh-body-cells");

  canvas.append(corner, colHeaders, frozenRownums, frozenCells, bodyRownums, bodyCells);
  sizer.appendChild(canvas);
  viewport.appendChild(sizer);

  let destroyed = false;
  let fetchGen = 0;
  let bodyWindow: WindowView | null = null;
  let frozenWindow: WindowView | null = null;
  let draggingSelection = false;
  let resizing: { col: number; startX: number; startPx: number } | null = null;
  let activeInput: HTMLInputElement | null = null;
  const scrollCtrl = createVirtualScrollController();

  function sheetInfo() {
    const s = sheetsStore.session;
    if (!s) return null;
    return s.state.sheets[sheetsStore.activeSheet] ?? null;
  }

  function frozenCount(): number {
    return sheetInfo()?.frozenRows ?? 0;
  }

  function gridDims(): { totalRows: number; totalCols: number } {
    const info = sheetInfo();
    const view = getSheetView();
    const totalRows = Math.min(
      MAX_GRID_ROWS,
      Math.max((info?.rows ?? 0) + 50, view.focusRow + 30, 100),
    );
    const totalCols = Math.min(
      MAX_GRID_COLS,
      Math.max((info?.columns ?? 0) + 12, view.focusCol + 8, 26),
    );
    return { totalRows, totalCols };
  }

  function scrollMetrics(totalRows?: number): ScrollMetrics {
    const rows = totalRows ?? gridDims().totalRows;
    const frozen = frozenCount();
    const viewH = Math.max(200, viewport.clientHeight || 480);
    const extraH = HEADER_HEIGHT + frozen * ROW_HEIGHT;
    const bodyH = Math.max(ROW_HEIGHT, viewH - extraH);
    const bodyRows = Math.max(0, rows - frozen);
    return computeScrollMetrics(bodyRows, ROW_HEIGHT, bodyH, extraH);
  }

  function colWidthPx(col: number): number {
    const w = getSheetView().colWidths.get(col);
    return w === undefined ? DEFAULT_COL_PX : charsToPx(w);
  }

  function colLeftPx(col: number): number {
    let x = col * DEFAULT_COL_PX;
    for (const [k, w] of getSheetView().colWidths) {
      if (k < col) x += charsToPx(w) - DEFAULT_COL_PX;
    }
    return x;
  }

  function colAtX(targetX: number, totalCols: number): number {
    if (targetX <= 0) return 0;
    const custom = getSheetView().colWidths;
    if (custom.size === 0) {
      return Math.min(totalCols - 1, Math.floor(targetX / DEFAULT_COL_PX));
    }
    let lo = 0;
    let hi = totalCols - 1;
    while (lo < hi) {
      const mid = (lo + hi + 1) >> 1;
      if (colLeftPx(mid) <= targetX) lo = mid;
      else hi = mid - 1;
    }
    return lo;
  }

  function visibleBounds(): {
    row0: number;
    row1: number;
    col0: number;
    col1: number;
    totalRows: number;
    totalCols: number;
  } {
    const { totalRows, totalCols } = gridDims();
    const frozen = frozenCount();
    const metrics = scrollMetrics(totalRows);
    const viewW = Math.max(300, viewport.clientWidth || 900);
    const bodyW = Math.max(DEFAULT_COL_PX, viewW - ROWNUM_WIDTH);

    const scrollLeft = viewport.scrollLeft;

    const firstBodyRow = frozen + firstRowAtScroll(scrollCtrl.virtualTop, metrics);
    const lastBodyRow = Math.min(
      totalRows - 1,
      firstBodyRow + Math.ceil(metrics.viewportHeight / ROW_HEIGHT) + 1,
    );
    const col0 = colAtX(scrollLeft, totalCols);
    const col1 = colAtX(scrollLeft + bodyW, totalCols);

    return {
      row0: Math.max(frozen, firstBodyRow),
      row1: Math.max(frozen, lastBodyRow),
      col0,
      col1: Math.min(totalCols - 1, col1 + 1),
      totalRows,
      totalCols,
    };
  }

  function getCellFromWindow(win: WindowView | null, col: number, row: number): CellView | null {
    if (!win) return null;
    const rIdx = row - win.row0;
    const cIdx = col - win.col0;
    if (rIdx < 0 || rIdx >= win.rows.length) return null;
    const rowArr = win.rows[rIdx];
    if (!rowArr || cIdx < 0 || cIdx >= rowArr.length) return null;
    return rowArr[cIdx] ?? null;
  }

  function getCell(col: number, row: number): CellView | null {
    const frozen = frozenCount();
    if (row < frozen) {
      return getCellFromWindow(frozenWindow, col, row) ?? getCellFromWindow(bodyWindow, col, row);
    }
    return getCellFromWindow(bodyWindow, col, row);
  }

  function syncActiveCellMeta(): void {
    const view = getSheetView();
    sheetsStore.activeCell = getCell(view.focusCol, view.focusRow);
    callbacks.onSelectionChange();
  }

  function ensureCellVisible(col: number, row: number): void {
    const { totalRows } = gridDims();
    const frozen = frozenCount();
    const viewW = viewport.clientWidth || 900;
    const bodyW = Math.max(DEFAULT_COL_PX, viewW - ROWNUM_WIDTH);

    if (row >= frozen) {
      const metrics = scrollMetrics(totalRows);
      sizer.style.height = `${metrics.domTotalHeight}px`;
      scrollCtrl.revealRow(row - frozen, viewport, metrics);
    }

    const cellLeft = colLeftPx(col);
    const cellRight = cellLeft + colWidthPx(col);
    if (cellLeft < viewport.scrollLeft) {
      viewport.scrollLeft = cellLeft;
    } else if (cellRight > viewport.scrollLeft + bodyW) {
      viewport.scrollLeft = cellRight - bodyW;
    }

    const view = getSheetView();
    view.scrollTop = scrollCtrl.virtualTop;
    view.scrollLeft = viewport.scrollLeft;
  }

  function windowCovers(
    win: WindowView | null,
    row0: number,
    row1: number,
    col0: number,
    col1: number,
  ): boolean {
    if (!win) return false;
    const winRow1 = win.row0 + win.rows.length - 1;
    const winCol1 = win.col0 + (win.rows[0]?.length ?? 0) - 1;
    return row0 >= win.row0 && row1 <= winRow1 && col0 >= win.col0 && col1 <= winCol1;
  }

  async function ensureWindow(forceReload: boolean): Promise<void> {
    const session = sheetsStore.session;
    if (!session || destroyed) return;

    const bounds = visibleBounds();
    const frozen = frozenCount();

    const needBody =
      forceReload || !windowCovers(bodyWindow, bounds.row0, bounds.row1, bounds.col0, bounds.col1);
    const needFrozen =
      frozen > 0 &&
      (forceReload || !windowCovers(frozenWindow, 0, frozen - 1, bounds.col0, bounds.col1));

    if (!needBody && !needFrozen) {
      paint();
      return;
    }

    const gen = ++fetchGen;
    const fetchCol0 = Math.max(0, bounds.col0 - OVERSCAN_COLS);
    const fetchCols = Math.min(
      MAX_FETCH_COLS,
      bounds.totalCols - fetchCol0,
      bounds.col1 - bounds.col0 + 1 + OVERSCAN_COLS * 2,
    );
    const fetchRow0 = Math.max(frozen, bounds.row0 - OVERSCAN_ROWS);
    const fetchRows = Math.min(
      MAX_FETCH_ROWS,
      bounds.totalRows - fetchRow0,
      bounds.row1 - bounds.row0 + 1 + OVERSCAN_ROWS * 2,
    );

    try {
      const sheetIdx = sheetsStore.activeSheet;
      const tasks: [Promise<WindowView | null>, Promise<WindowView | null>] = [
        needBody
          ? sheetsApi.window(session.sessionId, sheetIdx, fetchRow0, fetchCol0, Math.max(1, fetchRows), Math.max(1, fetchCols))
          : Promise.resolve(bodyWindow),
        needFrozen
          ? sheetsApi.window(session.sessionId, sheetIdx, 0, fetchCol0, frozen, Math.max(1, fetchCols))
          : Promise.resolve(frozen > 0 ? frozenWindow : null),
      ];
      const [nextBody, nextFrozen] = await Promise.all(tasks);
      if (destroyed || gen !== fetchGen) return;
      bodyWindow = nextBody;
      frozenWindow = nextFrozen;

      const view = getSheetView();
      const widthSource = nextBody ?? nextFrozen;
      if (widthSource && widthSource.widths.length > 0) {
        for (let i = 0; i < widthSource.widths.length; i++) {
          view.colWidths.set(widthSource.col0 + i, widthSource.widths[i]);
        }
      }
      paint();
      syncActiveCellMeta();
    } catch (err) {
      if (!destroyed && gen === fetchGen) showError(err);
    }
  }

  function renderCellNode(
    col: number,
    row: number,
    x: number,
    y: number,
    w: number,
    range: { col0: number; row0: number; col1: number; row1: number },
    focusCol: number,
    focusRow: number,
  ): HTMLElement {
    const cell = getCell(col, row);
    const isActive = col === focusCol && row === focusRow;
    const isSelected =
      col >= range.col0 && col <= range.col1 && row >= range.row0 && row <= range.row1;

    let cls = "sh-cell";
    if (cell?.kind === "number") cls += " sh-cell-num";
    else if (cell?.kind === "bool") cls += " sh-cell-bool";
    else if (cell?.kind === "error") cls += " sh-cell-error";
    if (cell?.saved) cls += " sh-cell-saved";
    if (isSelected) cls += " sh-cell-selected";
    if (isActive) cls += " sh-cell-active";

    const node = el("div", cls);
    node.setAttribute("role", "gridcell");
    node.dataset.col = String(col);
    node.dataset.row = String(row);
    node.style.left = `${x}px`;
    node.style.top = `${y}px`;
    node.style.width = `${w}px`;
    node.style.height = `${ROW_HEIGHT}px`;

    if (cell?.saved) {
      node.title = t("sheets.cellSavedTitle");
      node.appendChild(el("span", "sh-saved-dot"));
    } else if (cell?.kind === "error") {
      node.title = t("sheets.cellErrorTitle", { error: cell.text });
    }

    if (cell && cell.text !== "") {
      node.appendChild(el("span", "sh-cell-text", cell.text));
    }

    return node;
  }

  function mountInlineEditor(container: HTMLElement, col: number, row: number, x: number, y: number, w: number): void {
    const editing = sheetsStore.editing;
    if (!editing || editing.source !== "cell" || editing.col !== col || editing.row !== row) return;

    const input = el("input", "sh-cell-editor");
    input.type = "text";
    input.value = editing.value;
    input.style.left = `${x}px`;
    input.style.top = `${y}px`;
    input.style.width = `${Math.max(w, 120)}px`;
    input.style.height = `${ROW_HEIGHT}px`;
    input.setAttribute("aria-label", t("sheets.formulaLabel", { cell: `${colToLetters(col)}${row + 1}` }));

    input.addEventListener("input", () => {
      if (sheetsStore.editing) {
        sheetsStore.editing.value = input.value;
        callbacks.onEditDraftChange();
      }
    });

    input.addEventListener("keydown", (ev) => {
      if (ev.key === "Escape") {
        ev.preventDefault();
        ev.stopPropagation();
        sheetsStore.editing = null;
        callbacks.onEditDraftChange();
        paint();
        viewport.focus({ preventScroll: true });
        return;
      }
      if (ev.key === "Enter") {
        ev.preventDefault();
        ev.stopPropagation();
        const dir = ev.shiftKey ? -1 : 1;
        const val = input.value;
        void commitCellEdit(col, row, val).then((ok) => {
          if (ok) {
            moveFocus(0, dir, false);
            viewport.focus({ preventScroll: true });
          }
        });
        return;
      }
      if (ev.key === "Tab") {
        ev.preventDefault();
        ev.stopPropagation();
        const dir = ev.shiftKey ? -1 : 1;
        const val = input.value;
        void commitCellEdit(col, row, val).then((ok) => {
          if (ok) {
            moveFocus(dir, 0, false);
            viewport.focus({ preventScroll: true });
          }
        });
      }
    });

    container.appendChild(input);
    activeInput = input;
    queueMicrotask(() => {
      if (input.isConnected && document.activeElement !== input) {
        input.focus({ preventScroll: true });
        input.setSelectionRange(input.value.length, input.value.length);
      }
    });
  }

  function paint(): void {
    const info = sheetInfo();
    if (!info || destroyed) return;

    viewport.setAttribute("aria-label", t("sheets.gridLabel", { sheet: info.name }));

    const bounds = visibleBounds();
    const frozen = frozenCount();
    const frozenH = frozen * ROW_HEIGHT;
    const metrics = scrollMetrics(bounds.totalRows);
    const virtualTop = scrollCtrl.virtualTop;
    const scrollLeft = viewport.scrollLeft;

    const totalW = colLeftPx(bounds.totalCols);
    sizer.style.width = `${ROWNUM_WIDTH + totalW}px`;
    sizer.style.height = `${metrics.domTotalHeight}px`;
    canvas.style.width = `${Math.max(300, viewport.clientWidth)}px`;
    canvas.style.height = `${Math.max(200, viewport.clientHeight)}px`;

    frozenRownums.style.top = `${HEADER_HEIGHT}px`;
    frozenRownums.style.height = `${frozenH}px`;
    frozenRownums.classList.toggle("sh-frozen-active", frozen > 0);

    frozenCells.style.top = `${HEADER_HEIGHT}px`;
    frozenCells.style.height = `${frozenH}px`;
    frozenCells.classList.toggle("sh-frozen-active", frozen > 0);

    bodyRownums.style.top = `${HEADER_HEIGHT + frozenH}px`;
    bodyCells.style.top = `${HEADER_HEIGHT + frozenH}px`;

    const view = getSheetView();
    const range = getSelectionRange();
    activeInput = null;

    // 1. Column headers
    clear(colHeaders);
    for (let c = bounds.col0; c <= bounds.col1; c++) {
      const x = colLeftPx(c) - scrollLeft;
      const w = colWidthPx(c);
      const inRange = c >= range.col0 && c <= range.col1;
      const letters = colToLetters(c);
      const head = el("div", inRange ? "sh-col-head sh-head-active" : "sh-col-head");
      head.setAttribute("role", "columnheader");
      head.setAttribute("aria-label", t("sheets.colHeaderLabel", { col: letters }));
      head.dataset.col = String(c);
      head.style.left = `${x}px`;
      head.style.width = `${w}px`;
      head.appendChild(el("span", "sh-head-label", letters));

      const handle = el("div", "sh-col-resize");
      handle.dataset.resizeCol = String(c);
      handle.title = t("sheets.resizeColLabel", { col: letters });
      head.appendChild(handle);

      colHeaders.appendChild(head);
    }

    // 2. Frozen rows (0..frozen-1)
    clear(frozenRownums);
    clear(frozenCells);
    for (let r = 0; r < frozen; r++) {
      const y = r * ROW_HEIGHT;
      const inRange = r >= range.row0 && r <= range.row1;
      const rn = el("div", inRange ? "sh-row-head sh-head-active" : "sh-row-head", String(r + 1));
      rn.setAttribute("role", "rowheader");
      rn.setAttribute("aria-label", t("sheets.rowHeaderLabel", { row: r + 1 }));
      rn.dataset.row = String(r);
      rn.style.top = `${y}px`;
      rn.style.height = `${ROW_HEIGHT}px`;
      frozenRownums.appendChild(rn);

      for (let c = bounds.col0; c <= bounds.col1; c++) {
        const x = colLeftPx(c) - scrollLeft;
        const w = colWidthPx(c);
        frozenCells.appendChild(
          renderCellNode(c, r, x, y, w, range, view.focusCol, view.focusRow),
        );
        mountInlineEditor(frozenCells, c, r, x, y, w);
      }
    }

    // 3. Scrollable body rows
    clear(bodyRownums);
    clear(bodyCells);
    for (let r = bounds.row0; r <= bounds.row1; r++) {
      if (r < frozen) continue;
      const y = (r - frozen) * ROW_HEIGHT - virtualTop;
      const inRange = r >= range.row0 && r <= range.row1;
      const rn = el("div", inRange ? "sh-row-head sh-head-active" : "sh-row-head", String(r + 1));
      rn.setAttribute("role", "rowheader");
      rn.setAttribute("aria-label", t("sheets.rowHeaderLabel", { row: r + 1 }));
      rn.dataset.row = String(r);
      rn.style.top = `${y}px`;
      rn.style.height = `${ROW_HEIGHT}px`;
      bodyRownums.appendChild(rn);

      for (let c = bounds.col0; c <= bounds.col1; c++) {
        const x = colLeftPx(c) - scrollLeft;
        const w = colWidthPx(c);
        bodyCells.appendChild(renderCellNode(c, r, x, y, w, range, view.focusCol, view.focusRow));
        mountInlineEditor(bodyCells, c, r, x, y, w);
      }
    }
  }

  function startInlineEdit(initialValue?: string): void {
    const view = getSheetView();
    const cell = getCell(view.focusCol, view.focusRow);
    const original = cell?.input ?? "";
    sheetsStore.editing = {
      col: view.focusCol,
      row: view.focusRow,
      value: initialValue ?? original,
      source: "cell",
      sheet: sheetsStore.activeSheet,
      original,
    };
    callbacks.onEditDraftChange();
    paint();
  }

  function moveFocus(dCol: number, dRow: number, extend: boolean): void {
    const view = getSheetView();
    const nextCol = Math.max(0, Math.min(MAX_GRID_COLS - 1, view.focusCol + dCol));
    const nextRow = Math.max(0, Math.min(MAX_GRID_ROWS - 1, view.focusRow + dRow));
    view.focusCol = nextCol;
    view.focusRow = nextRow;
    if (!extend) {
      view.anchorCol = nextCol;
      view.anchorRow = nextRow;
    }
    ensureCellVisible(nextCol, nextRow);
    syncActiveCellMeta();
    void ensureWindow(false);
  }

  async function commitPendingEditIfAny(): Promise<boolean> {
    const ed = sheetsStore.editing;
    if (!ed) return true;
    return commitCellEdit(ed.col, ed.row, ed.value);
  }

  // Scroll handling
  const onScroll = (): void => {
    const view = getSheetView();
    scrollCtrl.syncFromDom(viewport.scrollTop, scrollMetrics());
    view.scrollTop = scrollCtrl.virtualTop;
    view.scrollLeft = viewport.scrollLeft;
    paint();
    void ensureWindow(false);
  };
  viewport.addEventListener("scroll", onScroll);

  const onWheel = (ev: WheelEvent): void => {
    if (!scrollCtrl.applyWheel(ev, viewport, scrollMetrics())) return;
    const view = getSheetView();
    view.scrollTop = scrollCtrl.virtualTop;
    view.scrollLeft = viewport.scrollLeft;
    paint();
    void ensureWindow(false);
  };
  viewport.addEventListener("wheel", onWheel, { passive: false });

  // Mouse handling
  const onMouseDown = (ev: MouseEvent): void => {
    const target = ev.target instanceof HTMLElement ? ev.target : null;
    if (!target || target.classList.contains("sh-cell-editor")) return;

    const resizeColAttr = target.dataset.resizeCol;
    if (resizeColAttr !== undefined) {
      ev.preventDefault();
      const col = Number(resizeColAttr);
      resizing = { col, startX: ev.clientX, startPx: colWidthPx(col) };
      return;
    }

    const colHead = target.closest<HTMLElement>(".sh-col-head");
    if (colHead?.dataset.col !== undefined) {
      ev.preventDefault();
      const col = Number(colHead.dataset.col);
      void commitPendingEditIfAny().then((ok) => {
        if (!ok) return;
        const info = sheetInfo();
        const view = getSheetView();
        view.anchorCol = col;
        view.focusCol = col;
        view.anchorRow = 0;
        view.focusRow = Math.max(0, (info?.rows ?? 1) - 1);
        viewport.focus({ preventScroll: true });
        syncActiveCellMeta();
        paint();
      });
      return;
    }

    const rowHead = target.closest<HTMLElement>(".sh-row-head");
    if (rowHead?.dataset.row !== undefined) {
      ev.preventDefault();
      const row = Number(rowHead.dataset.row);
      void commitPendingEditIfAny().then((ok) => {
        if (!ok) return;
        const info = sheetInfo();
        const view = getSheetView();
        view.anchorRow = row;
        view.focusRow = row;
        view.anchorCol = 0;
        view.focusCol = Math.max(0, (info?.columns ?? 1) - 1);
        viewport.focus({ preventScroll: true });
        syncActiveCellMeta();
        paint();
      });
      return;
    }

    const cellEl = target.closest<HTMLElement>(".sh-cell");
    if (cellEl?.dataset.col !== undefined && cellEl.dataset.row !== undefined) {
      ev.preventDefault();
      const col = Number(cellEl.dataset.col);
      const row = Number(cellEl.dataset.row);
      const shift = ev.shiftKey;
      // The first click redraws the cell, so the browser's double click event never reaches it.
      const twice = ev.detail === 2 && !shift;
      void commitPendingEditIfAny().then((ok) => {
        if (!ok) return;
        const view = getSheetView();
        view.focusCol = col;
        view.focusRow = row;
        if (!shift) {
          view.anchorCol = col;
          view.anchorRow = row;
        }
        if (twice) {
          syncActiveCellMeta();
          startInlineEdit();
          return;
        }
        draggingSelection = true;
        viewport.focus({ preventScroll: true });
        syncActiveCellMeta();
        paint();
      });
    }
  };

  const onWindowMouseMove = (ev: MouseEvent): void => {
    if (resizing) {
      const nextPx = Math.max(48, resizing.startPx + (ev.clientX - resizing.startX));
      getSheetView().colWidths.set(resizing.col, pxToChars(nextPx));
      paint();
      return;
    }
    if (!draggingSelection) return;
    const elUnder = document.elementFromPoint(ev.clientX, ev.clientY);
    const cellEl = elUnder instanceof HTMLElement ? elUnder.closest<HTMLElement>(".sh-cell") : null;
    if (cellEl?.dataset.col !== undefined && cellEl.dataset.row !== undefined) {
      const col = Number(cellEl.dataset.col);
      const row = Number(cellEl.dataset.row);
      const view = getSheetView();
      if (view.focusCol !== col || view.focusRow !== row) {
        view.focusCol = col;
        view.focusRow = row;
        syncActiveCellMeta();
        paint();
      }
    }
  };

  const onWindowMouseUp = (): void => {
    if (resizing) {
      const col = resizing.col;
      const chars = getSheetView().colWidths.get(col) ?? DEFAULT_COL_CHARS;
      resizing = null;
      void applyColWidth(col, chars);
    }
    draggingSelection = false;
  };

  viewport.addEventListener("mousedown", onMouseDown);
  window.addEventListener("mousemove", onWindowMouseMove);
  window.addEventListener("mouseup", onWindowMouseUp);

  // Keyboard navigation & shortcuts on grid
  const onKeyDown = (ev: KeyboardEvent): void => {
    if (ev.target === activeInput) return;
    const mod = ev.ctrlKey || ev.metaKey;

    if (mod) {
      const k = ev.key.toLowerCase();
      if (k === "c") {
        ev.preventDefault();
        void copySelection();
        return;
      }
      if (k === "d") {
        ev.preventDefault();
        void fillSelection("down");
        return;
      }
      if (k === "r") {
        ev.preventDefault();
        void fillSelection("right");
        return;
      }
      if (ev.key === "Home") {
        ev.preventDefault();
        const view = getSheetView();
        moveFocus(-view.focusCol, -view.focusRow, ev.shiftKey);
        return;
      }
      if (ev.key === "End") {
        ev.preventDefault();
        const info = sheetInfo();
        const view = getSheetView();
        const lastCol = Math.max(0, (info?.columns ?? 1) - 1);
        const lastRow = Math.max(0, (info?.rows ?? 1) - 1);
        moveFocus(lastCol - view.focusCol, lastRow - view.focusRow, ev.shiftKey);
        return;
      }
      return;
    }

    switch (ev.key) {
      case "Escape":
        ev.preventDefault();
        callbacks.onExitGrid();
        return;
      case "ArrowUp":
        ev.preventDefault();
        moveFocus(0, -1, ev.shiftKey);
        return;
      case "ArrowDown":
        ev.preventDefault();
        moveFocus(0, 1, ev.shiftKey);
        return;
      case "ArrowLeft":
        ev.preventDefault();
        moveFocus(-1, 0, ev.shiftKey);
        return;
      case "ArrowRight":
        ev.preventDefault();
        moveFocus(1, 0, ev.shiftKey);
        return;
      case "Tab":
        ev.preventDefault();
        moveFocus(ev.shiftKey ? -1 : 1, 0, false);
        return;
      case "Enter":
        ev.preventDefault();
        moveFocus(0, ev.shiftKey ? -1 : 1, false);
        return;
      case "Home": {
        ev.preventDefault();
        const view = getSheetView();
        moveFocus(-view.focusCol, 0, ev.shiftKey);
        return;
      }
      case "End": {
        ev.preventDefault();
        const info = sheetInfo();
        const view = getSheetView();
        const lastCol = Math.max(0, (info?.columns ?? 1) - 1);
        moveFocus(lastCol - view.focusCol, 0, ev.shiftKey);
        return;
      }
      case "PageDown": {
        ev.preventDefault();
        const page = Math.max(5, Math.floor((viewport.clientHeight || 400) / ROW_HEIGHT) - 2);
        moveFocus(0, page, ev.shiftKey);
        return;
      }
      case "PageUp": {
        ev.preventDefault();
        const page = Math.max(5, Math.floor((viewport.clientHeight || 400) / ROW_HEIGHT) - 2);
        moveFocus(0, -page, ev.shiftKey);
        return;
      }
      case "Delete":
      case "Backspace":
        ev.preventDefault();
        void clearSelection();
        return;
      case "F2":
        ev.preventDefault();
        startInlineEdit();
        return;
      default:
        if (!ev.altKey && ev.key.length === 1) {
          ev.preventDefault();
          startInlineEdit(ev.key);
        }
    }
  };
  viewport.addEventListener("keydown", onKeyDown);

  const onPaste = (ev: ClipboardEvent): void => {
    if (ev.target === activeInput) return;
    ev.preventDefault();
    const text = ev.clipboardData?.getData("text/plain") ?? null;
    void pasteTextOrBlock(text);
  };
  viewport.addEventListener("paste", onPaste);

  const resizeObs = new ResizeObserver(() => {
    if (!destroyed) {
      scrollCtrl.clamp(viewport, scrollMetrics());
      paint();
      void ensureWindow(false);
    }
  });
  resizeObs.observe(viewport);

  // Restore saved scroll position and fetch initial window after mount
  queueMicrotask(() => {
    if (destroyed) return;
    const view = getSheetView();
    const metrics = scrollMetrics();
    sizer.style.height = `${metrics.domTotalHeight}px`;
    scrollCtrl.setVirtualTop(view.scrollTop, viewport, metrics);
    viewport.scrollLeft = view.scrollLeft;
    void ensureWindow(true);
  });

  return {
    element: viewport,
    refresh: (reloadWindow: boolean) => {
      if (destroyed) return;
      const metrics = scrollMetrics();
      sizer.style.height = `${metrics.domTotalHeight}px`;
      scrollCtrl.clamp(viewport, metrics);
      if (reloadWindow) {
        bodyWindow = null;
        frozenWindow = null;
        void ensureWindow(true);
      } else {
        paint();
      }
    },
    focusGrid: () => {
      if (!destroyed) viewport.focus({ preventScroll: true });
    },
    destroy: () => {
      destroyed = true;
      resizeObs.disconnect();
      viewport.removeEventListener("scroll", onScroll);
      viewport.removeEventListener("wheel", onWheel);
      viewport.removeEventListener("mousedown", onMouseDown);
      viewport.removeEventListener("keydown", onKeyDown);
      viewport.removeEventListener("paste", onPaste);
      window.removeEventListener("mousemove", onWindowMouseMove);
      window.removeEventListener("mouseup", onWindowMouseUp);
    },
  };
}
