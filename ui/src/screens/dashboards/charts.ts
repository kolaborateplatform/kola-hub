import {
  chartFigure,
  exportChartPng,
  exportChartSvg,
  renderChart,
  resolveBrandTokens,
  type ChartLabels,
  type ChartSpec,
} from "../../charts/index.js";
import { button, el } from "../../dom.js";
import { formatNumber, t } from "../../i18n.js";
import { setNotice } from "../../state.js";
import type {
  Category,
  Chart,
  ChartResult,
  Evaluation,
  Role,
  Skipped,
  TileResult,
} from "./types.js";

function sanitizeFileSlug(raw: string, fallback: string): string {
  const cleaned = raw
    .trim()
    .toLowerCase()
    .replace(/[^a-z0-9]+/g, "-")
    .replace(/^-+|-+$/g, "");
  return cleaned || fallback;
}

function triggerDownload(blob: Blob, filename: string): void {
  const url = URL.createObjectURL(blob);
  const a = document.createElement("a");
  a.href = url;
  a.download = filename;
  document.body.appendChild(a);
  a.click();
  a.remove();
  setTimeout(() => URL.revokeObjectURL(url), 1000);
}

function localizedRoleLabel(text: string, role: Role): string {
  if (role === "empty") return t("dashboards.chartRoleEmpty");
  if (role === "other") return t("dashboards.chartRoleOther");
  return text;
}

function chartLabels(): ChartLabels {
  return {
    empty: t("dashboards.chartEmptyLabel"),
    other: t("dashboards.chartRoleOther"),
    category: t("dashboards.chartCategoryLabel"),
    value: t("dashboards.chartValueLabel"),
    series: t("dashboards.chartSeriesLabel"),
    share: t("dashboards.chartShareLabel"),
    total: t("dashboards.chartTotalLabel"),
    xAxis: t("dashboards.chartXAxisLabel"),
    yAxis: t("dashboards.chartYAxisLabel"),
  };
}

export function formatDashValue(value: number): string {
  if (!Number.isFinite(value)) return "";
  if (Number.isInteger(value)) return formatNumber(value);
  return value.toLocaleString("en-US", { maximumFractionDigits: 2 });
}

export function toChartSpec(result: ChartResult, def?: Chart): ChartSpec {
  const title = result.title || def?.title || t("dashboards.sectionCharts");
  const options = {
    title,
    xLabel: def?.kind === "scatter" ? def.x : def?.group?.column,
    yLabel: def?.kind === "scatter" ? def.y : def?.measure?.column,
    valueFormat: formatDashValue,
    labels: chartLabels(),
  };

  if (result.kind === "scatter") {
    return {
      kind: "scatter",
      data: {
        series: result.series.map((s) => ({
          name: localizedRoleLabel(s.name, s.role),
          points: (s.points ?? []).map(([x, y]) => ({ x, y })),
        })),
      },
      options,
    };
  }

  const categories = result.categories.map((c: Category) => localizedRoleLabel(c.label, c.role));

  if (result.kind === "pie" || result.kind === "donut") {
    const first = result.series[0];
    const slices = categories.map((label, i) => ({
      label,
      value: first?.values?.[i] ?? 0,
    }));
    return {
      kind: result.kind,
      data: { slices },
      options,
    };
  }

  return {
    kind: result.kind,
    data: {
      categories,
      series: result.series.map((s) => ({
        name: localizedRoleLabel(s.name, s.role),
        values: (s.values ?? []).map((v) => (v === null ? Number.NaN : v)),
      })),
    },
    options,
  };
}

export function skippedNotes(skipped: Skipped): string[] {
  const notes: string[] = [];
  if (skipped.emptyCells > 0) {
    notes.push(t("dashboards.skippedEmptyCells", undefined, skipped.emptyCells));
  }
  if (skipped.notNumbers > 0) {
    notes.push(t("dashboards.skippedNotNumbers", undefined, skipped.notNumbers));
  }
  if (skipped.emptyDates > 0) {
    notes.push(t("dashboards.skippedEmptyDates", undefined, skipped.emptyDates));
  }
  if (skipped.unreadableDates > 0) {
    notes.push(t("dashboards.skippedUnreadableDates", undefined, skipped.unreadableDates));
  }
  return notes;
}

export function chartNotes(result: ChartResult): string[] {
  const notes = skippedNotes(result.skipped);
  if (result.groupsCombined > 0) {
    notes.push(t("dashboards.noteGroupsCombined", undefined, result.groupsCombined));
  }
  if (result.seriesCombined > 0) {
    notes.push(t("dashboards.noteSeriesCombined", undefined, result.seriesCombined));
  }
  if (result.negativeDropped > 0) {
    notes.push(t("dashboards.noteNegativeDropped", undefined, result.negativeDropped));
  }
  if (result.kind === "scatter" && result.pointsTotal > result.pointsShown) {
    notes.push(
      t("dashboards.notePointsThinned", {
        shown: formatNumber(result.pointsShown),
        total: formatNumber(result.pointsTotal),
      }),
    );
  }
  return notes;
}

export async function downloadChartPng(svg: SVGSVGElement, title: string): Promise<void> {
  try {
    const blob = await exportChartPng(svg, { scale: 2 });
    const name = `${sanitizeFileSlug(title, "chart")}.png`;
    triggerDownload(blob, name);
    setNotice("green", t("dashboards.chartImageSaved", { name }));
  } catch {
    setNotice("red", t("dashboards.imageExportFailed"));
  }
}

export function downloadChartSvg(svg: SVGSVGElement, title: string): void {
  try {
    const xml = exportChartSvg(svg);
    const blob = new Blob([xml], { type: "image/svg+xml;charset=utf-8" });
    const name = `${sanitizeFileSlug(title, "chart")}.svg`;
    triggerDownload(blob, name);
    setNotice("green", t("dashboards.chartSvgSaved", { name }));
  } catch {
    setNotice("red", t("dashboards.imageExportFailed"));
  }
}

export interface ChartCardCallbacks {
  onEdit: () => void;
  onRemove: () => void;
  onMoveUp?: () => void;
  onMoveDown?: () => void;
}

export function renderChartCard(
  result: ChartResult,
  def: Chart | undefined,
  callbacks: ChartCardCallbacks,
): { card: HTMLElement; svg: SVGSVGElement | null } {
  const card = el("article", "card dash-chart-card");

  const head = el("div", "dash-card-head");
  const titleText = result.title || def?.title || t("dashboards.sectionCharts");
  head.appendChild(el("h3", "card-title-sm truncate", titleText));

  const controls = el("div", "btn-row-tight dash-no-print");
  let renderedSvg: SVGSVGElement | null = null;

  if (!result.blocked) {
    const spec = toChartSpec(result, def);
    renderedSvg = renderChart(spec);
    const pngBtn = button(t("dashboards.chartSavePng"), "ghost", () => {
      if (renderedSvg) void downloadChartPng(renderedSvg, titleText);
    }, "image");
    const svgBtn = button(t("dashboards.chartSaveSvg"), "ghost", () => {
      if (renderedSvg) downloadChartSvg(renderedSvg, titleText);
    });
    controls.append(pngBtn, svgBtn);
  }

  if (callbacks.onMoveUp) {
    controls.appendChild(button(t("dashboards.moveUp"), "ghost", callbacks.onMoveUp));
  }
  if (callbacks.onMoveDown) {
    controls.appendChild(button(t("dashboards.moveDown"), "ghost", callbacks.onMoveDown));
  }
  controls.append(
    button(t("dashboards.edit"), "ghost", callbacks.onEdit),
    button(t("dashboards.remove"), "ghost", callbacks.onRemove),
  );
  head.appendChild(controls);
  card.appendChild(head);

  if (result.blocked) {
    const box = el("div", "note note-amber mt-sm");
    if (result.blocked.missing.length > 0) {
      box.appendChild(
        el(
          "div",
          "",
          t("dashboards.blockedMissing", { columns: result.blocked.missing.join(", ") }),
        ),
      );
    }
    if (result.blocked.repeated.length > 0) {
      box.appendChild(
        el(
          "div",
          "",
          t("dashboards.blockedRepeated", { columns: result.blocked.repeated.join(", ") }),
        ),
      );
    }
    card.appendChild(box);
  } else if (renderedSvg) {
    const spec = toChartSpec(result, def);
    const wrap = el("div", "dash-chart-wrap");
    wrap.appendChild(chartFigure(renderedSvg, spec));
    card.appendChild(wrap);

    const notes = chartNotes(result);
    if (notes.length > 0) {
      const foot = el("div", "dash-footnotes");
      for (const note of notes) {
        foot.appendChild(el("span", "muted", note));
      }
      card.appendChild(foot);
    }
  }

  return { card, svg: renderedSvg };
}

function loadSvgImage(svg: SVGSVGElement): Promise<HTMLImageElement> {
  const xml = exportChartSvg(svg);
  const blob = new Blob([xml], { type: "image/svg+xml;charset=utf-8" });
  const url = URL.createObjectURL(blob);
  return new Promise((resolve, reject) => {
    const img = new Image();
    img.onload = () => {
      URL.revokeObjectURL(url);
      resolve(img);
    };
    img.onerror = () => {
      URL.revokeObjectURL(url);
      reject(new Error("SVG decode failed"));
    };
    img.src = url;
  });
}

/**
 * Composes the dashboard title, number tiles, and rendered SVG charts onto a single PNG.
 */
export async function exportDashboardPagePng(
  title: string,
  subtitle: string,
  evaluation: Evaluation,
  svgs: SVGSVGElement[],
): Promise<void> {
  try {
    const tokens = resolveBrandTokens();
    const scale = 2;
    const width = 1280;
    const pad = 32;
    const gap = 16;

    const tiles: TileResult[] = evaluation.tiles;
    const tileCols = Math.min(4, Math.max(1, tiles.length));
    const tileRows = tiles.length > 0 ? Math.ceil(tiles.length / tileCols) : 0;
    const tileHeight = 96;

    const chartCols = svgs.length > 1 ? 2 : 1;
    const chartWidth = (width - pad * 2 - gap * (chartCols - 1)) / chartCols;
    const chartHeight = Math.round((chartWidth * 360) / 620);
    const chartRows = svgs.length > 0 ? Math.ceil(svgs.length / chartCols) : 0;

    const headerH = 72;
    const tilesH = tileRows > 0 ? tileRows * tileHeight + (tileRows - 1) * gap + 24 : 0;
    const chartsH = chartRows > 0 ? chartRows * chartHeight + (chartRows - 1) * gap : 0;
    const totalHeight = pad * 2 + headerH + tilesH + chartsH;

    const canvas = document.createElement("canvas");
    canvas.width = width * scale;
    canvas.height = totalHeight * scale;
    const ctx = canvas.getContext("2d");
    if (!ctx) throw new Error("No canvas context");
    ctx.scale(scale, scale);

    ctx.fillStyle = "#f9fafb";
    ctx.fillRect(0, 0, width, totalHeight);

    let y = pad;
    ctx.fillStyle = tokens.ink;
    ctx.font = `600 22px ${tokens.fontSans}`;
    ctx.fillText(title || t("dashboards.title"), pad, y + 24);
    ctx.fillStyle = tokens.muted;
    ctx.font = `400 13px ${tokens.fontSans}`;
    ctx.fillText(subtitle, pad, y + 48);
    y += headerH;

    if (tiles.length > 0) {
      const tileW = (width - pad * 2 - gap * (tileCols - 1)) / tileCols;
      for (let i = 0; i < tiles.length; i++) {
        const tile = tiles[i];
        const col = i % tileCols;
        const row = Math.floor(i / tileCols);
        const x = pad + col * (tileW + gap);
        const ty = y + row * (tileHeight + gap);

        ctx.fillStyle = tokens.white;
        ctx.strokeStyle = tokens.border;
        ctx.lineWidth = 1;
        ctx.fillRect(x, ty, tileW, tileHeight);
        ctx.strokeRect(x, ty, tileW, tileHeight);

        ctx.fillStyle = tokens.muted;
        ctx.font = `600 12px ${tokens.fontSans}`;
        ctx.fillText(tile.title.slice(0, 32), x + 14, ty + 26);

        ctx.fillStyle = tokens.ink;
        ctx.font = `600 24px ${tokens.fontSans}`;
        const valText = tile.blocked
          ? t("dashboards.tileNoValue")
          : tile.value === null
            ? t("dashboards.tileNoValue")
            : formatDashValue(tile.value);
        ctx.fillText(valText, x + 14, ty + 62);
      }
      y += tilesH;
    }

    const images = await Promise.all(svgs.map(loadSvgImage));
    for (let i = 0; i < images.length; i++) {
      const col = i % chartCols;
      const row = Math.floor(i / chartCols);
      const x = pad + col * (chartWidth + gap);
      const cy = y + row * (chartHeight + gap);
      ctx.fillStyle = tokens.white;
      ctx.strokeStyle = tokens.border;
      ctx.lineWidth = 1;
      ctx.fillRect(x, cy, chartWidth, chartHeight);
      ctx.drawImage(images[i], x, cy, chartWidth, chartHeight);
      ctx.strokeRect(x, cy, chartWidth, chartHeight);
    }

    const blob = await new Promise<Blob>((resolve, reject) => {
      canvas.toBlob((b) => (b ? resolve(b) : reject(new Error("PNG failed"))), "image/png");
    });
    const name = `${sanitizeFileSlug(title, "dashboard")}.png`;
    triggerDownload(blob, name);
    setNotice("green", t("dashboards.pageImageSaved", { name }));
  } catch {
    setNotice("red", t("dashboards.imageExportFailed"));
  }
}
