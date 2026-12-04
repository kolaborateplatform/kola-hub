// Dragging and keyboard control of the crop handles of a picture.
import { t } from "../../i18n.js";
import { clientToSvgUnits } from "./drag.js";
import { adjustOf, clampSides, cropSidesFromDrag, withCropSides, type PictureItem } from "./picture-adjust.js";
import { drawCropOverlay, type CropSides } from "./render.js";
import { changeItem, currentItem, setCropping, type OpenDesign } from "./store.js";

/** One arrow press moves an edge by 1% of the picture, and 0.1% with Shift. */
const KEY_STEP = 10;
const KEY_STEP_FINE = 1;
const TENTHS_PER_DEGREE = 10;
const MOVE_THRESHOLD = 3;

interface ActiveCrop {
  pointerId: number;
  handle: string;
  startX: number;
  startY: number;
  start: PictureItem;
  sides: CropSides;
  moved: boolean;
}

function chosenPicture(open: OpenDesign): PictureItem | null {
  if (open.croppingId === null) return null;
  const item = currentItem(open);
  return item && item.kind === "picture" && item.id === open.croppingId && !item.locked ? item : null;
}

function commit(item: PictureItem, sides: CropSides): void {
  void changeItem(
    item.id,
    (now) => (now.kind === "picture" ? withCropSides(now, sides) : now),
    t("posters.live.cropped"),
  );
}

/** Moves the picked edges by `step` thousandths in the direction of an arrow key. */
function sidesAfterKey(item: PictureItem, handle: string, key: string, step: number): CropSides | null {
  const dx = key === "ArrowRight" ? step : key === "ArrowLeft" ? -step : 0;
  const dy = key === "ArrowDown" ? step : key === "ArrowUp" ? -step : 0;
  if (dx === 0 && dy === 0) return null;
  const a = adjustOf(item);
  const sides = { cropLeft: a.cropLeft, cropTop: a.cropTop, cropRight: a.cropRight, cropBottom: a.cropBottom };
  if (handle.includes("w")) sides.cropLeft += dx;
  if (handle.includes("e")) sides.cropRight -= dx;
  if (handle.includes("n")) sides.cropTop += dy;
  if (handle.includes("s")) sides.cropBottom -= dy;
  return clampSides(sides);
}

/** Wires the crop handles. Registered before the general canvas handler so a handle never counts as a click on empty page. */
export function attachCropInteraction(stage: HTMLElement, open: OpenDesign): void {
  const pageW = open.state.width;
  const pageH = open.state.height;
  let active: ActiveCrop | null = null;

  stage.addEventListener("pointerdown", (ev) => {
    const target = ev.target instanceof Element ? ev.target.closest<SVGElement>("[data-crop-handle]") : null;
    const svg = stage.querySelector<SVGSVGElement>("svg");
    const item = chosenPicture(open);
    if (!target || !svg || !item || ev.button !== 0) return;
    ev.preventDefault();
    ev.stopImmediatePropagation();
    const pt = clientToSvgUnits(svg, ev.clientX, ev.clientY, pageW, pageH);
    active = {
      pointerId: ev.pointerId,
      handle: target.dataset.cropHandle ?? "se",
      startX: pt.x,
      startY: pt.y,
      start: item,
      sides: adjustOf(item),
      moved: false,
    };
    stage.setPointerCapture(ev.pointerId);
  });

  stage.addEventListener("pointermove", (ev) => {
    const svg = stage.querySelector<SVGSVGElement>("svg");
    if (!active || !svg || ev.pointerId !== active.pointerId) return;
    const pt = clientToSvgUnits(svg, ev.clientX, ev.clientY, pageW, pageH);
    const dx = pt.x - active.startX;
    const dy = pt.y - active.startY;
    if (!active.moved && Math.abs(dx) < MOVE_THRESHOLD && Math.abs(dy) < MOVE_THRESHOLD) return;
    active.moved = true;
    // The pointer moves on the page; the edges move in the picture's own turned frame.
    const turn = -((active.start.rotation ?? 0) / TENTHS_PER_DEGREE) * (Math.PI / 180);
    const localX = dx * Math.cos(turn) - dy * Math.sin(turn);
    const localY = dx * Math.sin(turn) + dy * Math.cos(turn);
    active.sides = clampSides(cropSidesFromDrag(active.start, active.handle, localX, localY));
    drawCropOverlay(svg, active.start, active.sides, pageW, pageH);
  });

  const finish = (ev: PointerEvent): void => {
    if (!active || ev.pointerId !== active.pointerId) return;
    const done = active;
    active = null;
    if (stage.hasPointerCapture(ev.pointerId)) stage.releasePointerCapture(ev.pointerId);
    if (done.moved) commit(done.start, done.sides);
  };
  stage.addEventListener("pointerup", finish);
  stage.addEventListener("pointercancel", finish);

  stage.addEventListener("keydown", (ev) => {
    const handle = ev.target instanceof Element ? ev.target.closest<SVGElement>("[data-crop-handle]") : null;
    if (!handle) return;
    if (ev.key === "Escape" || ev.key === "Enter") {
      ev.preventDefault();
      ev.stopPropagation();
      setCropping(false);
      return;
    }
    const item = chosenPicture(open);
    if (!item) return;
    const sides = sidesAfterKey(item, handle.dataset.cropHandle ?? "", ev.key, ev.shiftKey ? KEY_STEP_FINE : KEY_STEP);
    if (!sides) return;
    ev.preventDefault();
    ev.stopPropagation();
    commit(item, sides);
  });
}
