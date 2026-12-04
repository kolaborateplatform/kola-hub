// Mouse drag/resize with snapping + guide lines, and keyboard controls for the Posters canvas.
import { svgEl } from "../../charts/svg.js";
import { t } from "../../i18n.js";
import { state } from "../../state.js";
import { resolveAllColours } from "./colours.js";
import { cancelPenDrawing, clearPenDraft, finishPenDrawing, hasPenDraft, nudgeActivePoint } from "./pen.js";
import {
  itemAccessibleLabel,
  lineEndpoints,
  updateConnectorLinePreview,
  updateDragPreview,
  updateLineEndPreview,
  updateMultiMovePreview,
  updateRotatePreview,
} from "./render.js";
import {
  canOutlineItem,
  connectSelected,
  copySelected,
  copyValue,
  currentItem,
  effectiveItems,
  combineSelected,
  groupSelected,
  moveItems,
  outlineSelected,
  redraw,
  removeSelected,
  rotateSelected,
  selectAllItems,
  selectedItems,
  selectItem,
  setCropping,
  setItemProps,
  toggleSelectItem,
  ungroupSelected,
  changeItem,
  ui,
  type OpenDesign,
} from "./store.js";
import type { BrandName, Item, Segment, Subpath } from "./types.js";
import { panBy, panStepFromKey, setSpacePanning, zoomIn, zoomOut, zoomReset } from "./viewport.js";

const SNAP_TOL = 28;
const MIN_POS = -10000;
const MAX_POS = 10000;
const MAX_SIZE = 10000;
const STEP_NORMAL = 10;
const STEP_FINE = 1;

export interface SnapGuides {
  x: number | null;
  y: number | null;
}

function clamp(val: number, lo: number, hi: number): number {
  return Math.max(lo, Math.min(hi, Math.round(val)));
}

function clampGeometry(item: Item, x: number, y: number, w: number, h: number): Item {
  const nx = clamp(x, MIN_POS, MAX_POS);
  const ny = clamp(y, MIN_POS, MAX_POS);
  if (item.kind === "line") {
    let nw = clamp(w, 0, MAX_SIZE);
    let nh = clamp(h, 0, MAX_SIZE);
    if (nw === 0 && nh === 0) nw = 10;
    return { ...item, x: nx, y: ny, w: nw, h: nh };
  }
  return {
    ...item,
    x: nx,
    y: ny,
    w: clamp(w, 20, MAX_SIZE),
    h: clamp(h, 20, MAX_SIZE),
  };
}

function snapAxisMove(pos: number, size: number, pageLen: number): { pos: number; guide: number | null } {
  const targets = [0, pageLen / 2, pageLen];
  const anchors = [
    { val: pos, offset: 0 },
    { val: pos + size / 2, offset: size / 2 },
    { val: pos + size, offset: size },
  ];
  let bestDist = SNAP_TOL + 1;
  let bestPos = pos;
  let bestGuide: number | null = null;
  for (const target of targets) {
    for (const anchor of anchors) {
      const dist = Math.abs(anchor.val - target);
      if (dist < bestDist) {
        bestDist = dist;
        bestPos = Math.round(target - anchor.offset);
        bestGuide = target;
      }
    }
  }
  return { pos: bestPos, guide: bestGuide };
}

function snapEdge(edge: number, pageLen: number): { edge: number; guide: number | null } {
  const targets = [0, pageLen / 2, pageLen];
  let bestDist = SNAP_TOL + 1;
  let best = edge;
  let guide: number | null = null;
  for (const target of targets) {
    const dist = Math.abs(edge - target);
    if (dist < bestDist) {
      bestDist = dist;
      best = Math.round(target);
      guide = target;
    }
  }
  return { edge: best, guide };
}

function applyResize(
  start: Item,
  handle: string,
  dx: number,
  dy: number,
  pageW: number,
  pageH: number,
): { item: Item; guides: SnapGuides } {
  let left = start.x;
  let right = start.x + start.w;
  let top = start.y;
  let bottom = start.y + start.h;
  let gx: number | null = null;
  let gy: number | null = null;
  const minSpan = start.kind === "line" ? 0 : 20;

  if (handle.includes("w")) {
    const snapped = snapEdge(start.x + dx, pageW);
    left = Math.min(right - minSpan, snapped.edge);
    gx = snapped.guide;
  }
  if (handle.includes("e")) {
    const snapped = snapEdge(start.x + start.w + dx, pageW);
    right = Math.max(left + minSpan, snapped.edge);
    gx = snapped.guide;
  }
  if (handle.includes("n")) {
    const snapped = snapEdge(start.y + dy, pageH);
    top = Math.min(bottom - minSpan, snapped.edge);
    gy = snapped.guide;
  }
  if (handle.includes("s")) {
    const snapped = snapEdge(start.y + start.h + dy, pageH);
    bottom = Math.max(top + minSpan, snapped.edge);
    gy = snapped.guide;
  }

  return {
    item: clampGeometry(start, left, top, right - left, bottom - top),
    guides: { x: gx, y: gy },
  };
}

function drawGuides(svg: SVGSVGElement, guides: SnapGuides, pageW: number, pageH: number): void {
  const layer = svg.querySelector<SVGGElement>("[data-guides]");
  if (!layer) return;
  layer.replaceChildren();
  if (guides.x !== null) {
    layer.appendChild(
      svgEl("line", {
        x1: guides.x,
        y1: 0,
        x2: guides.x,
        y2: pageH,
        class: "ps-guide-line",
      }),
    );
  }
  if (guides.y !== null) {
    layer.appendChild(
      svgEl("line", {
        x1: 0,
        y1: guides.y,
        x2: pageW,
        y2: guides.y,
        class: "ps-guide-line",
      }),
    );
  }
}

export function clientToSvgUnits(
  svg: SVGSVGElement,
  clientX: number,
  clientY: number,
  pageW: number,
  pageH: number,
): { x: number; y: number } {
  const rect = svg.getBoundingClientRect();
  const sx = rect.width > 0 ? pageW / rect.width : 1;
  const sy = rect.height > 0 ? pageH / rect.height : 1;
  return {
    x: (clientX - rect.left) * sx,
    y: (clientY - rect.top) * sy,
  };
}

function scaleSubpaths(subpaths: Subpath[], startW: number, startH: number, endW: number, endH: number): Subpath[] {
  const sx = startW > 0 ? endW / startW : 1;
  const sy = startH > 0 ? endH / startH : 1;
  const rx = (v: number): number => Math.round(v * sx);
  const ry = (v: number): number => Math.round(v * sy);
  return subpaths.map((sub) => ({
    closed: sub.closed,
    start: [rx(sub.start[0]), ry(sub.start[1])],
    segments: sub.segments.map((seg): Segment =>
      seg.length === 2
        ? [rx(seg[0]), ry(seg[1])]
        : [rx(seg[0]), ry(seg[1]), rx(seg[2]), ry(seg[3]), rx(seg[4]), ry(seg[5])],
    ),
  }));
}

function turnPoint(px: number, py: number, cx: number, cy: number, tenths: number): { x: number; y: number } {
  if (!tenths) return { x: px, y: py };
  const rad = ((tenths / 10) * Math.PI) / 180;
  const sin = Math.sin(rad);
  const cos = Math.cos(rad);
  const dx = px - cx;
  const dy = py - cy;
  return { x: cx + dx * cos - dy * sin, y: cy + dx * sin + dy * cos };
}

interface AncestorGroup {
  id: number;
  cx: number;
  cy: number;
  rot: number;
}

interface LineHitTarget {
  item: Item;
  ancestors: AncestorGroup[];
}

interface TargetRef {
  item: Item;
  ancestors: AncestorGroup[];
}

interface AttachedLinePreview {
  line: Extract<Item, { kind: "line" }>;
  g: SVGGElement;
  ancestors: AncestorGroup[];
  fromTarget: TargetRef | null;
  toTarget: TargetRef | null;
  curStartPage: { x: number; y: number };
  curEndPage: { x: number; y: number };
}

interface ConnectorPreview {
  entries: AttachedLinePreview[];
  movedRootIds: Set<number>;
  palette: Record<BrandName, string>;
}

function toPage(pt: { x: number; y: number }, ancestors: AncestorGroup[], rotateId?: number, rotateTenths?: number): { x: number; y: number } {
  let out = pt;
  for (let i = ancestors.length - 1; i >= 0; i -= 1) {
    const a = ancestors[i];
    const rot = rotateId === a.id && rotateTenths !== undefined ? rotateTenths : a.rot;
    if (rot) out = turnPoint(out.x, out.y, a.cx, a.cy, rot);
  }
  return out;
}

function fromPage(pt: { x: number; y: number }, ancestors: AncestorGroup[], rotateId?: number, rotateTenths?: number): { x: number; y: number } {
  let out = pt;
  for (const a of ancestors) {
    const rot = rotateId === a.id && rotateTenths !== undefined ? rotateTenths : a.rot;
    if (rot) out = turnPoint(out.x, out.y, a.cx, a.cy, -rot);
  }
  return out;
}

function ancestorsTransform(ancestors: AncestorGroup[]): string {
  return ancestors
    .filter((a) => a.rot !== 0)
    .map((a) => `rotate(${a.rot / 10} ${a.cx} ${a.cy})`)
    .join(" ");
}

function findItemAncestors(items: Item[], targetId: number, ancestors: AncestorGroup[] = []): AncestorGroup[] | null {
  for (const item of items) {
    if (item.id === targetId) return ancestors;
    if (item.kind === "group") {
      const next = [...ancestors, { id: item.id, cx: item.x + item.w / 2, cy: item.y + item.h / 2, rot: item.rotation ?? 0 }];
      const found = findItemAncestors(item.children, targetId, next);
      if (found) return found;
    }
  }
  return null;
}

function hitTargetForLine(
  items: Item[],
  px: number,
  py: number,
  excludeIds: Set<number>,
  ancestors: AncestorGroup[] = [],
): LineHitTarget | null {
  const pad = 24;
  for (let i = items.length - 1; i >= 0; i -= 1) {
    const item = items[i];
    if (item.hidden) continue;
    const cx = item.x + item.w / 2;
    const cy = item.y + item.h / 2;
    const rot = item.rotation ?? 0;
    const local = turnPoint(px, py, cx, cy, -rot);
    if (item.kind === "group") {
      const childHit = hitTargetForLine(item.children, local.x, local.y, excludeIds, [
        ...ancestors,
        { id: item.id, cx, cy, rot },
      ]);
      if (childHit) return childHit;
    }
    if (item.kind === "line" || excludeIds.has(item.id)) continue;
    if (
      local.x >= item.x - pad &&
      local.x <= item.x + item.w + pad &&
      local.y >= item.y - pad &&
      local.y <= item.y + item.h + pad
    ) {
      return { item, ancestors };
    }
  }
  return null;
}

function targetGeometryInPage(
  ref: TargetRef,
  drag?: ActiveDrag,
  movedRootIds?: Set<number>,
): { center: { x: number; y: number }; sides: { x: number; y: number }[] } {
  const item = drag?.mode === "resize" && ref.item.id === drag.startItem.id ? drag.current : ref.item;
  const rot =
    drag?.mode === "rotate" && ref.item.id === drag.startItem.id ? drag.rotationTenths : (item.rotation ?? 0);
  const cx = item.x + item.w / 2;
  const cy = item.y + item.h / 2;
  const rotateId = drag?.mode === "rotate" ? drag.startItem.id : undefined;
  const rotateTenths = drag?.mode === "rotate" ? drag.rotationTenths : undefined;

  let sides = [
    turnPoint(cx, item.y, cx, cy, rot),
    turnPoint(item.x + item.w, cy, cx, cy, rot),
    turnPoint(cx, item.y + item.h, cx, cy, rot),
    turnPoint(item.x, cy, cx, cy, rot),
  ].map((pt) => toPage(pt, ref.ancestors, rotateId, rotateTenths));
  let center = toPage({ x: cx, y: cy }, ref.ancestors, rotateId, rotateTenths);

  if (
    drag?.mode === "move" &&
    movedRootIds &&
    (movedRootIds.has(item.id) || ref.ancestors.some((a) => movedRootIds.has(a.id)))
  ) {
    center = { x: center.x + drag.moveDx, y: center.y + drag.moveDy };
    sides = sides.map((pt) => ({ x: pt.x + drag.moveDx, y: pt.y + drag.moveDy }));
  }
  return { center, sides };
}

function nearestPoint(points: { x: number; y: number }[], toward: { x: number; y: number }): { x: number; y: number } {
  let best = points[0];
  let bestD2 = Infinity;
  for (const pt of points) {
    const dx = pt.x - toward.x;
    const dy = pt.y - toward.y;
    const d2 = dx * dx + dy * dy;
    if (d2 < bestD2) {
      bestD2 = d2;
      best = pt;
    }
  }
  return best;
}

function nearestSideMidpoint(
  target: Item,
  ancestors: AncestorGroup[],
  towardX: number,
  towardY: number,
): { x: number; y: number } {
  const { sides } = targetGeometryInPage({ item: target, ancestors });
  const best = nearestPoint(sides, { x: towardX, y: towardY });
  return { x: Math.round(best.x), y: Math.round(best.y) };
}

function collectSubtreeIds(item: Item, out: Set<number>): void {
  out.add(item.id);
  if (item.kind === "group") {
    for (const child of item.children) collectSubtreeIds(child, out);
  }
}

/**
 * Precomputes attached lines that need live preview updates during a drag, resize, or rotate.
 * Returns null immediately when no attached line is affected, keeping drag frames zero-cost
 * for designs without connectors.
 */
function buildConnectorPreview(svg: SVGSVGElement, pageItems: Item[], movingItems: Item[]): ConnectorPreview | null {
  const attachedLines: { line: Extract<Item, { kind: "line" }>; ancestors: AncestorGroup[] }[] = [];
  const targets = new Map<number, TargetRef>();

  const walk = (items: Item[], ancestors: AncestorGroup[]): void => {
    for (const item of items) {
      if (item.hidden) continue;
      if (item.kind === "line") {
        if (item.from !== undefined || item.to !== undefined) {
          attachedLines.push({ line: item, ancestors });
        }
      } else {
        targets.set(item.id, { item, ancestors });
        if (item.kind === "group") {
          const next = [
            ...ancestors,
            { id: item.id, cx: item.x + item.w / 2, cy: item.y + item.h / 2, rot: item.rotation ?? 0 },
          ];
          walk(item.children, next);
        }
      }
    }
  };
  walk(pageItems, []);
  if (attachedLines.length === 0) return null;

  const movedRootIds = new Set<number>(movingItems.map((i) => i.id));
  const affectedIds = new Set<number>();
  for (const item of movingItems) collectSubtreeIds(item, affectedIds);

  const entries: AttachedLinePreview[] = [];
  for (const { line, ancestors } of attachedLines) {
    const fromHit = line.from !== undefined && affectedIds.has(line.from);
    const toHit = line.to !== undefined && affectedIds.has(line.to);
    const lineMoves = movedRootIds.has(line.id) || ancestors.some((a) => movedRootIds.has(a.id));
    if (!fromHit && !toHit && !lineMoves) continue;
    // If the line moves together with every target it is attached to, its SVG transform already keeps it aligned.
    if (lineMoves && (line.from === undefined || fromHit) && (line.to === undefined || toHit)) continue;
    const g = svg.querySelector<SVGGElement>(`g[data-item-id="${line.id}"]`);
    if (!g) continue;
    const raw = lineEndpoints(line);
    const cx = line.x + line.w / 2;
    const cy = line.y + line.h / 2;
    const rot = line.rotation ?? 0;
    const curStartPage = toPage(turnPoint(raw.x1, raw.y1, cx, cy, rot), ancestors);
    const curEndPage = toPage(turnPoint(raw.x2, raw.y2, cx, cy, rot), ancestors);
    entries.push({
      line,
      g,
      ancestors,
      fromTarget: line.from !== undefined ? (targets.get(line.from) ?? null) : null,
      toTarget: line.to !== undefined ? (targets.get(line.to) ?? null) : null,
      curStartPage,
      curEndPage,
    });
  }
  if (entries.length === 0) return null;
  return { entries, movedRootIds, palette: resolveAllColours() };
}

function updateAttachedConnectors(drag: ActiveDrag): void {
  const preview = drag.connectors;
  if (!preview) return;
  const rotateId = drag.mode === "rotate" ? drag.startItem.id : undefined;
  const rotateTenths = drag.mode === "rotate" ? drag.rotationTenths : undefined;

  for (const entry of preview.entries) {
    const a = entry.fromTarget ? targetGeometryInPage(entry.fromTarget, drag, preview.movedRootIds) : null;
    const b = entry.toTarget ? targetGeometryInPage(entry.toTarget, drag, preview.movedRootIds) : null;
    let startPage: { x: number; y: number };
    let endPage: { x: number; y: number };
    if (a && b) {
      startPage = nearestPoint(a.sides, b.center);
      endPage = nearestPoint(b.sides, a.center);
    } else if (a) {
      startPage = nearestPoint(a.sides, entry.curEndPage);
      endPage = entry.curEndPage;
    } else if (b) {
      startPage = entry.curStartPage;
      endPage = nearestPoint(b.sides, entry.curStartPage);
    } else {
      continue;
    }

    let startLocal = startPage;
    let endLocal = endPage;
    if (drag.mode === "move" && entry.ancestors.some((anc) => preview.movedRootIds.has(anc.id))) {
      startLocal = { x: startLocal.x - drag.moveDx, y: startLocal.y - drag.moveDy };
      endLocal = { x: endLocal.x - drag.moveDx, y: endLocal.y - drag.moveDy };
    }
    startLocal = fromPage(startLocal, entry.ancestors, rotateId, rotateTenths);
    endLocal = fromPage(endLocal, entry.ancestors, rotateId, rotateTenths);
    updateConnectorLinePreview(
      entry.g,
      entry.line,
      Math.round(startLocal.x),
      Math.round(startLocal.y),
      Math.round(endLocal.x),
      Math.round(endLocal.y),
      preview.palette,
    );
  }
}

function lineBoxFromEndpoints(
  x1: number,
  y1: number,
  x2: number,
  y2: number,
): { x: number; y: number; w: number; h: number; flip: boolean; reverse: boolean } {
  const sx = clamp(x1, MIN_POS, MAX_POS);
  const sy = clamp(y1, MIN_POS, MAX_POS);
  const ex = clamp(x2, MIN_POS, MAX_POS);
  const ey = clamp(y2, MIN_POS, MAX_POS);
  let x = Math.min(sx, ex);
  const y = Math.min(sy, ey);
  let w = Math.min(MAX_SIZE, Math.abs(ex - sx));
  const h = Math.min(MAX_SIZE, Math.abs(ey - sy));
  if (w === 0 && h === 0) {
    if (x >= MAX_POS) x = MAX_POS - 1;
    w = 1;
    return { x, y, w, h, flip: false, reverse: false };
  }
  if (sx <= ex) {
    return { x, y, w, h, flip: sy > ey, reverse: false };
  }
  return { x, y, w, h, flip: sy < ey, reverse: true };
}

interface ActiveDrag {
  mode: "move" | "resize" | "rotate" | "line-end";
  handle: string;
  pointerId: number;
  startX: number;
  startY: number;
  startItem: Item;
  movingItems: Item[];
  current: Item;
  moveDx: number;
  moveDy: number;
  rotationTenths: number;
  guides: SnapGuides;
  moved: boolean;
  shiftToggle: boolean;
  lineFixed?: { x: number; y: number };
  lineMoved?: { x: number; y: number };
  lineAncestors?: AncestorGroup[];
  hoverTarget?: LineHitTarget | null;
  connectors?: ConnectorPreview | null;
}

/** Wires mouse selection, dragging, resizing with snap guides, rotation, and item focus on the SVG stage. */
export function attachCanvasInteraction(stage: HTMLElement, open: OpenDesign): void {
  let drag: ActiveDrag | null = null;
  let rafId = 0;
  let pendingClient: { x: number; y: number; shiftKey: boolean } | null = null;
  const pageW = open.state.width;
  const pageH = open.state.height;

  const cancelFrame = (): void => {
    if (rafId) {
      cancelAnimationFrame(rafId);
      rafId = 0;
    }
    pendingClient = null;
  };

  const applyPendingFrame = (): void => {
    rafId = 0;
    if (!drag || !pendingClient) return;
    const svg = stage.querySelector<SVGSVGElement>("svg");
    if (!svg) return;
    const pt = clientToSvgUnits(svg, pendingClient.x, pendingClient.y, pageW, pageH);
    const shiftKey = pendingClient.shiftKey;
    pendingClient = null;
    const dx = pt.x - drag.startX;
    const dy = pt.y - drag.startY;
    if (!drag.moved && Math.abs(dx) < 6 && Math.abs(dy) < 6) return;
    drag.moved = true;

    if (drag.mode === "line-end") {
      if (drag.startItem.kind === "line" && drag.lineFixed) {
        const otherId = drag.handle === "from" ? drag.startItem.to : drag.startItem.from;
        const exclude = new Set<number>([drag.startItem.id]);
        if (otherId !== undefined) exclude.add(otherId);
        const targets = effectiveItems(open).map((v) => v.item);
        const hit = hitTargetForLine(targets, pt.x, pt.y, exclude);
        drag.hoverTarget = hit;
        const movedPt = hit
          ? nearestSideMidpoint(hit.item, hit.ancestors, drag.lineFixed.x, drag.lineFixed.y)
          : { x: clamp(pt.x, MIN_POS, MAX_POS), y: clamp(pt.y, MIN_POS, MAX_POS) };
        drag.lineMoved = movedPt;
        const startPage = drag.handle === "from" ? movedPt : drag.lineFixed;
        const endPage = drag.handle === "from" ? drag.lineFixed : movedPt;
        const lineAnc = drag.lineAncestors ?? [];
        const startLocal = fromPage(startPage, lineAnc);
        const endLocal = fromPage(endPage, lineAnc);
        updateLineEndPreview(
          svg,
          drag.startItem,
          Math.round(startLocal.x),
          Math.round(startLocal.y),
          Math.round(endLocal.x),
          Math.round(endLocal.y),
          hit ? hit.item : null,
          hit ? ancestorsTransform(hit.ancestors) : "",
        );
      }
      return;
    }

    if (drag.mode === "rotate") {
      const cx = drag.startItem.x + drag.startItem.w / 2;
      const cy = drag.startItem.y + drag.startItem.h / 2;
      let deg = (Math.atan2(pt.y - cy, pt.x - cx) * 180) / Math.PI + 90;
      if (shiftKey) deg = Math.round(deg / 15) * 15;
      const tenths = ((Math.round(deg * 10) % 3600) + 3600) % 3600;
      drag.rotationTenths = tenths;
      updateRotatePreview(svg, drag.startItem, tenths);
      if (drag.connectors) updateAttachedConnectors(drag);
      return;
    }

    if (drag.mode === "move") {
      if (drag.movingItems.length > 1) {
        drag.moveDx = Math.round(dx);
        drag.moveDy = Math.round(dy);
        updateMultiMovePreview(svg, drag.movingItems, drag.moveDx, drag.moveDy);
        if (drag.connectors) updateAttachedConnectors(drag);
        return;
      }
      const sx = snapAxisMove(drag.startItem.x + dx, drag.startItem.w, pageW);
      const sy = snapAxisMove(drag.startItem.y + dy, drag.startItem.h, pageH);
      drag.current = clampGeometry(drag.startItem, sx.pos, sy.pos, drag.startItem.w, drag.startItem.h);
      drag.moveDx = drag.current.x - drag.startItem.x;
      drag.moveDy = drag.current.y - drag.startItem.y;
      drag.guides = { x: sx.guide, y: sy.guide };
    } else {
      const res = applyResize(drag.startItem, drag.handle, dx, dy, pageW, pageH);
      drag.current = res.item;
      drag.guides = res.guides;
    }
    updateDragPreview(svg, drag.startItem, drag.current, drag.mode, pageW, pageH);
    if (drag.connectors) updateAttachedConnectors(drag);
    drawGuides(svg, drag.guides, pageW, pageH);
  };

  stage.addEventListener("pointerdown", (ev) => {
    if (ev.button !== 0 || open.tool !== "select") return;
    const target = ev.target instanceof Element ? ev.target : null;
    const svg = stage.querySelector<SVGSVGElement>("svg");
    if (!target || !svg) return;

    const lineEndEl = target.closest<SVGElement>("[data-line-end]");
    if (lineEndEl) {
      const item = currentItem(open);
      if (!item || item.locked || item.kind !== "line") return;
      ev.preventDefault();
      const end = lineEndEl.dataset.lineEnd === "from" ? "from" : "to";
      const pageItems = effectiveItems(open).map((v) => v.item);
      const lineAncestors = findItemAncestors(pageItems, item.id) ?? [];
      const raw = lineEndpoints(item);
      const cx = item.x + item.w / 2;
      const cy = item.y + item.h / 2;
      const pStart = toPage(turnPoint(raw.x1, raw.y1, cx, cy, item.rotation ?? 0), lineAncestors);
      const pEnd = toPage(turnPoint(raw.x2, raw.y2, cx, cy, item.rotation ?? 0), lineAncestors);
      const pt = clientToSvgUnits(svg, ev.clientX, ev.clientY, pageW, pageH);
      drag = {
        mode: "line-end",
        handle: end,
        pointerId: ev.pointerId,
        startX: pt.x,
        startY: pt.y,
        startItem: copyValue(item),
        movingItems: [copyValue(item)],
        current: copyValue(item),
        moveDx: 0,
        moveDy: 0,
        rotationTenths: 0,
        guides: { x: null, y: null },
        moved: false,
        shiftToggle: false,
        lineFixed: end === "from" ? pEnd : pStart,
        lineMoved: end === "from" ? pStart : pEnd,
        lineAncestors,
        hoverTarget: null,
      };
      stage.setPointerCapture(ev.pointerId);
      return;
    }

    const rotEl = target.closest<SVGElement>("[data-rotate-handle]");
    if (rotEl) {
      const item = currentItem(open);
      if (!item || item.locked) return;
      ev.preventDefault();
      const pt = clientToSvgUnits(svg, ev.clientX, ev.clientY, pageW, pageH);
      const pageItems = effectiveItems(open).map((v) => v.item);
      drag = {
        mode: "rotate",
        handle: "rot",
        pointerId: ev.pointerId,
        startX: pt.x,
        startY: pt.y,
        startItem: copyValue(item),
        movingItems: [copyValue(item)],
        current: copyValue(item),
        moveDx: 0,
        moveDy: 0,
        rotationTenths: item.rotation ?? 0,
        guides: { x: null, y: null },
        moved: false,
        shiftToggle: false,
        connectors: buildConnectorPreview(svg, pageItems, [item]),
      };
      stage.setPointerCapture(ev.pointerId);
      return;
    }

    const handleEl = target.closest<SVGElement>("[data-handle]");
    if (handleEl) {
      const item = currentItem(open);
      if (!item || item.locked || item.kind === "group") return;
      ev.preventDefault();
      const pt = clientToSvgUnits(svg, ev.clientX, ev.clientY, pageW, pageH);
      const pageItems = effectiveItems(open).map((v) => v.item);
      drag = {
        mode: "resize",
        handle: handleEl.dataset.handle ?? "se",
        pointerId: ev.pointerId,
        startX: pt.x,
        startY: pt.y,
        startItem: copyValue(item),
        movingItems: [copyValue(item)],
        current: copyValue(item),
        moveDx: 0,
        moveDy: 0,
        rotationTenths: item.rotation ?? 0,
        guides: { x: null, y: null },
        moved: false,
        shiftToggle: false,
        connectors: buildConnectorPreview(svg, pageItems, [item]),
      };
      stage.setPointerCapture(ev.pointerId);
      return;
    }

    // Find top-level item element so clicking inside a group selects the group.
    let itemEl = target.closest<SVGElement>("[data-item-id]");
    while (itemEl?.parentElement) {
      const outer = itemEl.parentElement.closest<SVGElement>("[data-item-id]");
      if (!outer) break;
      itemEl = outer;
    }
    if (!itemEl) {
      if (!ev.shiftKey) selectItem(null);
      return;
    }
    const id = Number(itemEl.dataset.itemId);
    const found = effectiveItems(open).find((v) => v.item.id === id)?.item;
    if (!found) return;

    ev.preventDefault();
    ui.focusKey = `item-${id}`;
    if (ev.shiftKey) {
      toggleSelectItem(id);
      return;
    }
    if (found.locked) {
      selectItem(found.id, itemAccessibleLabel(found));
      return;
    }
    const alreadyMulti = open.selectedIds.length > 1 && open.selectedIds.includes(id);
    const movingItems = alreadyMulti
      ? selectedItems(open)
          .filter((i) => !i.locked)
          .map((i) => copyValue(i))
      : [copyValue(found)];
    const pt = clientToSvgUnits(svg, ev.clientX, ev.clientY, pageW, pageH);
    const pageItems = effectiveItems(open).map((v) => v.item);
    drag = {
      mode: "move",
      handle: "",
      pointerId: ev.pointerId,
      startX: pt.x,
      startY: pt.y,
      startItem: copyValue(found),
      movingItems,
      current: copyValue(found),
      moveDx: 0,
      moveDy: 0,
      rotationTenths: found.rotation ?? 0,
      guides: { x: null, y: null },
      moved: false,
      shiftToggle: false,
      connectors: buildConnectorPreview(svg, pageItems, movingItems),
    };
    stage.setPointerCapture(ev.pointerId);
  });

  stage.addEventListener("pointermove", (ev) => {
    if (!drag || ev.pointerId !== drag.pointerId) return;
    pendingClient = { x: ev.clientX, y: ev.clientY, shiftKey: ev.shiftKey };
    if (!rafId) {
      rafId = requestAnimationFrame(applyPendingFrame);
    }
  });

  const finishDrag = (ev: PointerEvent): void => {
    if (!drag || ev.pointerId !== drag.pointerId) return;
    if (pendingClient) applyPendingFrame();
    cancelFrame();
    const active = drag;
    drag = null;
    if (stage.hasPointerCapture(ev.pointerId)) {
      stage.releasePointerCapture(ev.pointerId);
    }
    if (active.moved) {
      if (active.mode === "line-end" && active.startItem.kind === "line" && active.lineFixed && active.lineMoved) {
        const startPage = active.handle === "from" ? active.lineMoved : active.lineFixed;
        const endPage = active.handle === "from" ? active.lineFixed : active.lineMoved;
        const lineAnc = active.lineAncestors ?? [];
        const startLocal = fromPage(startPage, lineAnc);
        const endLocal = fromPage(endPage, lineAnc);
        const box = lineBoxFromEndpoints(startLocal.x, startLocal.y, endLocal.x, endLocal.y);
        const nextTarget = active.hoverTarget ? active.hoverTarget.item.id : undefined;
        const endKey = active.handle === "from" ? "from" : "to";
        open.selectedIds = [active.startItem.id];
        open.selectedId = active.startItem.id;
        void changeItem(
          active.startItem.id,
          (now) => {
            if (now.kind !== "line") return now;
            const updated: Extract<Item, { kind: "line" }> = {
              ...now,
              ...box,
              rotation: 0,
            };
            if (endKey === "from") updated.from = nextTarget;
            else updated.to = nextTarget;
            return updated;
          },
          t("posters.live.attached"),
        );
      } else if (active.mode === "rotate") {
        void setItemProps([active.startItem.id], { rotation: active.rotationTenths }, t("posters.live.rotated"));
      } else if (active.mode === "move") {
        const ids = active.movingItems.map((i) => i.id);
        if (ids.length === 1) {
          open.selectedIds = ids;
          open.selectedId = ids[0];
        }
        void moveItems(ids, active.moveDx, active.moveDy, t("posters.live.moved"));
      } else {
        open.selectedIds = [active.current.id];
        open.selectedId = active.current.id;
        const end = active.current;
        const msg = t("posters.live.resized");
        const flip = end.kind === "line" ? { flip: end.flip } : {};
        void changeItem(
          end.id,
          (now) => {
            if (now.kind === "path") {
              return {
                ...now,
                x: end.x,
                y: end.y,
                w: end.w,
                h: end.h,
                subpaths: scaleSubpaths(now.subpaths, active.startItem.w, active.startItem.h, end.w, end.h),
              };
            }
            return { ...now, ...flip, x: end.x, y: end.y, w: end.w, h: end.h };
          },
          msg,
        );
      }
    } else {
      selectItem(active.startItem.id, itemAccessibleLabel(active.startItem));
    }
  };

  stage.addEventListener("pointerup", finishDrag);
  stage.addEventListener("pointercancel", finishDrag);

  // Only Tab focus selects: a redraw restoring focus would otherwise shrink a multiple selection to one item.
  stage.addEventListener("focusin", (ev) => {
    if (!tabbing) return;
    const target = ev.target instanceof Element ? ev.target.closest<SVGElement>("[data-item-id]") : null;
    if (!target) return;
    const id = Number(target.dataset.itemId);
    if (!Number.isFinite(id) || open.selectedId === id) return;
    const found = effectiveItems(open).find((v) => v.item.id === id)?.item;
    if (!found) return;
    ui.focusKey = `item-${id}`;
    selectItem(id, itemAccessibleLabel(found));
  });
}

function isTypingTarget(target: EventTarget | null): boolean {
  if (!(target instanceof HTMLElement)) return false;
  const tag = target.tagName;
  if (tag === "INPUT" || tag === "TEXTAREA" || tag === "SELECT") return true;
  return target.isContentEditable;
}

let keyListenerAttached = false;
let tabbing = false;

/** Installs global keyboard controls for Posters: Arrows move, Alt+Arrows resize, Delete removes, Escape deselects. */
export function ensureKeyboardControls(): void {
  if (keyListenerAttached || typeof window === "undefined") return;
  keyListenerAttached = true;

  window.addEventListener("keydown", (ev) => (tabbing = ev.key === "Tab"), true);
  window.addEventListener("pointerdown", () => (tabbing = false), true);

  window.addEventListener("keyup", (ev) => {
    if (ev.key === "Tab") tabbing = false;
    if (ev.code === "Space") {
      setSpacePanning(false);
      document.querySelector(".ps-stage")?.classList.remove("ps-stage-space");
    }
  });

  window.addEventListener("keydown", (ev) => {
    if (state.route !== "posters") return;
    const open = ui.open;
    if (!open || ui.picker || ui.bulk) return;
    if (isTypingTarget(ev.target)) return;

    if (ev.code === "Space" && !ev.ctrlKey && !ev.metaKey && !ev.altKey) {
      if (!(ev.target instanceof HTMLButtonElement)) {
        ev.preventDefault();
        setSpacePanning(true);
        document.querySelector(".ps-stage")?.classList.add("ps-stage-space");
      }
      return;
    }

    if (ev.ctrlKey || ev.metaKey) {
      if (ev.key === "=" || ev.key === "+") {
        ev.preventDefault();
        zoomIn(open);
      } else if (ev.key === "-") {
        ev.preventDefault();
        zoomOut(open);
      } else if (ev.key === "0") {
        ev.preventDefault();
        zoomReset(open);
      } else if (ev.key.toLowerCase() === "a") {
        ev.preventDefault();
        selectAllItems();
      } else if (ev.key.toLowerCase() === "d") {
        if (open.selectedIds.length > 0) {
          ev.preventDefault();
          void copySelected();
        }
      } else if (ev.key.toLowerCase() === "g") {
        ev.preventDefault();
        if (ev.shiftKey) void ungroupSelected();
        else if (open.selectedIds.length >= 2) void groupSelected();
      }
      return;
    }

    if (ev.key === "=" || ev.key === "+") {
      ev.preventDefault();
      zoomIn(open);
      return;
    }
    if (ev.key === "-") {
      ev.preventDefault();
      zoomOut(open);
      return;
    }
    if (ev.key === "0") {
      ev.preventDefault();
      zoomReset(open);
      return;
    }
    if (ev.key === "h" || ev.key === "H") {
      ev.preventDefault();
      open.tool = open.tool === "pan" ? "select" : "pan";
      redraw();
      return;
    }
    if (ev.key === "p" || ev.key === "P") {
      ev.preventDefault();
      clearPenDraft();
      open.editingPathId = null;
      open.tool = open.tool === "pen" ? "select" : "pen";
      redraw();
      return;
    }
    if (ev.key === "Enter" && open.tool === "pen" && hasPenDraft()) {
      ev.preventDefault();
      finishPenDrawing(open, false);
      return;
    }

    const chosen = selectedItems(open);
    const item = chosen.length === 1 ? chosen[0] : null;
    if (ev.key === "Escape") {
      if (open.croppingId !== null) {
        ev.preventDefault();
        setCropping(false);
        return;
      }
      if (open.tool === "pen") {
        ev.preventDefault();
        cancelPenDrawing(open);
        return;
      }
      if (open.editingPathId !== null) {
        ev.preventDefault();
        open.editingPathId = null;
        redraw();
        return;
      }
      if (open.tool !== "select") {
        ev.preventDefault();
        open.tool = "select";
        redraw();
        return;
      }
      if (open.selectedIds.length > 0) {
        ev.preventDefault();
        ui.focusKey = null;
        selectItem(null);
      }
      return;
    }

    if (chosen.length === 0 || open.tool === "pan") {
      const pan = panStepFromKey(ev.key, ev.shiftKey);
      if (pan) {
        ev.preventDefault();
        panBy(open, pan.dx, pan.dy);
      }
      return;
    }

    if (ev.key === "Delete" || ev.key === "Backspace") {
      ev.preventDefault();
      void removeSelected();
      return;
    }

    if (ev.key === "[" || ev.key === "]") {
      ev.preventDefault();
      const delta = (ev.shiftKey ? 10 : 150) * (ev.key === "[" ? -1 : 1);
      void rotateSelected(delta);
      return;
    }

    if (chosen.length === 1 && !ev.altKey && !ev.shiftKey && open.editingPathId === null) {
      if (ev.key.toLowerCase() === "o" && canOutlineItem(item)) {
        ev.preventDefault();
        void outlineSelected();
        return;
      }
    }

    if (chosen.length >= 2 && !ev.altKey && !ev.shiftKey && open.editingPathId === null) {
      const key = ev.key.toLowerCase();
      if (key === "c" && chosen.length === 2 && !chosen.some((i) => i.kind === "line")) {
        ev.preventDefault();
        void connectSelected();
        return;
      }
      const mode = key === "j" ? "join" : key === "x" ? "cutOut" : key === "o" ? "keepOverlap" : null;
      if (mode) {
        ev.preventDefault();
        void combineSelected(mode);
        return;
      }
    }

    const step = ev.shiftKey ? STEP_FINE : STEP_NORMAL;
    let dx = 0;
    let dy = 0;
    if (ev.key === "ArrowLeft") dx = -step;
    else if (ev.key === "ArrowRight") dx = step;
    else if (ev.key === "ArrowUp") dy = -step;
    else if (ev.key === "ArrowDown") dy = step;
    else return;

    ev.preventDefault();
    if (open.editingPathId !== null && item && item.kind === "path" && item.id === open.editingPathId) {
      nudgeActivePoint(open, dx, dy);
      return;
    }
    if (ev.altKey && item) {
      if (item.locked || item.kind === "group") return;
      const grow = (now: Item): Item => {
        const next = clampGeometry(now, now.x, now.y, now.w + dx, now.h + dy);
        if (now.kind === "path") {
          return { ...next, subpaths: scaleSubpaths(now.subpaths, now.w, now.h, next.w, next.h) } as Item;
        }
        return next;
      };
      void changeItem(item.id, grow, t("posters.live.resized"));
    } else {
      const unlockedIds = chosen.filter((i) => !i.locked).map((i) => i.id);
      if (unlockedIds.length > 0) void moveItems(unlockedIds, dx, dy, t("posters.live.moved"));
    }
  });
}
