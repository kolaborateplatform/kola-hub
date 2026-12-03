import { badge, button, el, icon } from "../../dom.js";
import { formatBytes, formatNumber, t } from "../../i18n.js";
import type { PaletteCommand } from "../../palette.js";
import { printScreen } from "../../print.js";
import { shortcutHint } from "../../shortcuts.js";
import { pickAndOpenProject, renderApp, state } from "../../state.js";
import type { ScreenParts } from "../types.js";
import {
  exportDashboardPagePng,
  formatDashValue,
  renderChartCard,
  skippedNotes,
} from "./charts.js";
import { renderActiveEditor } from "./forms.js";
import {
  applyDashboard,
  closeDashSession,
  keepWorking,
  dashStore,
  loadDashFiles,
  loadSheetsForFile,
  MAX_CHARTS,
  MAX_FILTERS,
  MAX_TILES,
  openAddChart,
  openAddFilter,
  openAddTile,
  openDashSource,
  requestChangeTable,
  openEditChart,
  openEditFilter,
  openEditTile,
  openDashSaved,
  confirmDashReplace,
  requestDashLoad,
  requestDashNew,
  runDashRedo,
  runDashRefresh,
  runDashExportExcel,
  runDashSave,
  runDashUndo,
  showMoreTables,
  syncProjectScope,
} from "./store.js";
import type { Dashboard, Filter, FilterResult, TableFile, TileResult } from "./types.js";

let activeBody: HTMLElement | null = null;

export { runDashRedo, runDashUndo };

export function leaveDashboardsScreen(): void {
  if (activeBody) {
    dashStore.scrollTop = activeBody.scrollTop;
    activeBody = null;
  }
}

function dashPrintTitle(): string | undefined {
  const session = dashStore.session;
  if (!session) return undefined;
  return session.state.dashboard.name || session.sourceName;
}

export function dashboardsCommands(): PaletteCommand[] {
  if (!dashStore.session) return [];
  return [
    { id: "dash-add-tile", label: t("dashboards.paletteAddTile"), run: () => openAddTile() },
    { id: "dash-add-chart", label: t("dashboards.paletteAddChart"), run: () => openAddChart() },
    { id: "dash-add-filter", label: t("dashboards.paletteAddFilter"), run: () => openAddFilter() },
    { id: "dash-refresh", label: t("dashboards.paletteRefresh"), run: () => void runDashRefresh() },
    { id: "dash-save", label: t("dashboards.paletteSave"), run: () => void runDashSave() },
    {
      id: "dash-save-excel",
      label: t("dashboards.paletteSaveExcel"),
      run: () => void runDashExportExcel(),
    },
    { id: "dash-print", label: t("dashboards.palettePrint"), run: () => void printScreen(dashPrintTitle()) },
    {
      id: "dash-undo",
      label: t("dashboards.paletteUndo"),
      shortcut: shortcutHint("Z"),
      run: () => void runDashUndo(),
    },
    {
      id: "dash-redo",
      label: t("dashboards.paletteRedo"),
      shortcut: shortcutHint("Y"),
      run: () => void runDashRedo(),
    },
  ];
}

function summarizeFilter(f: Filter): string {
  const test = f.test;
  switch (test.op) {
    case "equals":
      return t("dashboards.filterSummaryEquals", { column: f.column, value: test.value });
    case "notEquals":
      return t("dashboards.filterSummaryNotEquals", { column: f.column, value: test.value });
    case "oneOf":
      return t("dashboards.filterSummaryOneOf", {
        column: f.column,
        values: test.values.join(", "),
      });
    case "contains":
      return t("dashboards.filterSummaryContains", { column: f.column, text: test.text });
    case "atLeast":
      return t("dashboards.filterSummaryAtLeast", {
        column: f.column,
        value: formatDashValue(test.value),
      });
    case "atMost":
      return t("dashboards.filterSummaryAtMost", {
        column: f.column,
        value: formatDashValue(test.value),
      });
    case "between":
      return t("dashboards.filterSummaryBetween", {
        column: f.column,
        min: formatDashValue(test.min),
        max: formatDashValue(test.max),
      });
    case "dateBetween":
      if (test.from && test.to) {
        return t("dashboards.filterSummaryDateBetween", {
          column: f.column,
          from: test.from,
          to: test.to,
        });
      }
      if (test.from) {
        return t("dashboards.filterSummaryDateFrom", { column: f.column, from: test.from });
      }
      if (test.to) {
        return t("dashboards.filterSummaryDateTo", { column: f.column, to: test.to });
      }
      return t("dashboards.filterSummaryDateAny", { column: f.column });
  }
}

function moveInArray<T>(items: T[], from: number, to: number): T[] {
  const copy = [...items];
  const [moved] = copy.splice(from, 1);
  copy.splice(to, 0, moved);
  return copy;
}

function renderTableRow(file: TableFile): HTMLElement {
  const row = el("div", "lv dash-table-row");
  const left = el("div", "row-gap-sm min-w-0 grow");
  left.append(
    icon("chart", "ic-sm"),
    el("strong", "truncate", file.name),
    badge(
      t(file.kind === "xlsx" ? "dashboards.tableKindXlsx" : "dashboards.tableKindCsv"),
      file.kind === "xlsx" ? "blue" : "grey",
    ),
    badge(formatBytes(file.sizeBytes), "grey"),
  );

  const right = el("div", "row-gap-sm");
  if (file.kind === "xlsx") {
    const sheets = dashStore.sheetsByFile[file.id];
    if (dashStore.loadingSheetsFor === file.id) {
      right.appendChild(el("span", "muted", t("dashboards.pickSheetLoading")));
    } else if (!sheets) {
      right.appendChild(
        button(t("dashboards.pickSheetLabel"), "outline", () => {
          void loadSheetsForFile(file.id);
        }),
      );
      right.appendChild(
        button(t("dashboards.pickOpen"), "primary", () => {
          void openDashSource(file.id, null);
        }),
      );
    } else if (sheets.length === 0) {
      right.appendChild(el("span", "muted", t("dashboards.pickSheetNone")));
    } else {
      const sel = el("select", "inp inp-sm");
      sel.setAttribute("aria-label", t("dashboards.pickSheetLabel"));
      for (const s of sheets) {
        const opt = el("option", "", s);
        opt.value = s;
        sel.appendChild(opt);
      }
      sel.value = dashStore.selectedSheetByFile[file.id] ?? sheets[0];
      sel.addEventListener("change", () => {
        dashStore.selectedSheetByFile[file.id] = sel.value;
      });
      right.append(
        sel,
        button(t("dashboards.pickOpen"), "primary", () => {
          void openDashSource(file.id, sel.value);
        }),
      );
    }
  } else {
    right.appendChild(
      button(t("dashboards.pickOpen"), "primary", () => {
        void openDashSource(file.id, null);
      }),
    );
  }

  row.append(left, right);
  return row;
}

function renderPicker(): ScreenParts {
  const header = el("div", "topbar");
  const headText = el("div", "topbar-text");
  headText.append(
    el("h1", "topbar-title", t("dashboards.title")),
    el("div", "topbar-sub", t("dashboards.subtitleEmpty")),
  );
  header.appendChild(headText);

  const body = el("div", "page-body");
  const card = el("div", "card");
  card.appendChild(el("h2", "card-title", t("dashboards.pickHeading")));

  if (!state.activeProject) {
    card.appendChild(el("p", "muted", t("dashboards.pickNoProject")));
    const row = el("div", "mt-sm");
    row.appendChild(
      button(
        t("home.openFolder"),
        "primary",
        () => {
          void pickAndOpenProject();
        },
        "folder",
      ),
    );
    card.appendChild(row);
    body.appendChild(card);
    return { header, body };
  }

  if (!dashStore.files && !dashStore.loadingFiles) {
    void loadDashFiles();
  }

  if (dashStore.loadingFiles && !dashStore.files) {
    card.appendChild(el("p", "muted", t("common.loading")));
    body.appendChild(card);
    return { header, body };
  }

  const tables = dashStore.files?.tables ?? [];
  if (tables.length === 0) {
    card.appendChild(el("p", "muted", t("dashboards.pickEmpty")));
    body.appendChild(card);
    return { header, body };
  }

  card.appendChild(el("p", "muted", t("dashboards.pickHint")));
  const shown = tables.slice(0, dashStore.visibleTables);
  for (const file of shown) {
    card.appendChild(renderTableRow(file));
  }
  const remaining = tables.length - shown.length;
  if (remaining > 0) {
    const moreRow = el("div", "mt-sm");
    moreRow.appendChild(
      button(t("dashboards.pickShowMore", { remaining }), "outline", () => showMoreTables()),
    );
    card.appendChild(moreRow);
  }
  body.appendChild(card);

  const savedList = dashStore.files?.dashboards ?? [];
  if (savedList.length > 0) {
    const savedCard = el("div", "card");
    savedCard.append(
      el("h2", "card-title", t("dashboards.pickSavedHeading")),
      el("p", "muted", t("dashboards.pickSavedHint")),
    );
    for (const d of savedList.slice(0, 50)) {
      const row = el("div", "lv row-between");
      row.append(
        el("span", "truncate", d.name),
        badge(formatBytes(d.sizeBytes), "grey"),
        button(t("dashboards.openSavedOpen"), "outline", () => void openDashSaved(d.id)),
      );
      savedCard.appendChild(row);
    }
    body.appendChild(savedCard);
  }

  return { header, body };
}

function renderProblemsBanners(missing: string[], repeated: string[]): HTMLElement[] {
  const banners: HTMLElement[] = [];
  if (missing.length > 0) {
    const box = el("div", "note note-amber");
    box.setAttribute("role", "alert");
    box.append(
      el("div", "bold", t("dashboards.missingBannerTitle")),
      el("div", "", t("dashboards.missingBannerBody", { columns: missing.join(", ") })),
    );
    banners.push(box);
  }
  if (repeated.length > 0) {
    const box = el("div", "note note-amber");
    box.setAttribute("role", "alert");
    box.append(
      el("div", "bold", t("dashboards.repeatedBannerTitle")),
      el("div", "", t("dashboards.repeatedBannerBody", { columns: repeated.join(", ") })),
    );
    banners.push(box);
  }
  return banners;
}

function renderTileCard(
  tile: TileResult,
  index: number,
  total: number,
  dashboard: Dashboard,
): HTMLElement {
  const card = el("article", "card dash-tile-card");

  const head = el("div", "dash-card-head");
  head.appendChild(el("div", "dash-tile-title truncate", tile.title));

  const controls = el("div", "btn-row-tight dash-no-print");
  if (index > 0) {
    controls.appendChild(
      button(t("dashboards.moveUp"), "ghost", () => {
        const next = structuredClone(dashboard);
        next.tiles = moveInArray(next.tiles, index, index - 1);
        void applyDashboard(next);
      }),
    );
  }
  if (index < total - 1) {
    controls.appendChild(
      button(t("dashboards.moveDown"), "ghost", () => {
        const next = structuredClone(dashboard);
        next.tiles = moveInArray(next.tiles, index, index + 1);
        void applyDashboard(next);
      }),
    );
  }
  controls.append(
    button(t("dashboards.edit"), "ghost", () => openEditTile(index)),
    button(t("dashboards.remove"), "ghost", () => {
      const next = structuredClone(dashboard);
      next.tiles.splice(index, 1);
      if (dashStore.editor?.kind === "tile" && dashStore.editor.index === index) {
        dashStore.editor = null;
      }
      void applyDashboard(next);
    }),
  );
  head.appendChild(controls);
  card.appendChild(head);

  if (tile.blocked) {
    const warn = el("div", "note note-amber mt-sm");
    if (tile.blocked.missing.length > 0) {
      warn.appendChild(
        el("div", "", t("dashboards.blockedMissing", { columns: tile.blocked.missing.join(", ") })),
      );
    }
    if (tile.blocked.repeated.length > 0) {
      warn.appendChild(
        el(
          "div",
          "",
          t("dashboards.blockedRepeated", { columns: tile.blocked.repeated.join(", ") }),
        ),
      );
    }
    card.appendChild(warn);
    return card;
  }

  const valText = tile.value === null ? t("dashboards.tileNoValue") : formatDashValue(tile.value);
  card.appendChild(el("div", "dash-tile-value", valText));

  const meta = el("div", "dash-footnotes");
  const countText =
    tile.column === null
      ? t("dashboards.tileRowsCounted", undefined, tile.counted)
      : t("dashboards.tileCounted", undefined, tile.counted);
  meta.appendChild(el("span", "muted", countText));
  for (const note of skippedNotes(tile.skipped)) {
    meta.appendChild(el("span", "muted", note));
  }
  card.appendChild(meta);
  return card;
}

function renderFilterRow(
  filter: Filter,
  result: FilterResult | undefined,
  index: number,
  dashboard: Dashboard,
): HTMLElement {
  const row = el("div", "dash-filter-chip");
  const textCol = el("div", "min-w-0 grow");
  textCol.appendChild(el("div", "bold break-word", summarizeFilter(filter)));
  if (result && (result.empty > 0 || result.unreadable > 0 || result.ambiguous > 0)) {
    const notes = el("div", "dash-footnotes");
    if (result.empty > 0) {
      notes.appendChild(el("span", "muted", t("dashboards.filterDroppedEmpty", undefined, result.empty)));
    }
    if (result.unreadable > 0) {
      notes.appendChild(
        el("span", "muted", t("dashboards.filterDroppedUnreadable", undefined, result.unreadable)),
      );
    }
    if (result.ambiguous > 0) {
      notes.appendChild(
        el("span", "muted", t("dashboards.filterDroppedAmbiguous", undefined, result.ambiguous)),
      );
    }
    textCol.appendChild(notes);
  }
  const actions = el("div", "btn-row-tight dash-no-print");
  actions.append(
    button(t("dashboards.edit"), "ghost", () => openEditFilter(index)),
    button(t("dashboards.remove"), "ghost", () => {
      const next = structuredClone(dashboard);
      next.filters.splice(index, 1);
      if (dashStore.editor?.kind === "filter" && dashStore.editor.index === index) {
        dashStore.editor = null;
      }
      void applyDashboard(next);
    }),
  );
  row.append(textCol, actions);
  return row;
}

function scheduleRestore(body: HTMLElement): void {
  const targetScroll = dashStore.scrollTop;
  const focusKey = dashStore.pendingFocusKey;
  dashStore.pendingFocusKey = null;
  queueMicrotask(() => {
    body.scrollTop = targetScroll;
    if (focusKey) {
      const target = body.querySelector<HTMLElement>(`[data-focus-key="${focusKey}"]`);
      target?.focus();
    }
  });
}

export function renderDashboardsScreen(): ScreenParts {
  syncProjectScope();
  const session = dashStore.session;
  if (!session) {
    activeBody = null;
    return renderPicker();
  }

  const dashboard = session.state.dashboard;
  const evaluation = dashStore.evaluation;
  const renderedSvgs: SVGSVGElement[] = [];

  const sub = session.sheet
    ? t("dashboards.subtitleSessionSheet", {
        source: session.sourceName,
        sheet: session.sheet,
        rows: t("rows.count", undefined, session.rowCount),
        cols: t("cols.count", undefined, session.columns.length),
      })
    : t("dashboards.subtitleSession", {
        source: session.sourceName,
        rows: t("rows.count", undefined, session.rowCount),
        cols: t("cols.count", undefined, session.columns.length),
      });

  const header = el("div", "topbar");
  const headText = el("div", "topbar-text");
  const titleRow = el("div", "row-gap-sm");
  titleRow.appendChild(el("h1", "topbar-title", dashboard.name || t("dashboards.title")));
  if (session.state.unsaved) {
    titleRow.appendChild(badge(t("dashboards.unsavedTag"), "amber"));
  } else if (session.state.file) {
    titleRow.appendChild(badge(t("dashboards.savedTag", { name: session.state.file.name }), "green"));
  }
  headText.append(titleRow, el("div", "topbar-sub", sub));

  const actions = el("div", "topbar-actions dash-no-print");
  const undoBtn = button(t("dashboards.actionUndo"), "ghost", () => void runDashUndo(), "undo");
  undoBtn.disabled = dashStore.undoStack.length === 0;
  const redoBtn = button(t("dashboards.actionRedo"), "ghost", () => void runDashRedo(), "redo");
  redoBtn.disabled = dashStore.redoStack.length === 0;
  const refreshBtn = button(
    t("dashboards.actionRefresh"),
    "outline",
    () => void runDashRefresh(),
    "refresh",
  );
  const pageImgBtn = button(
    t("dashboards.actionSavePageImage"),
    "outline",
    () => {
      if (evaluation) {
        void exportDashboardPagePng(dashboard.name || session.sourceName, sub, evaluation, renderedSvgs);
      }
    },
    "image",
  );
  const excelBtn = button(
    t("dashboards.actionSaveExcel"),
    "outline",
    () => void runDashExportExcel(),
    "save",
  );
  const printBtn = button(
    t("dashboards.actionPrint"),
    "outline",
    () => void printScreen(dashPrintTitle()),
    "print",
  );
  const changeBtn = button(t("dashboards.actionChangeTable"), "outline", requestChangeTable);
  const saveBtn = button(t("dashboards.actionSave"), "primary", () => void runDashSave(), "save");
  actions.append(undoBtn, redoBtn, refreshBtn, pageImgBtn, excelBtn, printBtn, changeBtn, saveBtn);
  header.append(headText, actions);

  const body = el("div", "page-body dash-body");
  activeBody = body;
  body.addEventListener("scroll", () => {
    dashStore.scrollTop = body.scrollTop;
  });
  if (session.state.journalFailed) {
    body.appendChild(el("div", "note note-amber dash-no-print", t("dashboards.recoveryOff")));
  }
  if (dashStore.confirmLeave) {
    const ask = el("div", "note note-amber row-between dash-no-print");
    ask.setAttribute("role", "alert");
    ask.append(
      el("span", "", t("dashboards.leaveAsk")),
      button(t("dashboards.leaveYes"), "outline", () => void closeDashSession()),
      button(t("dashboards.leaveNo"), "primary", keepWorking),
    );
    body.appendChild(ask);
  }

  if (dashStore.confirmReplace) {
    const ask = el("div", "note note-amber row-between dash-no-print");
    ask.setAttribute("role", "alert");
    ask.append(
      el("span", "", t("dashboards.replaceAsk")),
      button(t("dashboards.replaceYes"), "outline", confirmDashReplace),
      button(t("dashboards.replaceNo"), "primary", keepWorking),
    );
    body.appendChild(ask);
  }

  // Top control strip: name, open saved, new blank, matched row count.
  const bar = el("div", "card dash-toolbar dash-no-print");

  const nameForm = el("form", "dash-name-form");
  const nameId = "dash-name-input";
  const nameLabel = el("label", "field-label", t("dashboards.nameLabel"));
  nameLabel.htmlFor = nameId;
  const nameInput = el("input", "inp inp-md");
  nameInput.id = nameId;
  nameInput.type = "text";
  nameInput.value = dashStore.nameDraft;
  nameInput.placeholder = t("dashboards.namePlaceholder");
  nameInput.dataset.focusKey = "dash-name";
  nameInput.addEventListener("input", () => {
    dashStore.nameDraft = nameInput.value;
  });
  const renameBtn = button(t("dashboards.applyName"), "outline", () => {
    const trimmed = dashStore.nameDraft.trim();
    if (trimmed === dashboard.name) return;
    const next = structuredClone(dashboard);
    next.name = trimmed;
    dashStore.pendingFocusKey = "dash-name";
    void applyDashboard(next);
  });
  renameBtn.type = "submit";
  nameForm.addEventListener("submit", (ev) => {
    ev.preventDefault();
    renameBtn.click();
  });
  const nameRow = el("div", "row-gap-sm");
  nameRow.append(nameInput, renameBtn);
  const nameWrap = el("div", "dash-field");
  nameWrap.append(nameLabel, nameRow);
  nameForm.appendChild(nameWrap);

  const savedWrap = el("div", "dash-field");
  const savedLabel = el("label", "field-label", t("dashboards.openSavedLabel"));
  const savedSelId = "dash-saved-select";
  savedLabel.htmlFor = savedSelId;
  const savedList = dashStore.files?.dashboards ?? [];
  const savedRow = el("div", "row-gap-sm");
  if (savedList.length === 0) {
    savedRow.appendChild(el("span", "muted", t("dashboards.openSavedNone")));
  } else {
    const savedSel = el("select", "inp inp-md");
    savedSel.id = savedSelId;
    const placeholder = el("option", "", t("dashboards.openSavedChoose"));
    placeholder.value = "";
    savedSel.appendChild(placeholder);
    for (const d of savedList) {
      const opt = el("option", "", d.name);
      opt.value = d.id;
      savedSel.appendChild(opt);
    }
    savedSel.value = dashStore.selectedSavedId;
    savedSel.addEventListener("change", () => {
      dashStore.selectedSavedId = savedSel.value;
      renderApp();
    });
    const loadBtn = button(t("dashboards.openSavedRun"), "outline", () => {
      if (dashStore.selectedSavedId) requestDashLoad(dashStore.selectedSavedId);
    });
    loadBtn.disabled = !dashStore.selectedSavedId;
    savedRow.append(savedSel, loadBtn);
  }
  savedWrap.append(savedLabel, savedRow);

  const rightTools = el("div", "dash-toolbar-right");
  if (evaluation) {
    rightTools.appendChild(
      badge(
        t("dashboards.rowsMatched", {
          matched: formatNumber(evaluation.rowsMatched),
          total: formatNumber(evaluation.rowsInSource),
        }),
        "grey",
      ),
    );
  }
  rightTools.appendChild(button(t("dashboards.actionNew"), "outline", requestDashNew));

  bar.append(nameForm, savedWrap, rightTools);
  body.appendChild(bar);

  // Missing or repeated column warnings.
  const missing = evaluation?.missingColumns ?? session.state.problems.missing;
  const repeated = evaluation?.repeatedColumns ?? session.state.problems.repeated;
  for (const banner of renderProblemsBanners(missing, repeated)) {
    body.appendChild(banner);
  }

  // Filters section.
  const filterSec = el("section", "section");
  const filterHead = el("div", "row-between");
  filterHead.appendChild(el("h2", "section-title", t("dashboards.sectionFilters")));
  const addFilterBtn = button(t("dashboards.addFilter"), "outline", () => openAddFilter(), "plus");
  addFilterBtn.classList.add("dash-no-print");
  addFilterBtn.disabled = dashboard.filters.length >= MAX_FILTERS;
  if (addFilterBtn.disabled) {
    addFilterBtn.title = t("dashboards.limitReached", { limit: MAX_FILTERS });
  }
  filterHead.appendChild(addFilterBtn);
  filterSec.appendChild(filterHead);

  const filterEditor = renderActiveEditor(session.columns, "filter");
  if (filterEditor) filterSec.appendChild(filterEditor);

  if (dashboard.filters.length === 0) {
    filterSec.classList.add("dash-no-print");
    filterSec.appendChild(el("p", "muted", t("dashboards.emptyFilters")));
  } else {
    const filterList = el("div", "dash-filter-list");
    dashboard.filters.forEach((f, idx) => {
      filterList.appendChild(renderFilterRow(f, evaluation?.filters[idx], idx, dashboard));
    });
    filterSec.appendChild(filterList);
  }
  body.appendChild(filterSec);

  // Number tiles section.
  const tileSec = el("section", "section");
  const tileHead = el("div", "row-between");
  tileHead.appendChild(el("h2", "section-title", t("dashboards.sectionTiles")));
  const addTileBtn = button(t("dashboards.addTile"), "outline", () => openAddTile(), "plus");
  addTileBtn.classList.add("dash-no-print");
  addTileBtn.disabled = dashboard.tiles.length >= MAX_TILES;
  if (addTileBtn.disabled) {
    addTileBtn.title = t("dashboards.limitReached", { limit: MAX_TILES });
  }
  tileHead.appendChild(addTileBtn);
  tileSec.appendChild(tileHead);

  const tileEditor = renderActiveEditor(session.columns, "tile");
  if (tileEditor) tileSec.appendChild(tileEditor);

  const tileResults = evaluation?.tiles ?? [];
  if (tileResults.length === 0) {
    tileSec.classList.add("dash-no-print");
    tileSec.appendChild(el("p", "muted", t("dashboards.emptyTiles")));
  } else {
    const tileGrid = el("div", "dash-tile-grid");
    tileResults.forEach((tile, idx) => {
      tileGrid.appendChild(renderTileCard(tile, idx, tileResults.length, dashboard));
    });
    tileSec.appendChild(tileGrid);
  }
  body.appendChild(tileSec);

  // Charts section.
  const chartSec = el("section", "section");
  const chartHead = el("div", "row-between");
  chartHead.appendChild(el("h2", "section-title", t("dashboards.sectionCharts")));
  const addChartBtn = button(t("dashboards.addChart"), "primary", () => openAddChart(), "plus");
  addChartBtn.classList.add("dash-no-print");
  addChartBtn.disabled = dashboard.charts.length >= MAX_CHARTS;
  if (addChartBtn.disabled) {
    addChartBtn.title = t("dashboards.limitReached", { limit: MAX_CHARTS });
  }
  chartHead.appendChild(addChartBtn);
  chartSec.appendChild(chartHead);

  const chartEditor = renderActiveEditor(session.columns, "chart");
  if (chartEditor) chartSec.appendChild(chartEditor);

  const chartResults = evaluation?.charts ?? [];
  if (chartResults.length === 0) {
    chartSec.classList.add("dash-no-print");
    chartSec.appendChild(el("p", "muted", t("dashboards.emptyCharts")));
  } else {
    const chartGrid = el("div", "kh-chart-grid");
    chartResults.forEach((result, idx) => {
      const def = dashboard.charts[idx];
      const { card, svg } = renderChartCard(result, def, {
        onEdit: () => openEditChart(idx),
        onRemove: () => {
          const next = structuredClone(dashboard);
          next.charts.splice(idx, 1);
          if (dashStore.editor?.kind === "chart" && dashStore.editor.index === idx) {
            dashStore.editor = null;
          }
          void applyDashboard(next);
        },
        onMoveUp:
          idx > 0
            ? () => {
                const next = structuredClone(dashboard);
                next.charts = moveInArray(next.charts, idx, idx - 1);
                void applyDashboard(next);
              }
            : undefined,
        onMoveDown:
          idx < chartResults.length - 1
            ? () => {
                const next = structuredClone(dashboard);
                next.charts = moveInArray(next.charts, idx, idx + 1);
                void applyDashboard(next);
              }
            : undefined,
      });
      if (svg) renderedSvgs.push(svg);
      chartGrid.appendChild(card);
    });
    chartSec.appendChild(chartGrid);
  }
  body.appendChild(chartSec);

  scheduleRestore(body);
  return { header, body };
}
