// Pen tool for drawing paths and point editor for moving/curving points on existing paths.
import { svgEl } from "../../charts/svg.js";
import { button, el } from "../../dom.js";
import { t } from "../../i18n.js";
import { mark } from "./panel.js";
import {
  addItemDirect,
  changeItem,
  copyValue,
  currentItem,
  redraw,
  type OpenDesign,
} from "./store.js";
import type { Item, Segment, Subpath } from "./types.js";

type PathItem = Extract<Item, { kind: "path" }>;

interface PenNode {
  /** Page coordinates in hundredths of a millimetre. */
  x: number;
  y: number;
  inX: number | null;
  inY: number | null;
  outX: number | null;
  outY: number | null;
}

interface PenDraft {
  nodes: PenNode[];
  cursor: [number, number] | null;
}

let penDraft: PenDraft | null = null;
/** Currently selected anchor index in subpath 0 during point editing (0 = start, 1..n = segment end). */
let activePointIdx = 0;

export function hasPenDraft(): boolean {
  return penDraft !== null && penDraft.nodes.length > 0;
}

export function clearPenDraft(): void {
  penDraft = null;
}

export function activeEditPoint(): number {
  return activePointIdx;
}

export function setActiveEditPoint(idx: number): void {
  activePointIdx = Math.max(0, idx);
}

function clientToSvg(svg: SVGSVGElement, clientX: number, clientY: number, pageW: number, pageH: number): [number, number] {
  const rect = svg.getBoundingClientRect();
  const sx = rect.width > 0 ? pageW / rect.width : 1;
  const sy = rect.height > 0 ? pageH / rect.height : 1;
  return [(clientX - rect.left) * sx, (clientY - rect.top) * sy];
}

function buildSubpathFromNodes(nodes: PenNode[], closed: boolean): Subpath {
  const start: [number, number] = [nodes[0].x, nodes[0].y];
  const segments: Segment[] = [];
  for (let i = 1; i < nodes.length; i++) {
    const prev = nodes[i - 1];
    const curr = nodes[i];
    const hasCurve = prev.outX !== null || curr.inX !== null;
    if (hasCurve) {
      const c1x = prev.outX ?? prev.x;
      const c1y = prev.outY ?? prev.y;
      const c2x = curr.inX ?? curr.x;
      const c2y = curr.inY ?? curr.y;
      segments.push([c1x, c1y, c2x, c2y, curr.x, curr.y]);
    } else {
      segments.push([curr.x, curr.y]);
    }
  }
  return { closed, start, segments };
}

function subpathToD(originX: number, originY: number, subpaths: Subpath[]): string {
  const pt = (x: number, y: number): string => `${originX + x / 10} ${originY + y / 10}`;
  const parts: string[] = [];
  for (const sub of subpaths) {
    parts.push(`M${pt(sub.start[0], sub.start[1])}`);
    for (const seg of sub.segments) {
      parts.push(
        seg.length === 2
          ? `L${pt(seg[0], seg[1])}`
          : `C${pt(seg[0], seg[1])} ${pt(seg[2], seg[3])} ${pt(seg[4], seg[5])}`,
      );
    }
    if (sub.closed) parts.push("Z");
  }
  return parts.join(" ");
}

function renderPenOverlay(svg: SVGSVGElement, pageW: number, pageH: number): void {
  svg.querySelector("[data-pen-overlay]")?.remove();
  if (!penDraft || penDraft.nodes.length === 0) return;

  const g = svgEl("g", { class: "ps-pen-overlay", "data-pen-overlay": "1" });
  const r = Math.max(16, Math.round(Math.max(pageW, pageH) * 0.009));

  const nodes = penDraft.nodes;
  if (nodes.length >= 2) {
    const sub = buildSubpathFromNodes(nodes, false);
    g.appendChild(svgEl("path", { d: subpathToD(0, 0, [sub]), fill: "none", class: "ps-pen-preview" }));
  }

  // Rubber-band line to cursor.
  const last = nodes[nodes.length - 1];
  if (penDraft.cursor) {
    g.appendChild(
      svgEl("line", {
        x1: last.x / 10,
        y1: last.y / 10,
        x2: penDraft.cursor[0],
        y2: penDraft.cursor[1],
        class: "ps-pen-rubber",
      }),
    );
  }

  for (let i = 0; i < nodes.length; i++) {
    const n = nodes[i];
    if (n.inX !== null && n.inY !== null) {
      g.appendChild(svgEl("line", { x1: n.x / 10, y1: n.y / 10, x2: n.inX / 10, y2: n.inY / 10, class: "ps-pt-arm" }));
      g.appendChild(svgEl("circle", { cx: n.inX / 10, cy: n.inY / 10, r: Math.round(r * 0.7), class: "ps-pt-ctrl" }));
    }
    if (n.outX !== null && n.outY !== null) {
      g.appendChild(svgEl("line", { x1: n.x / 10, y1: n.y / 10, x2: n.outX / 10, y2: n.outY / 10, class: "ps-pt-arm" }));
      g.appendChild(svgEl("circle", { cx: n.outX / 10, cy: n.outY / 10, r: Math.round(r * 0.7), class: "ps-pt-ctrl" }));
    }
    g.appendChild(
      svgEl("circle", {
        cx: n.x / 10,
        cy: n.y / 10,
        r: i === 0 ? Math.round(r * 1.15) : r,
        class: i === 0 ? "ps-pt-anchor ps-pt-start" : "ps-pt-anchor",
      }),
    );
  }

  svg.appendChild(g);
}

export function finishPenDrawing(open: OpenDesign, closed = false): void {
  const draft = penDraft;
  penDraft = null;
  if (!draft || draft.nodes.length < 2) {
    open.tool = "select";
    redraw();
    return;
  }
  const sub = buildSubpathFromNodes(draft.nodes, closed);
  const pathItem: PathItem = {
    id: 0,
    kind: "path",
    x: 0,
    y: 0,
    w: 100,
    h: 100,
    fill: closed ? "greenLight" : null,
    stroke: "greenDark",
    strokeWidth: 16,
    cap: "round",
    join: "round",
    fillRule: "nonzero",
    subpaths: [sub],
  };
  open.tool = "select";
  void addItemDirect(pathItem);
}

export function cancelPenDrawing(open: OpenDesign): void {
  penDraft = null;
  open.tool = "select";
  redraw();
}

/** The path with this id, in or out of groups. Points inside a turned group cannot be edited yet. */
export function editablePath(items: Item[], id: number): PathItem | null {
  for (const item of items) {
    if (item.id === id) return item.kind === "path" ? item : null;
    if (item.kind !== "group" || item.rotation) continue;
    const inner = editablePath(item.children, id);
    if (inner) return inner;
  }
  return null;
}

/** Where a page point falls on the item before it is turned about the middle of its box. */
function unturn(item: PathItem, x: number, y: number): [number, number] {
  const angle = (-(item.rotation ?? 0) / 10) * (Math.PI / 180);
  const cx = item.x + item.w / 2;
  const cy = item.y + item.h / 2;
  const dx = x - cx;
  const dy = y - cy;
  return [cx + dx * Math.cos(angle) - dy * Math.sin(angle), cy + dx * Math.sin(angle) + dy * Math.cos(angle)];
}

/** Above this many anchors, only the selected anchor shows its handles. Every anchor stays selectable. */
const FULL_HANDLES_MAX = 200;

interface SegHandles {
  arm1: SVGElement;
  arm2: SVGElement;
  c1: SVGElement;
  c2: SVGElement;
}

/** The overlay elements of the path being edited, kept so a drag can move them in place. */
let overlayRefs: { g: SVGElement; id: number; anchors: SVGElement[]; handles: Map<number, SegHandles>; r: number } | null =
  null;

function segmentStart(sub: Subpath, segIdx: number): [number, number] {
  if (segIdx === 0) return [sub.start[0], sub.start[1]];
  const p = sub.segments[segIdx - 1];
  return p.length === 2 ? [p[0], p[1]] : [p[4], p[5]];
}

function setAttrs(node: Element, attrs: Record<string, number>): void {
  for (const key of Object.keys(attrs)) node.setAttribute(key, String(attrs[key]));
}

function placeAnchor(node: Element, item: PathItem, ax: number, ay: number, r: number): void {
  setAttrs(node, { x: item.x + ax / 10 - r, y: item.y + ay / 10 - r });
}

function placeHandles(h: SegHandles, item: PathItem, prev: [number, number], seg: Segment): void {
  if (seg.length !== 6) return;
  const toX = (v: number): number => item.x + v / 10;
  const toY = (v: number): number => item.y + v / 10;
  setAttrs(h.arm1, { x1: toX(prev[0]), y1: toY(prev[1]), x2: toX(seg[0]), y2: toY(seg[1]) });
  setAttrs(h.arm2, { x1: toX(seg[4]), y1: toY(seg[5]), x2: toX(seg[2]), y2: toY(seg[3]) });
  setAttrs(h.c1, { cx: toX(seg[0]), cy: toY(seg[1]) });
  setAttrs(h.c2, { cx: toX(seg[2]), cy: toY(seg[3]) });
}

/** Draws anchor and Bezier handle overlay for a path being point-edited. */
export function drawPointOverlay(svg: SVGSVGElement, item: PathItem, pageW: number, pageH: number): void {
  svg.querySelector("[data-point-overlay]")?.remove();
  overlayRefs = null;
  const sub = item.subpaths[0];
  if (!sub) return;

  const g = svgEl("g", { class: "ps-point-overlay", "data-point-overlay": String(item.id) });
  if (item.rotation) {
    g.setAttribute("transform", `rotate(${item.rotation / 10} ${item.x + item.w / 2} ${item.y + item.h / 2})`);
  }
  const r = Math.max(18, Math.round(Math.max(pageW, pageH) * 0.01));
  const many = sub.segments.length + 1 > FULL_HANDLES_MAX;
  const handles = new Map<number, SegHandles>();

  // Draw cubic handles first so anchors sit on top. With thousands of points, only the
  // two segments that meet at the selected anchor get handles.
  sub.segments.forEach((seg, segIdx) => {
    if (seg.length !== 6) return;
    if (many && segIdx !== activePointIdx - 1 && segIdx !== activePointIdx) return;
    const cr = Math.round(r * 0.8);
    const h: SegHandles = {
      arm1: svgEl("line", { class: "ps-pt-arm" }),
      arm2: svgEl("line", { class: "ps-pt-arm" }),
      c1: svgEl("circle", { r: cr, "data-pt-kind": "c1", "data-pt-idx": String(segIdx), class: "ps-pt-ctrl" }),
      c2: svgEl("circle", { r: cr, "data-pt-kind": "c2", "data-pt-idx": String(segIdx), class: "ps-pt-ctrl" }),
    };
    placeHandles(h, item, segmentStart(sub, segIdx), seg);
    g.append(h.arm1, h.arm2, h.c1, h.c2);
    handles.set(segIdx, h);
  });

  // Draw start anchor (index 0) and segment endpoint anchors (1..n).
  const anchors: SVGElement[] = [];
  const addAnchor = (idx: number, ax: number, ay: number): void => {
    const node = svgEl("rect", {
      width: r * 2,
      height: r * 2,
      rx: Math.round(r * 0.3),
      "data-pt-kind": "anchor",
      "data-pt-idx": String(idx),
      class: idx === activePointIdx ? "ps-pt-anchor ps-pt-on" : "ps-pt-anchor",
    });
    placeAnchor(node, item, ax, ay, r);
    anchors.push(node);
    g.appendChild(node);
  };
  addAnchor(0, sub.start[0], sub.start[1]);
  sub.segments.forEach((seg, i) => {
    addAnchor(i + 1, seg.length === 2 ? seg[0] : seg[4], seg.length === 2 ? seg[1] : seg[5]);
  });

  svg.appendChild(g);
  overlayRefs = { g, id: item.id, anchors, handles, r };
}

/** Moves the dragged point and the handles next to it in place, without rebuilding the overlay. */
function updatePointOverlay(
  svg: SVGSVGElement,
  item: PathItem,
  pageW: number,
  pageH: number,
  kind: "anchor" | "c1" | "c2",
  idx: number,
): void {
  const refs = overlayRefs;
  const sub = item.subpaths[0];
  if (!refs || !sub || refs.id !== item.id || !refs.g.isConnected) {
    drawPointOverlay(svg, item, pageW, pageH);
    return;
  }
  const refreshSeg = (i: number): void => {
    const h = refs.handles.get(i);
    const seg = sub.segments[i];
    if (h && seg) placeHandles(h, item, segmentStart(sub, i), seg);
  };
  if (kind === "anchor") {
    const seg = idx === 0 ? null : sub.segments[idx - 1];
    const ax = idx === 0 ? sub.start[0] : seg ? (seg.length === 2 ? seg[0] : seg[4]) : 0;
    const ay = idx === 0 ? sub.start[1] : seg ? (seg.length === 2 ? seg[1] : seg[5]) : 0;
    const node = refs.anchors[idx];
    if (node) placeAnchor(node, item, ax, ay, refs.r);
    refreshSeg(idx - 1);
    refreshSeg(idx);
  } else {
    refreshSeg(idx);
  }
}

function mutatePoint(item: PathItem, kind: "anchor" | "c1" | "c2", idx: number, relX: number, relY: number): void {
  const sub = item.subpaths[0];
  if (!sub) return;
  const rx = Math.round(relX);
  const ry = Math.round(relY);
  if (kind === "anchor") {
    if (idx === 0) {
      sub.start = [rx, ry];
    } else {
      const seg = sub.segments[idx - 1];
      if (!seg) return;
      if (seg.length === 2) {
        seg[0] = rx;
        seg[1] = ry;
      } else {
        const dx = rx - seg[4];
        const dy = ry - seg[5];
        seg[2] += dx;
        seg[3] += dy;
        seg[4] = rx;
        seg[5] = ry;
      }
      const next = sub.segments[idx];
      if (next && next.length === 6) {
        // Keep outgoing handle attached cleanly when moving an interior anchor.
      }
    }
  } else if (kind === "c1") {
    const seg = sub.segments[idx];
    if (seg && seg.length === 6) {
      seg[0] = rx;
      seg[1] = ry;
    }
  } else if (kind === "c2") {
    const seg = sub.segments[idx];
    if (seg && seg.length === 6) {
      seg[2] = rx;
      seg[3] = ry;
    }
  }
}

/** Attaches pen drawing and point-editing pointer handlers to the stage. */
export function attachPenInteraction(stage: HTMLElement, open: OpenDesign): void {
  const pageW = open.state.width;
  const pageH = open.state.height;
  let penDragging: { pointerId: number } | null = null;
  let ptDrag: {
    pointerId: number;
    kind: "anchor" | "c1" | "c2";
    idx: number;
    draft: PathItem;
    moved: boolean;
  } | null = null;
  let rafId = 0;
  let pendingClient: { x: number; y: number } | null = null;

  const flushFrame = (): void => {
    rafId = 0;
    const svg = stage.querySelector<SVGSVGElement>("svg");
    if (!svg || !pendingClient) return;
    const [sx, sy] = clientToSvg(svg, pendingClient.x, pendingClient.y, pageW, pageH);
    pendingClient = null;

    if (penDragging && penDraft && penDraft.nodes.length > 0) {
      const last = penDraft.nodes[penDraft.nodes.length - 1];
      const hx = Math.round(sx * 10);
      const hy = Math.round(sy * 10);
      if (Math.hypot(hx - last.x, hy - last.y) > 40) {
        last.outX = hx;
        last.outY = hy;
        last.inX = 2 * last.x - hx;
        last.inY = 2 * last.y - hy;
      }
      renderPenOverlay(svg, pageW, pageH);
      return;
    }

    if (open.tool === "pen" && penDraft && penDraft.nodes.length > 0) {
      penDraft.cursor = [sx, sy];
      renderPenOverlay(svg, pageW, pageH);
      return;
    }

    if (ptDrag) {
      ptDrag.moved = true;
      const [ux, uy] = unturn(ptDrag.draft, sx, sy);
      const relX = (ux - ptDrag.draft.x) * 10;
      const relY = (uy - ptDrag.draft.y) * 10;
      mutatePoint(ptDrag.draft, ptDrag.kind, ptDrag.idx, relX, relY);
      const pathEl = svg.querySelector<SVGPathElement>(`g[data-item-id="${ptDrag.draft.id}"] path`);
      if (pathEl) {
        pathEl.setAttribute("d", subpathToD(ptDrag.draft.x, ptDrag.draft.y, ptDrag.draft.subpaths));
      }
      updatePointOverlay(svg, ptDrag.draft, pageW, pageH, ptDrag.kind, ptDrag.idx);
    }
  };

  stage.addEventListener(
    "pointerdown",
    (ev) => {
      if (ev.button !== 0) return;
      const svg = stage.querySelector<SVGSVGElement>("svg");
      if (!svg) return;

      // Pen tool mode: add points / drag handles.
      if (open.tool === "pen") {
        ev.preventDefault();
        ev.stopImmediatePropagation();
        const [sx, sy] = clientToSvg(svg, ev.clientX, ev.clientY, pageW, pageH);
        const hx = Math.round(sx * 10);
        const hy = Math.round(sy * 10);

        if (!penDraft) penDraft = { nodes: [], cursor: null };
        if (penDraft.nodes.length >= 2) {
          const first = penDraft.nodes[0];
          if (Math.hypot(hx - first.x, hy - first.y) < 180) {
            finishPenDrawing(open, true);
            return;
          }
        }
        penDraft.nodes.push({ x: hx, y: hy, inX: null, inY: null, outX: null, outY: null });
        penDraft.cursor = [sx, sy];
        penDragging = { pointerId: ev.pointerId };
        stage.setPointerCapture(ev.pointerId);
        renderPenOverlay(svg, pageW, pageH);
        return;
      }

      // Point editing mode: grab anchor or handle.
      if (open.editingPathId !== null) {
        const target = ev.target instanceof Element ? ev.target.closest<SVGElement>("[data-pt-kind]") : null;
        if (target) {
          const item = currentItem(open);
          if (!item || item.kind !== "path" || item.id !== open.editingPathId || item.locked) return;
          ev.preventDefault();
          ev.stopImmediatePropagation();
          const kind = target.dataset.ptKind as "anchor" | "c1" | "c2";
          const idx = Number(target.dataset.ptIdx);
          if (kind === "anchor") activePointIdx = idx;
          ptDrag = { pointerId: ev.pointerId, kind, idx, draft: copyValue(item), moved: false };
          stage.setPointerCapture(ev.pointerId);
          drawPointOverlay(svg, ptDrag.draft, pageW, pageH);
        }
      }
    },
    true,
  );

  stage.addEventListener(
    "pointermove",
    (ev) => {
      if (!penDragging && !ptDrag && !(open.tool === "pen" && penDraft)) return;
      if (penDragging || ptDrag) ev.stopImmediatePropagation();
      pendingClient = { x: ev.clientX, y: ev.clientY };
      if (!rafId) rafId = requestAnimationFrame(flushFrame);
    },
    true,
  );

  const finishPointer = (ev: PointerEvent): void => {
    if (penDragging && ev.pointerId === penDragging.pointerId) {
      if (pendingClient) flushFrame();
      penDragging = null;
      if (stage.hasPointerCapture(ev.pointerId)) stage.releasePointerCapture(ev.pointerId);
      return;
    }
    if (ptDrag && ev.pointerId === ptDrag.pointerId) {
      if (pendingClient) flushFrame();
      if (rafId) {
        cancelAnimationFrame(rafId);
        rafId = 0;
      }
      const active = ptDrag;
      ptDrag = null;
      if (stage.hasPointerCapture(ev.pointerId)) stage.releasePointerCapture(ev.pointerId);
      if (active.moved) {
        void changeItem(active.draft.id, () => active.draft, t("posters.live.pointMoved"));
      } else {
        redraw();
      }
    }
  };

  stage.addEventListener("pointerup", finishPointer, true);
  stage.addEventListener("pointercancel", finishPointer, true);

  stage.addEventListener("dblclick", (ev) => {
    if (open.tool === "pen" && penDraft && penDraft.nodes.length >= 2) {
      ev.preventDefault();
      finishPenDrawing(open, false);
      return;
    }
    const target = ev.target instanceof Element ? ev.target.closest<SVGElement>("[data-item-id]") : null;
    if (!target) return;
    const id = Number(target.dataset.itemId);
    const found = editablePath(open.state.items.map((v) => v.item), id);
    if (found && !found.locked) {
      open.editingPathId = found.id;
      activePointIdx = 0;
      redraw();
    }
  });
}

/** Moves the active anchor point by (dx, dy) in tenths of a millimetre via keyboard. */
export function nudgeActivePoint(open: OpenDesign, dxTenths: number, dyTenths: number): void {
  const item = currentItem(open);
  if (!item || item.kind !== "path" || item.id !== open.editingPathId || item.locked) return;
  const sub = item.subpaths[0];
  if (!sub) return;
  const dx = dxTenths * 10;
  const dy = dyTenths * 10;
  const next = copyValue(item);
  const s = next.subpaths[0];
  if (activePointIdx === 0) {
    s.start = [s.start[0] + dx, s.start[1] + dy];
  } else {
    const seg = s.segments[activePointIdx - 1];
    if (!seg) return;
    if (seg.length === 2) {
      seg[0] += dx;
      seg[1] += dy;
    } else {
      seg[2] += dx;
      seg[3] += dy;
      seg[4] += dx;
      seg[5] += dy;
    }
  }
  void changeItem(item.id, () => next, t("posters.live.pointMoved"));
}

function toggleSegmentCurve(item: PathItem, anchorIdx: number): PathItem {
  const next = copyValue(item);
  const sub = next.subpaths[0];
  if (!sub) return next;
  const segIdx = Math.max(0, Math.min(sub.segments.length - 1, anchorIdx === 0 ? 0 : anchorIdx - 1));
  const seg = sub.segments[segIdx];
  if (!seg) return next;
  const prev: [number, number] =
    segIdx === 0
      ? sub.start
      : (() => {
          const p = sub.segments[segIdx - 1];
          return p.length === 2 ? [p[0], p[1]] : [p[4], p[5]];
        })();
  if (seg.length === 2) {
    const dx = seg[0] - prev[0];
    const dy = seg[1] - prev[1];
    sub.segments[segIdx] = [
      Math.round(prev[0] + dx / 3),
      Math.round(prev[1] + dy / 3),
      Math.round(prev[0] + (dx * 2) / 3),
      Math.round(prev[1] + (dy * 2) / 3),
      seg[0],
      seg[1],
    ];
  } else {
    sub.segments[segIdx] = [seg[4], seg[5]];
  }
  return next;
}

function splitSegment(item: PathItem, anchorIdx: number): PathItem {
  const next = copyValue(item);
  const sub = next.subpaths[0];
  if (!sub) return next;
  const segIdx = Math.max(0, Math.min(sub.segments.length - 1, anchorIdx === 0 ? 0 : anchorIdx - 1));
  const seg = sub.segments[segIdx];
  if (!seg) return next;
  const prev: [number, number] =
    segIdx === 0
      ? sub.start
      : (() => {
          const p = sub.segments[segIdx - 1];
          return p.length === 2 ? [p[0], p[1]] : [p[4], p[5]];
        })();
  const end: [number, number] = seg.length === 2 ? [seg[0], seg[1]] : [seg[4], seg[5]];
  const mid: [number, number] = [Math.round((prev[0] + end[0]) / 2), Math.round((prev[1] + end[1]) / 2)];
  sub.segments.splice(segIdx, 1, mid, end);
  activePointIdx = segIdx + 1;
  return next;
}

function deletePoint(item: PathItem, anchorIdx: number): PathItem {
  const next = copyValue(item);
  const sub = next.subpaths[0];
  if (!sub || sub.segments.length <= 1) return next;
  if (anchorIdx === 0) {
    const first = sub.segments.shift()!;
    sub.start = first.length === 2 ? [first[0], first[1]] : [first[4], first[5]];
  } else {
    const segIdx = Math.min(sub.segments.length - 1, anchorIdx - 1);
    sub.segments.splice(segIdx, 1);
    activePointIdx = Math.max(0, activePointIdx - 1);
  }
  return next;
}

/** Renders point-editing controls in the side panel when a path item is selected. */
export function renderPathPointControls(open: OpenDesign, item: PathItem): HTMLElement {
  const wrap = el("div", "ps-field ps-actions-block");
  const editing = open.editingPathId === item.id;
  const sub = item.subpaths[0];
  const pointCount = sub ? sub.segments.length + 1 : 0;

  wrap.appendChild(el("div", "field-label", t("posters.pathPoints")));
  const toggleBtn = mark(
    button(editing ? t("posters.donePoints") : t("posters.editPoints"), editing ? "primary" : "outline", () => {
      open.editingPathId = editing ? null : item.id;
      activePointIdx = 0;
      redraw();
    }),
    "item-edit-pts",
  );
  toggleBtn.disabled = Boolean(item.locked);
  wrap.appendChild(toggleBtn);

  if (editing && sub) {
    if (activePointIdx >= pointCount) activePointIdx = Math.max(0, pointCount - 1);
    const segIdx = Math.max(0, Math.min(sub.segments.length - 1, activePointIdx === 0 ? 0 : activePointIdx - 1));
    const isCurved = (sub.segments[segIdx]?.length ?? 2) === 6;

    const nav = el("div", "btn-row");
    const prevBtn = mark(
      button(t("posters.pointPrev"), "outline", () => {
        activePointIdx = (activePointIdx - 1 + pointCount) % pointCount;
        redraw();
      }),
      "pt-prev",
    );
    const nextBtn = mark(
      button(t("posters.pointNext"), "outline", () => {
        activePointIdx = (activePointIdx + 1) % pointCount;
        redraw();
      }),
      "pt-next",
    );
    nav.append(prevBtn, el("span", "muted", t("posters.pointOf", { current: activePointIdx + 1, total: pointCount })), nextBtn);
    wrap.appendChild(nav);

    const ops = el("div", "btn-row");
    ops.append(
      mark(
        button(isCurved ? t("posters.makeStraight") : t("posters.makeCurved"), "outline", () => {
          void changeItem(item.id, (now) => (now.kind === "path" ? toggleSegmentCurve(now, activePointIdx) : now));
        }),
        "pt-curve",
      ),
      mark(
        button(t("posters.addPoint"), "outline", () => {
          void changeItem(item.id, (now) => (now.kind === "path" ? splitSegment(now, activePointIdx) : now));
        }),
        "pt-add",
      ),
    );
    wrap.appendChild(ops);

    const ops2 = el("div", "btn-row");
    const delBtn = mark(
      button(t("posters.deletePoint"), "outline", () => {
        void changeItem(item.id, (now) => (now.kind === "path" ? deletePoint(now, activePointIdx) : now));
      }),
      "pt-del",
    );
    delBtn.disabled = sub.segments.length <= 1;
    const closeBtn = mark(
      button(sub.closed ? t("posters.openPath") : t("posters.closePath"), "outline", () => {
        void changeItem(item.id, (now) => {
          if (now.kind !== "path") return now;
          const next = copyValue(now);
          if (next.subpaths[0]) next.subpaths[0].closed = !next.subpaths[0].closed;
          return next;
        });
      }),
      "pt-close",
    );
    ops2.append(delBtn, closeBtn);
    wrap.appendChild(ops2);
    wrap.appendChild(el("p", "muted ps-hint", t("posters.pointHint")));
  }

  return wrap;
}

/** Renders the small pen-tool bar shown above the canvas while drawing a shape. */
export function renderPenBar(open: OpenDesign): HTMLElement | null {
  if (open.tool !== "pen") return null;
  const bar = el("div", "note note-green row-between ps-pen-bar");
  bar.appendChild(el("span", "", t("posters.penHint")));
  const actions = el("div", "btn-row");
  actions.append(
    mark(button(t("posters.penFinish"), "primary", () => finishPenDrawing(open, false)), "pen-done"),
    mark(button(t("posters.penClose"), "outline", () => finishPenDrawing(open, true)), "pen-close"),
    mark(button(t("posters.cancel"), "ghost", () => cancelPenDrawing(open)), "pen-cancel"),
  );
  bar.appendChild(actions);
  return bar;
}
