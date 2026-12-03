// Zoom and pan state helpers, canvas wheel/pan handlers, and zoom toolbar controls.
import { button, el } from "../../dom.js";
import { t } from "../../i18n.js";
import { mark } from "./panel.js";
import { redraw, ui, type OpenDesign } from "./store.js";

export const MIN_ZOOM = 0.25;
export const MAX_ZOOM = 8;
const ZOOM_STEP = 1.25;
const PAN_KEY_STEP = 60;
const PAN_KEY_FINE = 15;

let spaceHeld = false;

export function isSpacePanning(): boolean {
  return spaceHeld;
}

export function setSpacePanning(held: boolean): void {
  spaceHeld = held;
}

export function clampZoom(z: number): number {
  return Math.max(MIN_ZOOM, Math.min(MAX_ZOOM, Math.round(z * 100) / 100));
}

export function applyViewportTransform(svg: SVGSVGElement, open: OpenDesign): void {
  if (open.zoom === 1 && open.panX === 0 && open.panY === 0) {
    svg.style.transform = "";
  } else {
    svg.style.transform = `translate(${Math.round(open.panX)}px, ${Math.round(open.panY)}px) scale(${open.zoom})`;
  }
}

export function zoomBy(open: OpenDesign, factor: number): void {
  const next = clampZoom(open.zoom * factor);
  if (next === open.zoom) return;
  open.zoom = next;
  ui.live = t("posters.live.zoom", { percent: Math.round(open.zoom * 100) });
  redraw();
}

export function zoomIn(open: OpenDesign): void {
  zoomBy(open, ZOOM_STEP);
}

export function zoomOut(open: OpenDesign): void {
  zoomBy(open, 1 / ZOOM_STEP);
}

export function zoomReset(open: OpenDesign): void {
  open.zoom = 1;
  open.panX = 0;
  open.panY = 0;
  ui.live = t("posters.live.zoomFit");
  redraw();
}

export function panBy(open: OpenDesign, dx: number, dy: number): void {
  open.panX = Math.round(open.panX + dx);
  open.panY = Math.round(open.panY + dy);
  const svg = document.querySelector<SVGSVGElement>(".ps-stage svg");
  if (svg) applyViewportTransform(svg, open);
  else redraw();
}

export function panStepFromKey(key: string, fine: boolean): { dx: number; dy: number } | null {
  const step = fine ? PAN_KEY_FINE : PAN_KEY_STEP;
  if (key === "ArrowLeft") return { dx: step, dy: 0 };
  if (key === "ArrowRight") return { dx: -step, dy: 0 };
  if (key === "ArrowUp") return { dx: 0, dy: step };
  if (key === "ArrowDown") return { dx: 0, dy: -step };
  return null;
}

/** Attaches wheel zoom/pan and middle-click / Space-drag / pan-mode dragging on the stage. */
export function attachViewportInteraction(stage: HTMLElement, open: OpenDesign): void {
  let panDrag: { pointerId: number; startX: number; startY: number; origX: number; origY: number } | null = null;
  let rafId = 0;
  let pending: { x: number; y: number } | null = null;

  const flushPan = (): void => {
    rafId = 0;
    if (!panDrag || !pending) return;
    open.panX = Math.round(panDrag.origX + (pending.x - panDrag.startX));
    open.panY = Math.round(panDrag.origY + (pending.y - panDrag.startY));
    pending = null;
    const svg = stage.querySelector<SVGSVGElement>("svg");
    if (svg) applyViewportTransform(svg, open);
  };

  stage.addEventListener(
    "wheel",
    (ev) => {
      const svg = stage.querySelector<SVGSVGElement>("svg");
      if (!svg) return;
      if (ev.ctrlKey || ev.metaKey) {
        ev.preventDefault();
        const factor = ev.deltaY < 0 ? 1.12 : 1 / 1.12;
        const prev = open.zoom;
        const next = clampZoom(prev * factor);
        if (next === prev) return;
        // Zoom toward the cursor position relative to stage centre.
        const box = stage.getBoundingClientRect();
        const cx = ev.clientX - (box.left + box.width / 2);
        const cy = ev.clientY - (box.top + box.height / 2);
        const ratio = next / prev;
        open.panX = Math.round(cx - (cx - open.panX) * ratio);
        open.panY = Math.round(cy - (cy - open.panY) * ratio);
        open.zoom = next;
        applyViewportTransform(svg, open);
        const readout = document.querySelector<HTMLElement>("[data-zoom-readout]");
        if (readout) readout.textContent = `${Math.round(open.zoom * 100)}%`;
      } else if (open.zoom > 1 || open.panX !== 0 || open.panY !== 0) {
        ev.preventDefault();
        const dx = ev.shiftKey ? -ev.deltaY : -ev.deltaX;
        const dy = ev.shiftKey ? 0 : -ev.deltaY;
        open.panX = Math.round(open.panX + dx);
        open.panY = Math.round(open.panY + dy);
        applyViewportTransform(svg, open);
      }
    },
    { passive: false },
  );

  stage.addEventListener("pointerdown", (ev) => {
    const wantPan = ev.button === 1 || (ev.button === 0 && (spaceHeld || open.tool === "pan"));
    if (!wantPan) return;
    ev.preventDefault();
    ev.stopImmediatePropagation();
    panDrag = {
      pointerId: ev.pointerId,
      startX: ev.clientX,
      startY: ev.clientY,
      origX: open.panX,
      origY: open.panY,
    };
    stage.classList.add("ps-stage-panning");
    stage.setPointerCapture(ev.pointerId);
  }, true);

  stage.addEventListener("pointermove", (ev) => {
    if (!panDrag || ev.pointerId !== panDrag.pointerId) return;
    ev.stopImmediatePropagation();
    pending = { x: ev.clientX, y: ev.clientY };
    if (!rafId) rafId = requestAnimationFrame(flushPan);
  }, true);

  const endPan = (ev: PointerEvent): void => {
    if (!panDrag || ev.pointerId !== panDrag.pointerId) return;
    if (pending) flushPan();
    if (rafId) {
      cancelAnimationFrame(rafId);
      rafId = 0;
    }
    panDrag = null;
    stage.classList.remove("ps-stage-panning");
    if (stage.hasPointerCapture(ev.pointerId)) stage.releasePointerCapture(ev.pointerId);
  };

  stage.addEventListener("pointerup", endPan, true);
  stage.addEventListener("pointercancel", endPan, true);
}

/** Compact zoom and pan controls rendered in the canvas corner. */
export function renderZoomBar(open: OpenDesign): HTMLElement {
  const bar = el("div", "ps-zoom-bar");
  bar.setAttribute("role", "group");
  bar.setAttribute("aria-label", t("posters.zoomControls"));

  const panBtn = mark(
    button(t("posters.panTool"), open.tool === "pan" ? "primary" : "outline", () => {
      open.tool = open.tool === "pan" ? "select" : "pan";
      redraw();
    }),
    "tb-pan",
  );
  panBtn.setAttribute("aria-pressed", String(open.tool === "pan"));

  const outBtn = mark(button("-", "outline", () => zoomOut(open)), "tb-zoom-out");
  outBtn.setAttribute("aria-label", t("posters.zoomOut"));
  outBtn.disabled = open.zoom <= MIN_ZOOM;

  const fitBtn = mark(
    button(`${Math.round(open.zoom * 100)}%`, "ghost", () => zoomReset(open)),
    "tb-zoom-fit",
  );
  fitBtn.dataset.zoomReadout = "1";
  fitBtn.setAttribute("aria-label", t("posters.zoomFit"));
  fitBtn.title = t("posters.zoomFit");

  const inBtn = mark(button("+", "outline", () => zoomIn(open)), "tb-zoom-in");
  inBtn.setAttribute("aria-label", t("posters.zoomIn"));
  inBtn.disabled = open.zoom >= MAX_ZOOM;

  bar.append(panBtn, outBtn, fitBtn, inBtn);
  return bar;
}
