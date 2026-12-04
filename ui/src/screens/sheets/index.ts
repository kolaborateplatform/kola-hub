import { badge, button, clear, el, icon } from "../../dom.js";
import { formatBytes, t } from "../../i18n.js";
import type { PaletteCommand } from "../../palette.js";
import { shortcutHint } from "../../shortcuts.js";
import { openCleanFile, pickAndOpenProject, renderApp, state } from "../../state.js";
import type { ScreenParts } from "../types.js";
import { createChartPanel, type SheetChartPanel } from "./chart-panel.js";
import { createFilterPanel, createSortPanel } from "./panels.js";
import { createSheetsGrid, type SheetsGridHandle } from "./grid.js";
import {
  addSheetTab,
  applyColWidth,
  applyFormat,
  applyFrozenRows,
  askDiscardRecovered,
  cellRef,
  closeSheetSession,
  commitDraft,
  copySelection,
  deleteAxis,
  deleteSheetTab,
  discardRecoveredEdits,
  fillSelection,
  followProject,
  formatToPreset,
  getColWidthChars,
  getSelectionRange,
  getSheetView,
  insertAxis,
  keepRecovered,
  loadSheetFiles,
  MAX_COL_CHARS,
  MIN_COL_CHARS,
  moveSheetTab,
  openSheetFile,
  pasteFromButton,
  presetToFormat,
  rangeRef,
  recoveryAsk,
  renameSheetTab,
  runSheetsRedo,
  runSheetsUndo,
  saveAsCsv,
  saveAsXlsx,
  sheetsStore,
  findState,
  replaceAll,
  sortSelection,
} from "./store.js";
import type { SheetsSession } from "./types.js";

let activeGrid: SheetsGridHandle | null = null;
let activeChartPanel: SheetChartPanel | null = null;
let focusTrackerInstalled = false;

function installFocusTracker(): void {
  if (focusTrackerInstalled) return;
  focusTrackerInstalled = true;
  document.addEventListener("focusin", (ev) => {
    if (state.route !== "sheets") return;
    const target = ev.target instanceof HTMLElement ? ev.target : null;
    if (target?.dataset.fk) {
      sheetsStore.focusKey = target.dataset.fk;
    }
  });
}

function restoreFocus(): void {
  if (state.route !== "sheets") return;
  const key = sheetsStore.focusKey;
  if (!key) return;
  if (key === "grid" && activeGrid) {
    activeGrid.focusGrid();
    return;
  }
  const node = document.querySelector<HTMLElement>(`[data-fk="${key}"]`);
  node?.focus({ preventScroll: true });
}

function destroyGrid(): void {
  sheetsStore.onChange = null;
  activeChartPanel = null;
  if (activeGrid) {
    activeGrid.destroy();
    activeGrid = null;
  }
}

function checkOption(label: string, checked: boolean, onChange: (v: boolean) => void): HTMLElement {
  const wrap = el("label", "sh-check");
  const box = el("input");
  box.type = "checkbox";
  box.checked = checked;
  box.addEventListener("change", () => onChange(box.checked));
  wrap.append(box, el("span", "", label));
  return wrap;
}

function textOption(label: string, value: string, onInput: (v: string) => void): HTMLInputElement {
  const input = el("input", "sh-find-inp");
  input.type = "text";
  input.value = value;
  input.placeholder = label;
  input.setAttribute("aria-label", label);
  input.addEventListener("input", () => onInput(input.value));
  return input;
}

export function leaveSheetsScreen(): void {
  destroyGrid();
}

export function sheetsUndo(): void {
  if (sheetsStore.session) void runSheetsUndo();
}

export function sheetsRedo(): void {
  if (sheetsStore.session) void runSheetsRedo();
}

export function sheetsCommands(): PaletteCommand[] {
  if (!sheetsStore.session) return [];
  return [
    {
      id: "sheets-undo",
      label: t("sheets.paletteUndo"),
      shortcut: shortcutHint("Z"),
      run: () => void runSheetsUndo(),
    },
    {
      id: "sheets-redo",
      label: t("sheets.paletteRedo"),
      shortcut: shortcutHint("Y"),
      run: () => void runSheetsRedo(),
    },
    {
      id: "sheets-chart",
      label: t("sheets.paletteChart"),
      run: () => activeChartPanel?.open(),
    },
    {
      id: "sheets-save-xlsx",
      label: t("sheets.paletteSaveXlsx"),
      run: () => void saveAsXlsx(),
    },
    {
      id: "sheets-save-csv",
      label: t("sheets.paletteSaveCsv"),
      run: () => void saveAsCsv(),
    },
    {
      id: "sheets-close",
      label: t("sheets.paletteClose"),
      run: () => void closeSheetSession(),
    },
  ];
}

function renderFilePicker(): ScreenParts {
  const header = el("div", "topbar");
  const headText = el("div", "topbar-text");
  headText.append(
    el("h1", "topbar-title", t("sheets.title")),
    el("div", "topbar-sub", t("sheets.subtitleEmpty")),
  );
  header.appendChild(headText);

  const body = el("div", "page-body");
  const card = el("div", "card");
  card.appendChild(el("h2", "card-title", t("sheets.pickHeading")));

  if (!state.activeProject) {
    card.appendChild(el("p", "muted", t("sheets.pickNoProject")));
    const row = el("div", "mt-sm");
    row.appendChild(
      button(t("home.openFolder"), "primary", () => {
        void pickAndOpenProject();
      }, "folder"),
    );
    card.appendChild(row);
    body.appendChild(card);
    return { header, body };
  }

  if (sheetsStore.loadingFiles || sheetsStore.files === null) {
    card.appendChild(el("p", "muted", t("sheets.pickLoading")));
    body.appendChild(card);
    return { header, body };
  }

  if (sheetsStore.files.length === 0) {
    card.appendChild(el("p", "muted", t("sheets.pickEmpty")));
    body.appendChild(card);
    return { header, body };
  }

  for (const file of sheetsStore.files) {
    const row = el("div", "lv row-between");
    const left = el("div", "row-gap-sm min-w-0 grow");
    left.append(
      icon("grid2", "ic-sm"),
      el("strong", "truncate", file.name),
      badge(
        t(file.format === "xlsx" ? "sheets.formatXlsx" : "sheets.formatCsv"),
        file.format === "xlsx" ? "blue" : "green",
      ),
      badge(formatBytes(file.sizeBytes), "grey"),
    );
    if (file.hasRecovery) {
      left.appendChild(badge(t("sheets.pickHasRecovery"), "amber"));
    }

    const right = el("div", "row-gap-sm");
    if (file.tooBig) {
      right.append(
        badge(t("sheets.pickTooBig"), "amber"),
        button(t("sheets.pickOpenInClean"), "outline", () => {
          void openCleanFile(file.id);
        }, "clean"),
      );
    } else {
      const opening = sheetsStore.openingFileId === file.id;
      const openBtn = button(
        opening ? t("sheets.pickOpening") : t("sheets.pickOpen"),
        "primary",
        () => void openSheetFile(file.id),
      );
      openBtn.disabled = sheetsStore.openingFileId !== null;
      right.appendChild(openBtn);
    }

    row.append(left, right);
    card.appendChild(row);
  }

  body.appendChild(card);
  return { header, body };
}

function renderNoteList(
  session: SheetsSession,
  key: string,
  headingKey: string,
  items: string[],
  tone: string,
): HTMLElement {
  const details = el("details", `note ${tone} sh-about`);
  const openKey = `${session.sessionId}:${key}`;
  details.open = sheetsStore.notesOpen.get(openKey) ?? false;
  details.addEventListener("toggle", () => sheetsStore.notesOpen.set(openKey, details.open));
  details.appendChild(el("summary", "", t(headingKey, { count: items.length }, items.length)));
  const list = el("ul");
  for (const item of items) list.appendChild(el("li", "", item));
  details.appendChild(list);
  return details;
}

function formatSessionSubtitle(session: SheetsSession): string {
  const params = {
    sheets: t("sheets.sheetCount", undefined, session.state.sheets.length),
    cells: t("sheets.filledCount", undefined, session.state.filledCells),
  };
  return session.state.dirty
    ? t("sheets.subtitleDirty", params)
    : t("sheets.subtitleSession", params);
}

function renderBanners(session: SheetsSession): HTMLElement | null {
  const parts: HTMLElement[] = [];

  if (session.recoveredEdits > 0) {
    const rec = el("div", "note note-amber row-between sh-banner");
    if (recoveryAsk.open) {
      rec.setAttribute("role", "alert");
      rec.append(
        el("span", "", t("sheets.recoveryAsk")),
        button(t("sheets.recoveryAskYes"), "outline", () => void discardRecoveredEdits()),
        button(t("sheets.recoveryAskNo"), "primary", keepRecovered),
      );
    } else {
      rec.append(
        el("span", "", t("sheets.recoveryBanner", undefined, session.recoveredEdits)),
        button(t("sheets.recoveryDiscard"), "outline", askDiscardRecovered, "restore"),
      );
    }
    parts.push(rec);
  }

  if (!session.state.recoveryOn) {
    parts.push(el("div", "note note-amber sh-banner", t("sheets.recoveryOff")));
  }

  if (session.notKept.length > 0) {
    parts.push(
      renderNoteList(session, "notKept", "sheets.notKeptHeading", session.notKept, "note-amber"),
    );
  }

  if (session.notices.length > 0) {
    parts.push(
      renderNoteList(session, "notices", "sheets.noticesHeading", session.notices, "note-neutral"),
    );
  }

  if (parts.length === 0) return null;
  const wrap = el("div", "sh-banners");
  wrap.append(...parts);
  return wrap;
}

function renderWorkbook(session: SheetsSession): ScreenParts {
  // Header
  const header = el("div", "topbar");
  const headText = el("div", "topbar-text");
  const subEl = el("div", "topbar-sub", formatSessionSubtitle(session));
  headText.append(el("h1", "topbar-title", session.fileName), subEl);

  const actions = el("div", "topbar-actions");
  const undoBtn = button(t("sheets.undo"), "ghost", () => void runSheetsUndo(), "undo");
  undoBtn.dataset.fk = "undo";
  undoBtn.disabled = !session.state.canUndo;

  const redoBtn = button(t("sheets.redo"), "ghost", () => void runSheetsRedo(), "redo");
  redoBtn.dataset.fk = "redo";
  redoBtn.disabled = !session.state.canRedo;

  const saveXlsxBtn = button(
    sheetsStore.saving ? t("sheets.saving") : t("sheets.saveXlsx"),
    "primary",
    () => void saveAsXlsx(),
    "save",
  );
  saveXlsxBtn.dataset.fk = "save-xlsx";
  saveXlsxBtn.disabled = sheetsStore.saving;

  const saveCsvBtn = button(t("sheets.saveCsv"), "outline", () => void saveAsCsv());
  saveCsvBtn.dataset.fk = "save-csv";
  saveCsvBtn.disabled = sheetsStore.saving;

  const closeBtn = button(t("sheets.closeFile"), "outline", () => void closeSheetSession());
  closeBtn.dataset.fk = "close";

  actions.append(undoBtn, redoBtn, saveCsvBtn, saveXlsxBtn, closeBtn);
  header.append(headText, actions);

  // Body workspace
  const body = el("div", "sh-workspace");

  const banners = renderBanners(session);
  if (banners) body.appendChild(banners);

  // Toolbar
  const toolbar = el("div", "sh-toolbar");
  toolbar.setAttribute("role", "toolbar");

  const editGrp = el("div", "sh-tool-group");
  const copyBtn = button(t("sheets.copy"), "outline", () => void copySelection());
  copyBtn.classList.add("sh-btn-sm");
  const pasteBtn = button(t("sheets.paste"), "outline", () => void pasteFromButton());
  pasteBtn.classList.add("sh-btn-sm");
  const fillDownBtn = button(t("sheets.fillDown"), "outline", () => void fillSelection("down"));
  fillDownBtn.classList.add("sh-btn-sm");
  const fillRightBtn = button(t("sheets.fillRight"), "outline", () => void fillSelection("right"));
  fillRightBtn.classList.add("sh-btn-sm");
  editGrp.append(copyBtn, pasteBtn, fillDownBtn, fillRightBtn);

  const structGrp = el("div", "sh-tool-group");
  const insRowBtn = button(t("sheets.insertRow"), "outline", () => void insertAxis("row"));
  insRowBtn.classList.add("sh-btn-sm");
  const delRowBtn = button(t("sheets.deleteRow"), "outline", () => void deleteAxis("row"));
  delRowBtn.classList.add("sh-btn-sm");
  const insColBtn = button(t("sheets.insertCol"), "outline", () => void insertAxis("column"));
  insColBtn.classList.add("sh-btn-sm");
  const delColBtn = button(t("sheets.deleteCol"), "outline", () => void deleteAxis("column"));
  delColBtn.classList.add("sh-btn-sm");
  structGrp.append(insRowBtn, delRowBtn, insColBtn, delColBtn);

  const fmtGrp = el("div", "sh-tool-group");
  const fmtSelect = el("select", "sh-select");
  fmtSelect.dataset.fk = "format";
  fmtSelect.setAttribute("aria-label", t("sheets.formatLabel"));
  const presets: [string, string][] = [
    ["general", "sheets.formatGeneral"],
    ["number", "sheets.formatNumber"],
    ["whole", "sheets.formatWhole"],
    ["percent", "sheets.formatPercent"],
    ["ugx", "sheets.formatUgx"],
    ["usd", "sheets.formatUsd"],
    ["date", "sheets.formatDate"],
  ];
  for (const [val, key] of presets) {
    const opt = el("option", "", t(key));
    opt.value = val;
    fmtSelect.appendChild(opt);
  }
  fmtSelect.addEventListener("change", () => {
    void applyFormat(presetToFormat(fmtSelect.value));
  });
  fmtGrp.appendChild(fmtSelect);

  const layoutGrp = el("div", "sh-tool-group");
  const widthInput = el("input", "sh-width-inp");
  widthInput.type = "number";
  widthInput.min = String(MIN_COL_CHARS);
  widthInput.max = String(MAX_COL_CHARS);
  widthInput.step = "1";
  widthInput.dataset.fk = "width";
  widthInput.setAttribute("aria-label", t("sheets.widthLabel"));
  const widthApplyBtn = button(t("sheets.widthApply"), "outline", () => {
    const n = Number(widthInput.value);
    if (Number.isFinite(n)) {
      const col = getSheetView().focusCol;
      void applyColWidth(col, n);
    }
  });
  widthApplyBtn.classList.add("sh-btn-sm");
  widthInput.addEventListener("keydown", (ev) => {
    if (ev.key === "Enter") {
      ev.preventDefault();
      widthApplyBtn.click();
    }
  });

  const freezeBtn = button(t("sheets.freezeTop"), "outline", () => {
    const info = sheetsStore.session?.state.sheets[sheetsStore.activeSheet];
    if (!info) return;
    if (info.frozenRows > 0) {
      void applyFrozenRows(0);
    } else {
      const target = Math.max(1, getSheetView().focusRow + 1);
      void applyFrozenRows(Math.min(target, 10));
    }
  });
  freezeBtn.classList.add("sh-btn-sm");
  freezeBtn.dataset.fk = "freeze";
  layoutGrp.append(widthInput, widthApplyBtn, freezeBtn);

  const sortGrp = el("div", "sh-tool-group");
  const sortUpBtn = button(t("sheets.sortAscending"), "outline", () => void sortSelection(false));
  sortUpBtn.classList.add("sh-btn-sm");
  const sortDownBtn = button(t("sheets.sortDescending"), "outline", () => void sortSelection(true));
  sortDownBtn.classList.add("sh-btn-sm");
  const sortPanel = createSortPanel();
  const sortSeveralBtn = button(t("sheets.sortSeveral"), "outline", () => sortPanel.toggle());
  sortSeveralBtn.classList.add("sh-btn-sm");
  const filterPanel = createFilterPanel();
  const filterBtn = button(t("sheets.filterView"), "outline", () => filterPanel.toggle());
  filterBtn.classList.add("sh-btn-sm");
  const chartPanel = createChartPanel();
  activeChartPanel = chartPanel;
  const chartBtn = button(t("sheets.chartButton"), "outline", () => chartPanel.toggle());
  chartBtn.classList.add("sh-btn-sm");
  chartBtn.dataset.fk = "chart";
  sortGrp.append(
    sortUpBtn,
    sortDownBtn,
    sortSeveralBtn,
    filterBtn,
    chartBtn,
    checkOption(t("sheets.sortHeader"), findState.header, (v) => (findState.header = v)),
  );

  const findGrp = el("div", "sh-tool-group");
  const findInput = textOption(t("sheets.findLabel"), findState.find, (v) => (findState.find = v));
  const withInput = textOption(
    t("sheets.replaceLabel"),
    findState.replaceWith,
    (v) => (findState.replaceWith = v),
  );
  const replaceBtn = button(t("sheets.replaceAll"), "outline", () => void replaceAll());
  replaceBtn.classList.add("sh-btn-sm");
  replaceBtn.dataset.fk = "replace-all";
  findGrp.append(
    findInput,
    withInput,
    replaceBtn,
    checkOption(t("sheets.findMatchCase"), findState.options.matchCase, (v) => (findState.options.matchCase = v)),
    checkOption(t("sheets.findWholeCell"), findState.options.wholeCell, (v) => (findState.options.wholeCell = v)),
    checkOption(t("sheets.findFormulas"), findState.options.formulas, (v) => (findState.options.formulas = v)),
    checkOption(t("sheets.findInSelection"), findState.inSelection, (v) => (findState.inSelection = v)),
  );

  toolbar.append(editGrp, structGrp, sortGrp, fmtGrp, layoutGrp, findGrp);
  body.appendChild(toolbar);
  body.append(sortPanel.node, filterPanel.node, chartPanel.node);

  // Formula bar
  const formulaBar = el("div", "sh-formula-bar");
  const refBadge = el("div", "sh-ref-badge", "A1");
  const fxLabel = el("span", "sh-fx-label", "fx");
  fxLabel.setAttribute("aria-hidden", "true");

  const formulaInput = el("input", "sh-formula-input");
  formulaInput.type = "text";
  formulaInput.dataset.fk = "formula";
  formulaInput.placeholder = t("sheets.formulaPlaceholder");

  const cellStatusWrap = el("div", "sh-cell-status");

  formulaInput.addEventListener("input", () => {
    if (sheetsStore.editing) {
      sheetsStore.editing.value = formulaInput.value;
      return;
    }
    const view = getSheetView();
    sheetsStore.editing = {
      col: view.focusCol,
      row: view.focusRow,
      value: formulaInput.value,
      source: "formula",
      sheet: sheetsStore.activeSheet,
      original: sheetsStore.activeCell?.input ?? "",
    };
  });

  formulaInput.addEventListener("keydown", (ev) => {
    if (ev.key === "Enter") {
      ev.preventDefault();
      void commitDraft().then((ok) => {
        if (ok) {
          sheetsStore.focusKey = "grid";
          activeGrid?.focusGrid();
        }
      });
    } else if (ev.key === "Escape") {
      ev.preventDefault();
      sheetsStore.editing = null;
      syncChrome();
      sheetsStore.focusKey = "grid";
      activeGrid?.focusGrid();
    }
  });

  formulaBar.append(refBadge, fxLabel, formulaInput, cellStatusWrap);
  body.appendChild(formulaBar);

  function syncChrome(): void {
    const cur = sheetsStore.session;
    if (!cur) return;
    subEl.textContent = formatSessionSubtitle(cur);
    undoBtn.disabled = !cur.state.canUndo;
    redoBtn.disabled = !cur.state.canRedo;

    const range = getSelectionRange();
    const view = getSheetView();
    const refText = rangeRef(range);
    refBadge.textContent = refText;
    formulaInput.setAttribute(
      "aria-label",
      t("sheets.formulaLabel", { cell: cellRef(view.focusCol, view.focusRow) }),
    );

    const ed = sheetsStore.editing;
    if (ed) {
      if (document.activeElement !== formulaInput) {
        formulaInput.value = ed.value;
      }
    } else if (document.activeElement !== formulaInput) {
      const cell = sheetsStore.activeCell;
      formulaInput.value = cell ? cell.input : "";
    }

    if (document.activeElement !== fmtSelect) {
      fmtSelect.value = formatToPreset(sheetsStore.activeCell?.format);
    }

    if (document.activeElement !== widthInput) {
      widthInput.value = String(Math.round(getColWidthChars(view.focusCol)));
    }

    const info = cur.state.sheets[sheetsStore.activeSheet];
    const chartSpan = chartBtn.querySelector("span");
    if (chartSpan && info) {
      chartSpan.textContent =
        info.chartCount > 0
          ? t("sheets.chartButtonCount", { count: info.chartCount })
          : t("sheets.chartButton");
    }
    chartPanel.syncSelection();
    const freezeSpan = freezeBtn.querySelector("span");
    if (freezeSpan && info) {
      if (info.frozenRows > 0) {
        freezeSpan.textContent = t("sheets.unfreeze");
      } else if (view.focusRow > 0) {
        freezeSpan.textContent = t("sheets.freezeHere", { rows: Math.min(view.focusRow + 1, 10) });
      } else {
        freezeSpan.textContent = t("sheets.freezeTop");
      }
    }

    clear(cellStatusWrap);
    const cell = sheetsStore.activeCell;
    if (cell?.saved) {
      cellStatusWrap.appendChild(badge(t("sheets.cellSavedBadge"), "amber"));
    } else if (cell?.kind === "error") {
      cellStatusWrap.appendChild(badge(t("sheets.cellErrorBadge", { error: cell.text }), "red"));
    }
  }

  // Grid
  const gridWrap = el("div", "sh-grid-wrap");
  const grid = createSheetsGrid({
    onSelectionChange: () => syncChrome(),
    onEditDraftChange: () => syncChrome(),
    onExitGrid: () => {
      sheetsStore.focusKey = "formula";
      formulaInput.focus({ preventScroll: true });
    },
  });
  activeGrid = grid;
  gridWrap.appendChild(grid.element);
  body.appendChild(gridWrap);

  // Sheet tabs bar
  const tabbar = el("div", "sh-tabbar");
  const tabsList = el("div", "sh-tabs-list");
  tabsList.setAttribute("role", "tablist");
  tabsList.setAttribute("aria-label", t("sheets.sheetTabsLabel"));

  session.state.sheets.forEach((sheet, idx) => {
    const active = idx === sheetsStore.activeSheet;
    const btn = el("button", active ? "sh-sheet-tab active" : "sh-sheet-tab", sheet.name);
    btn.type = "button";
    btn.setAttribute("role", "tab");
    btn.setAttribute("aria-selected", String(active));
    btn.dataset.fk = `sheet-tab-${idx}`;
    btn.addEventListener("click", () => {
      if (idx === sheetsStore.activeSheet) return;
      const switchNow = () => {
        sheetsStore.activeSheet = idx;
        sheetsStore.activeCell = null;
        sheetsStore.editing = null;
        sheetsStore.focusKey = "grid";
        renderApp();
      };
      void commitDraft().then((ok) => {
        if (ok) switchNow();
      });
    });
    tabsList.appendChild(btn);
  });

  tabbar.appendChild(tabsList);

  const activeName = session.state.sheets[sheetsStore.activeSheet]?.name ?? "";
  if (sheetsStore.renamingSheet) {
    const form = el("div", "sh-add-sheet-form");
    const input = el("input", "sh-add-sheet-input");
    input.type = "text";
    input.maxLength = 31;
    input.value = activeName;
    input.dataset.fk = "rename-sheet-input";
    input.addEventListener("keydown", (ev) => {
      if (ev.key === "Enter") {
        ev.preventDefault();
        void renameSheetTab(input.value);
      } else if (ev.key === "Escape") {
        ev.preventDefault();
        sheetsStore.renamingSheet = false;
        sheetsStore.focusKey = "grid";
        renderApp();
      }
    });
    const ok = button(t("sheets.renameSheetConfirm"), "primary", () => void renameSheetTab(input.value));
    ok.classList.add("sh-btn-sm");
    const cancel = button(t("sheets.addSheetCancel"), "ghost", () => {
      sheetsStore.renamingSheet = false;
      sheetsStore.focusKey = "grid";
      renderApp();
    });
    cancel.classList.add("sh-btn-sm");
    form.append(input, ok, cancel);
    tabbar.appendChild(form);
  } else if (sheetsStore.confirmingSheetDelete) {
    const form = el("div", "sh-add-sheet-form");
    form.appendChild(el("span", "sh-sheet-ask", t("sheets.deleteSheetAsk", { name: activeName })));
    const yes = button(t("sheets.deleteSheetConfirm"), "primary", () => void deleteSheetTab());
    yes.classList.add("sh-btn-sm");
    const no = button(t("sheets.deleteSheetKeep"), "ghost", () => {
      sheetsStore.confirmingSheetDelete = false;
      renderApp();
    });
    no.classList.add("sh-btn-sm");
    form.append(yes, no);
    tabbar.appendChild(form);
  } else {
    const count = session.state.sheets.length;
    const tools = el("div", "sh-add-sheet-form");
    const small = (label: string, onClick: () => void, off = false) => {
      const b = button(label, "ghost", onClick);
      b.classList.add("sh-btn-sm");
      b.disabled = off;
      return b;
    };
    tools.append(
      small(t("sheets.renameSheet"), () => {
        sheetsStore.renamingSheet = true;
        sheetsStore.focusKey = "rename-sheet-input";
        renderApp();
      }),
      small(t("sheets.moveSheetLeft"), () => void moveSheetTab(-1), sheetsStore.activeSheet === 0),
      small(
        t("sheets.moveSheetRight"),
        () => void moveSheetTab(1),
        sheetsStore.activeSheet >= count - 1,
      ),
      small(
        t("sheets.deleteSheet"),
        () => {
          sheetsStore.confirmingSheetDelete = true;
          renderApp();
        },
        count <= 1,
      ),
    );
    tabbar.appendChild(tools);
  }

  if (sheetsStore.addingSheet) {
    const addForm = el("div", "sh-add-sheet-form");
    const nameInput = el("input", "sh-add-sheet-input");
    nameInput.type = "text";
    nameInput.maxLength = 31;
    nameInput.value = sheetsStore.newSheetName;
    nameInput.placeholder = t("sheets.addSheetPlaceholder");
    nameInput.dataset.fk = "add-sheet-input";
    nameInput.addEventListener("input", () => {
      sheetsStore.newSheetName = nameInput.value;
    });
    nameInput.addEventListener("keydown", (ev) => {
      if (ev.key === "Enter") {
        ev.preventDefault();
        void addSheetTab(nameInput.value);
      } else if (ev.key === "Escape") {
        ev.preventDefault();
        sheetsStore.addingSheet = false;
        sheetsStore.newSheetName = "";
        sheetsStore.focusKey = "add-sheet";
        renderApp();
      }
    });

    const confirmBtn = button(
      t("sheets.addSheetConfirm"),
      "primary",
      () => void addSheetTab(nameInput.value),
    );
    confirmBtn.classList.add("sh-btn-sm");
    const cancelBtn = button(t("sheets.addSheetCancel"), "ghost", () => {
      sheetsStore.addingSheet = false;
      sheetsStore.newSheetName = "";
      sheetsStore.focusKey = "add-sheet";
      renderApp();
    });
    cancelBtn.classList.add("sh-btn-sm");
    addForm.append(nameInput, confirmBtn, cancelBtn);
    tabbar.appendChild(addForm);
  } else {
    const addBtn = button(
      t("sheets.addSheet"),
      "ghost",
      () => {
        sheetsStore.addingSheet = true;
        sheetsStore.newSheetName = "";
        sheetsStore.focusKey = "add-sheet-input";
        renderApp();
      },
      "plus",
    );
    addBtn.classList.add("sh-btn-sm");
    addBtn.dataset.fk = "add-sheet";
    tabbar.appendChild(addBtn);
  }

  body.appendChild(tabbar);

  sheetsStore.onChange = (reloadWindow: boolean) => {
    syncChrome();
    activeGrid?.refresh(reloadWindow);
    chartPanel.refresh();
  };

  syncChrome();
  queueMicrotask(restoreFocus);
  return { header, body };
}

export function renderSheetsScreen(): ScreenParts {
  installFocusTracker();
  destroyGrid();
  followProject();

  if (!sheetsStore.session) {
    if (state.activeProject && sheetsStore.files === null && !sheetsStore.loadingFiles) {
      void loadSheetFiles();
    }
    return renderFilePicker();
  }

  return renderWorkbook(sheetsStore.session);
}
