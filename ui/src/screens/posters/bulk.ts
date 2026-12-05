// Bulk certificates ("Make one for each name"): pick CSV/Excel, check markers, preview rows, save a PDF.
import { badge, button, el } from "../../dom.js";
import { t } from "../../i18n.js";
import { state } from "../../state.js";
import { designApi } from "./api.js";
import { shownPageNumber } from "./pages.js";
import { startPdf } from "./pdf.js";
import { renderDesignSvg, wrapText } from "./render.js";
import {
  effectiveItems,
  flushDraft,
  cancelPdf,
  postersError,
  redraw,
  resolvePictureSize,
  resolvePictureUrl,
  run,
  ui,
  type BulkProblem,
  type BulkState,
  type OpenDesign,
} from "./store.js";
import type { DesignTable, ItemView } from "./types.js";

const MAX_BULK_PAGES = 500;
const PLACEHOLDER_RE = /\{([^{}]+)\}/g;

export function findPlaceholders(items: ItemView[]): string[] {
  const seen = new Set<string>();
  const out: string[] = [];
  for (const v of items) {
    if (v.item.kind !== "text") continue;
    PLACEHOLDER_RE.lastIndex = 0;
    let m: RegExpExecArray | null = PLACEHOLDER_RE.exec(v.item.text);
    while (m) {
      const name = m[1].trim();
      if (name && !seen.has(name)) {
        seen.add(name);
        out.push(name);
      }
      m = PLACEHOLDER_RE.exec(v.item.text);
    }
  }
  return out;
}

function fillText(text: string, colMap: Map<string, number>, row: string[]): string {
  return text.replace(PLACEHOLDER_RE, (full, raw: string) => {
    const idx = colMap.get(raw.trim());
    if (idx === undefined) return full;
    return row[idx] ?? "";
  });
}

function buildColumnMap(columns: string[]): Map<string, number> {
  const map = new Map<string, number>();
  columns.forEach((name, idx) => {
    const trimmed = name.trim();
    if (trimmed && !map.has(trimmed)) map.set(trimmed, idx);
  });
  return map;
}

function fillItemsForRow(items: ItemView[], colMap: Map<string, number>, row: string[]): ItemView[] {
  return items.map((v) => {
    if (v.item.kind !== "text") return v;
    return {
      ...v,
      item: { ...v.item, text: fillText(v.item.text, colMap, row) },
    };
  });
}

function scanRows(items: ItemView[], table: DesignTable): BulkProblem[] {
  const markers = findPlaceholders(items);
  const colMap = buildColumnMap(table.columns);
  const matched = markers.filter((m) => colMap.has(m));
  const problems: BulkProblem[] = [];
  const limit = Math.min(table.rows.length, MAX_BULK_PAGES);

  for (let r = 0; r < limit; r++) {
    const row = table.rows[r];
    const emptyCols = matched.filter((m) => {
      const idx = colMap.get(m);
      return idx !== undefined && (row[idx] ?? "").trim() === "";
    });
    if (emptyCols.length > 0) {
      problems.push({ row: r + 1, kind: "empty", columns: emptyCols });
    }
    let hasOverflow = false;
    for (const v of items) {
      if (v.item.kind !== "text") continue;
      const text = fillText(v.item.text, colMap, row);
      if (wrapText(text, v.item.w, v.item.h, v.item.size, v.item.bold).overflows) {
        hasOverflow = true;
        break;
      }
    }
    if (hasOverflow) {
      problems.push({ row: r + 1, kind: "overflow" });
    }
  }
  return problems;
}

function tableFiles() {
  return state.files.filter((f) => f.kind === "csv" || f.kind === "xlsx");
}

async function loadTable(open: OpenDesign, bulk: BulkState, fileId: string, sheet: string | null): Promise<void> {
  const project = state.activeProject;
  if (!project) return;
  bulk.fileId = fileId;
  bulk.sheet = sheet;
  bulk.loading = true;
  bulk.error = null;
  bulk.table = null;
  bulk.problems = [];
  bulk.previewRow = 0;
  redraw();
  try {
    const table = await designApi.table(project.id, fileId, sheet);
    if (ui.bulk !== bulk) return;
    bulk.table = table;
    if (table.sheets.length > 0 && !bulk.sheet) {
      bulk.sheet = table.sheets[0];
    }
    bulk.problems = scanRows(effectiveItems(open), table);
  } catch (err) {
    if (ui.bulk !== bulk) return;
    bulk.error = postersError(err);
  } finally {
    if (ui.bulk === bulk) {
      bulk.loading = false;
      redraw();
    }
  }
}

export function openBulk(): Promise<void> {
  return run(async () => {
    const open = ui.open;
    if (!open) return;
    if (!(await flushDraft())) return;
    const files = tableFiles();
    const bulk: BulkState = {
      fileId: files[0]?.id ?? null,
      sheet: null,
      loading: false,
      error: null,
      table: null,
      previewRow: 0,
      problems: [],
    };
    ui.bulk = bulk;
    if (bulk.fileId) {
      void loadTable(open, bulk, bulk.fileId, null);
    }
  });
}

function runBulkPdf(bulk: BulkState): Promise<void> {
  const table = bulk.table;
  if (!table) return Promise.resolve();
  const count = Math.min(table.rows.length, MAX_BULK_PAGES);
  const colMap = buildColumnMap(table.columns);
  return startPdf(count, (items, i) => fillItemsForRow(items, colMap, table.rows[i]));
}

function renderMarkersBlock(open: OpenDesign, table: DesignTable): HTMLElement {
  const box = el("div", "ps-bulk-section");
  box.appendChild(el("div", "field-label", t("posters.bulkColumns")));
  const colRow = el("div", "ps-chip-row");
  for (const col of table.columns) {
    colRow.appendChild(badge(col, "grey"));
  }
  box.appendChild(colRow);

  box.appendChild(el("div", "field-label mt-sm", t("posters.bulkMarkers")));
  const markers = findPlaceholders(effectiveItems(open));
  if (markers.length === 0) {
    box.appendChild(el("p", "muted", t("posters.bulkNoMarkers")));
    return box;
  }

  const colMap = buildColumnMap(table.columns);
  const markRow = el("div", "ps-chip-row");
  for (const m of markers) {
    const ok = colMap.has(m);
    const label = ok
      ? `{${m}} (${t("posters.bulkMatched")})`
      : `{${m}} (${t("posters.bulkMissing")})`;
    markRow.appendChild(badge(label, ok ? "green" : "amber"));
  }
  box.appendChild(markRow);
  return box;
}

function renderProblemsBlock(problems: BulkProblem[]): HTMLElement {
  const box = el("div", "ps-bulk-section");
  box.appendChild(el("div", "field-label", t("posters.bulkProblemsTitle")));
  if (problems.length === 0) {
    box.appendChild(el("div", "note note-green", t("posters.bulkNoProblems")));
    return box;
  }
  const list = el("ul", "ps-problem-list");
  for (const p of problems.slice(0, 60)) {
    const text =
      p.kind === "overflow"
        ? t("posters.bulkProblemOverflow", { row: p.row })
        : t("posters.bulkProblemEmpty", { row: p.row, columns: (p.columns ?? []).join(", ") });
    list.appendChild(el("li", "", text));
  }
  box.appendChild(list);
  return box;
}

function renderPreviewBlock(open: OpenDesign, bulk: BulkState, table: DesignTable): HTMLElement {
  const box = el("div", "ps-bulk-preview");
  const total = Math.min(table.rows.length, MAX_BULK_PAGES);
  const idx = Math.max(0, Math.min(bulk.previewRow, Math.max(0, total - 1)));
  bulk.previewRow = idx;

  const nav = el("div", "row-between ps-bulk-nav");
  nav.appendChild(el("strong", "", t("posters.bulkPreview")));
  const controls = el("div", "row-gap-sm");
  const prev = button(t("posters.bulkPrev"), "outline", () => {
    bulk.previewRow = Math.max(0, bulk.previewRow - 1);
    redraw();
  });
  prev.disabled = idx <= 0;
  const next = button(t("posters.bulkNext"), "outline", () => {
    bulk.previewRow = Math.min(total - 1, bulk.previewRow + 1);
    redraw();
  });
  next.disabled = idx >= total - 1;
  controls.append(
    prev,
    el("span", "muted", t("posters.bulkRowOf", { current: total === 0 ? 0 : idx + 1, total })),
    next,
  );
  nav.appendChild(controls);
  box.appendChild(nav);

  const stage = el("div", "ps-bulk-stage");
  const colMap = buildColumnMap(table.columns);
  const items =
    total > 0 ? fillItemsForRow(effectiveItems(open), colMap, table.rows[idx]) : effectiveItems(open);
  const { svg } = renderDesignSvg(
    {
      width: open.state.width,
      height: open.state.height,
      background: open.state.background,
      items,
    },
    { interactive: false, pictureUrl: resolvePictureUrl, pictureSize: resolvePictureSize, idPrefix: "bprev" },
  );
  stage.appendChild(svg);
  box.appendChild(stage);
  return box;
}

export function renderBulkView(open: OpenDesign): HTMLElement | null {
  const bulk = ui.bulk;
  if (!bulk) return null;

  const wrap = el("div", "page-body ps-bulk");
  const top = el("div", "row-between");
  top.append(
    el("h2", "card-title", t("posters.bulkTitle")),
    button(t("posters.bulkClose"), "outline", () => {
      cancelPdf();
      ui.bulk = null;
      redraw();
    }),
  );
  wrap.appendChild(top);
  wrap.appendChild(el("p", "muted", t("posters.bulkIntro")));

  const files = tableFiles();
  if (files.length === 0) {
    wrap.appendChild(el("div", "note note-amber", t("posters.bulkNoTables")));
    return wrap;
  }

  const pickCard = el("div", "card ps-bulk-controls");
  const fileWrap = el("div", "ps-field");
  const fileLbl = el("label", "field-label", t("posters.bulkFile"));
  fileLbl.htmlFor = "ps-bulk-file";
  const fileSel = el("select", "inp inp-md");
  fileSel.id = "ps-bulk-file";
  for (const f of files) {
    const opt = el("option", "", f.name);
    opt.value = f.id;
    opt.selected = f.id === bulk.fileId;
    fileSel.appendChild(opt);
  }
  fileSel.addEventListener("change", () => {
    void loadTable(open, bulk, fileSel.value, null);
  });
  fileWrap.append(fileLbl, fileSel);
  pickCard.appendChild(fileWrap);

  if (bulk.table && bulk.table.sheets.length > 1) {
    const sheetWrap = el("div", "ps-field");
    const sheetLbl = el("label", "field-label", t("posters.bulkSheet"));
    sheetLbl.htmlFor = "ps-bulk-sheet";
    const sheetSel = el("select", "inp inp-sm");
    sheetSel.id = "ps-bulk-sheet";
    for (const sh of bulk.table.sheets) {
      const opt = el("option", "", sh);
      opt.value = sh;
      opt.selected = sh === bulk.sheet;
      sheetSel.appendChild(opt);
    }
    sheetSel.addEventListener("change", () => {
      if (bulk.fileId) void loadTable(open, bulk, bulk.fileId, sheetSel.value);
    });
    sheetWrap.append(sheetLbl, sheetSel);
    pickCard.appendChild(sheetWrap);
  }
  wrap.appendChild(pickCard);

  if (bulk.loading) {
    wrap.appendChild(el("p", "muted", t("common.loading")));
    return wrap;
  }
  if (bulk.error) {
    const err = el("div", "note note-amber", bulk.error);
    err.setAttribute("role", "alert");
    wrap.appendChild(err);
    return wrap;
  }
  if (!bulk.table) return wrap;

  if (bulk.table.truncated) {
    wrap.appendChild(el("div", "note note-amber", t("posters.bulkTruncated")));
  }

  if (open.state.pages.length > 1) {
    wrap.appendChild(
      el("p", "muted", t("posters.bulkWhichPage", { page: shownPageNumber(open), total: open.state.pages.length })),
    );
  }

  const grid = el("div", "ps-bulk-grid");
  const left = el("div", "card stack-sm");
  left.append(renderMarkersBlock(open, bulk.table), renderProblemsBlock(bulk.problems));

  const count = Math.min(bulk.table.rows.length, MAX_BULK_PAGES);
  const actionRow = el("div", "btn-row mt-sm");
  if (ui.pdf) {
    const status = el("span", "muted", t("posters.pdfMaking", { done: ui.pdf.done, total: ui.pdf.total }));
    status.setAttribute("role", "status");
    actionRow.append(status);
    if (!ui.pdf.finishing) actionRow.append(button(t("posters.cancel"), "outline", cancelPdf));
  } else {
    const makeBtn = button(
      t("posters.bulkMakePdf", { count }),
      "primary",
      () => void runBulkPdf(bulk),
      "save",
    );
    makeBtn.disabled = count === 0;
    actionRow.appendChild(makeBtn);
  }
  left.appendChild(actionRow);

  grid.append(left, renderPreviewBlock(open, bulk, bulk.table));
  wrap.appendChild(grid);
  return wrap;
}
