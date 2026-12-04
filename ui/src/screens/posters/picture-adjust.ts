// Picture crop, turn, mirror and tone: the numbers and the box arithmetic, with no drawing.
// Limits match docs/contracts/design.md ("Picture settings").
import type { Item, PictureAdjust } from "./types.js";

export type PictureItem = Extract<Item, { kind: "picture" }>;
export type CropSide = "cropLeft" | "cropTop" | "cropRight" | "cropBottom";

export const CROP_FULL = 1000;
export const MAX_CROP_PAIR = 950;
export const MAX_TONE = 100;
const QUARTER_TURNS = 4;
const MIN_BOX = 20;
const MAX_BOX = 10000;
const MAX_POS = 10000;
const TENTHS_PER_DEGREE = 10;

export const PLAIN_ADJUST: PictureAdjust = {
  cropLeft: 0,
  cropTop: 0,
  cropRight: 0,
  cropBottom: 0,
  turn: 0,
  mirror: false,
  brightness: 0,
  contrast: 0,
  mono: false,
};

export interface Rect {
  x: number;
  y: number;
  w: number;
  h: number;
}

export interface NaturalSize {
  width: number;
  height: number;
}

export function adjustOf(item: PictureItem): PictureAdjust {
  return { ...PLAIN_ADJUST, ...item.adjust };
}

export function isPlain(adjust: PictureAdjust): boolean {
  return (Object.keys(PLAIN_ADJUST) as (keyof PictureAdjust)[]).every((k) => adjust[k] === PLAIN_ADJUST[k]);
}

/** A plain picture carries no `adjust` at all, the same as an older file. */
function withAdjust(item: PictureItem, adjust: PictureAdjust): PictureItem {
  const { adjust: _old, ...rest } = item;
  return isPlain(adjust) ? (rest as PictureItem) : { ...rest, adjust };
}

function clamp(value: number, lo: number, hi: number): number {
  return Math.max(lo, Math.min(hi, Math.round(value)));
}

/** Width and height of the picture after the quarter turns. */
export function turnedSize(adjust: PictureAdjust, natural: NaturalSize): NaturalSize {
  return adjust.turn % 2 === 1
    ? { width: natural.height, height: natural.width }
    : { width: natural.width, height: natural.height };
}

/** SVG matrix `[a, b, c, d, e, f]` that puts the picture file's pixels where they show after turn and mirror. */
export function sourceMatrix(adjust: PictureAdjust, natural: NaturalSize): number[] {
  const { width: iw, height: ih } = natural;
  const turned: number[][] = [
    [1, 0, 0, 1, 0, 0],
    [0, 1, -1, 0, ih, 0],
    [-1, 0, 0, -1, iw, ih],
    [0, -1, 1, 0, 0, iw],
  ];
  const [a, b, c, d, e, f] = turned[adjust.turn % QUARTER_TURNS];
  if (!adjust.mirror) return [a, b, c, d, e, f];
  const across = turnedSize(adjust, natural).width;
  return [-a, b, -c, d, across - e, f];
}

/** The part of the turned picture that shows, as an SVG `viewBox` rectangle in picture pixels. */
export function cropViewBox(adjust: PictureAdjust, natural: NaturalSize): Rect {
  const size = turnedSize(adjust, natural);
  return {
    x: (adjust.cropLeft * size.width) / CROP_FULL,
    y: (adjust.cropTop * size.height) / CROP_FULL,
    w: (size.width * (CROP_FULL - adjust.cropLeft - adjust.cropRight)) / CROP_FULL,
    h: (size.height * (CROP_FULL - adjust.cropTop - adjust.cropBottom)) / CROP_FULL,
  };
}

/** Straight line colour changes: grey first, then brightness and contrast. Null when nothing is changed. */
export function toneTransfer(adjust: PictureAdjust): { mono: boolean; slope: number; intercept: number } | null {
  if (!adjust.mono && adjust.brightness === 0 && adjust.contrast === 0) return null;
  const slope = (MAX_TONE + adjust.contrast) / MAX_TONE;
  const intercept = 0.5 - 0.5 * slope + adjust.brightness / (2 * MAX_TONE);
  return { mono: adjust.mono, slope, intercept };
}

/** The box the whole turned picture would fill when the crop is taken away, at the scale the box has now. */
export function fullRect(item: PictureItem): Rect {
  const a = adjustOf(item);
  const fw = (CROP_FULL - a.cropLeft - a.cropRight) / CROP_FULL;
  const fh = (CROP_FULL - a.cropTop - a.cropBottom) / CROP_FULL;
  const w = item.w / fw;
  const h = item.h / fh;
  return { x: item.x - (a.cropLeft * w) / CROP_FULL, y: item.y - (a.cropTop * h) / CROP_FULL, w, h };
}

/** Moves a box in the item's own (turned) frame to the page, so a turned item keeps what it shows in place. */
function placeLocalBox(old: PictureItem, local: Rect): Rect {
  const oldCx = old.x + old.w / 2;
  const oldCy = old.y + old.h / 2;
  const dx = local.x + local.w / 2 - oldCx;
  const dy = local.y + local.h / 2 - oldCy;
  const turn = ((old.rotation ?? 0) / TENTHS_PER_DEGREE) * (Math.PI / 180);
  const cx = oldCx + dx * Math.cos(turn) - dy * Math.sin(turn);
  const cy = oldCy + dx * Math.sin(turn) + dy * Math.cos(turn);
  const w = clamp(local.w, MIN_BOX, MAX_BOX);
  const h = clamp(local.h, MIN_BOX, MAX_BOX);
  return {
    x: clamp(cx - w / 2, -MAX_POS, MAX_POS),
    y: clamp(cy - h / 2, -MAX_POS, MAX_POS),
    w,
    h,
  };
}

function sidesOf(adjust: PictureAdjust): [number, number, number, number] {
  return [adjust.cropLeft, adjust.cropTop, adjust.cropRight, adjust.cropBottom];
}

/** Keeps the page position of what shows while the crop sides change, so cutting an edge trims the box. */
export function withCropSides(
  item: PictureItem,
  sides: { cropLeft: number; cropTop: number; cropRight: number; cropBottom: number },
): PictureItem {
  const before = adjustOf(item);
  const next = { ...before, ...clampSides(sides) };
  const full = fullRect(item);
  const local: Rect = {
    x: full.x + (next.cropLeft * full.w) / CROP_FULL,
    y: full.y + (next.cropTop * full.h) / CROP_FULL,
    w: (full.w * (CROP_FULL - next.cropLeft - next.cropRight)) / CROP_FULL,
    h: (full.h * (CROP_FULL - next.cropTop - next.cropBottom)) / CROP_FULL,
  };
  const box = placeLocalBox(item, local);
  return { ...withAdjust(item, next), ...box };
}

/** Whole thousandths, each side 0 to 1000 and each opposite pair at most 950 together. */
export function clampSides(sides: {
  cropLeft: number;
  cropTop: number;
  cropRight: number;
  cropBottom: number;
}): typeof sides {
  const left = clamp(sides.cropLeft, 0, MAX_CROP_PAIR);
  const top = clamp(sides.cropTop, 0, MAX_CROP_PAIR);
  return {
    cropLeft: left,
    cropTop: top,
    cropRight: clamp(sides.cropRight, 0, MAX_CROP_PAIR - left),
    cropBottom: clamp(sides.cropBottom, 0, MAX_CROP_PAIR - top),
  };
}

/** Sets one crop side. The opposite side is never pushed: the new value stops where the pair reaches its limit. */
export function setCropSide(item: PictureItem, side: CropSide, value: number): PictureItem {
  const a = adjustOf(item);
  const opposite: Record<CropSide, CropSide> = {
    cropLeft: "cropRight",
    cropRight: "cropLeft",
    cropTop: "cropBottom",
    cropBottom: "cropTop",
  };
  const room = MAX_CROP_PAIR - a[opposite[side]];
  const sides = { cropLeft: a.cropLeft, cropTop: a.cropTop, cropRight: a.cropRight, cropBottom: a.cropBottom };
  sides[side] = clamp(value, 0, room);
  return withCropSides(item, sides);
}

/** Dragging one crop handle by `dx`, `dy` page units measured in the item's own frame. */
export function cropSidesFromDrag(
  start: PictureItem,
  handle: string,
  dx: number,
  dy: number,
): { cropLeft: number; cropTop: number; cropRight: number; cropBottom: number } {
  const a = adjustOf(start);
  const full = fullRect(start);
  const toThousandths = (units: number, span: number): number => (span > 0 ? (units / span) * CROP_FULL : 0);
  const sides = { cropLeft: a.cropLeft, cropTop: a.cropTop, cropRight: a.cropRight, cropBottom: a.cropBottom };
  if (handle.includes("w")) sides.cropLeft = a.cropLeft + toThousandths(dx, full.w);
  if (handle.includes("e")) sides.cropRight = a.cropRight - toThousandths(dx, full.w);
  if (handle.includes("n")) sides.cropTop = a.cropTop + toThousandths(dy, full.h);
  if (handle.includes("s")) sides.cropBottom = a.cropBottom - toThousandths(dy, full.h);
  return sides;
}

function swapAboutCentre(item: PictureItem): PictureItem {
  const w = clamp(item.h, MIN_BOX, MAX_BOX);
  const h = clamp(item.w, MIN_BOX, MAX_BOX);
  return {
    ...item,
    x: clamp(item.x + (item.w - w) / 2, -MAX_POS, MAX_POS),
    y: clamp(item.y + (item.h - h) / 2, -MAX_POS, MAX_POS),
    w,
    h,
  };
}

/** One quarter turn clockwise (`1`) or anticlockwise (`-1`) of what the person sees. Crop and box turn with it. */
export function turnPicture(item: PictureItem, direction: 1 | -1): PictureItem {
  const a = adjustOf(item);
  const [l, t, r, b] = sidesOf(a);
  const clockwise = direction === 1;
  const turn = (a.turn + (clockwise === !a.mirror ? 1 : QUARTER_TURNS - 1)) % QUARTER_TURNS;
  const sides = clockwise
    ? { cropLeft: b, cropTop: l, cropRight: t, cropBottom: r }
    : { cropLeft: t, cropTop: r, cropRight: b, cropBottom: l };
  return swapAboutCentre(withAdjust(item, { ...a, ...sides, turn }));
}

/** Flips what the person sees, left to right or top to bottom. */
export function flipPicture(item: PictureItem, axis: "across" | "down"): PictureItem {
  const a = adjustOf(item);
  if (axis === "across") {
    return withAdjust(item, { ...a, mirror: !a.mirror, cropLeft: a.cropRight, cropRight: a.cropLeft });
  }
  const turn = (a.turn + 2) % QUARTER_TURNS;
  return withAdjust(item, { ...a, mirror: !a.mirror, turn, cropTop: a.cropBottom, cropBottom: a.cropTop });
}

export function setTone(item: PictureItem, key: "brightness" | "contrast", value: number): PictureItem {
  return withAdjust(item, { ...adjustOf(item), [key]: clamp(value, -MAX_TONE, MAX_TONE) });
}

export function toggleMono(item: PictureItem): PictureItem {
  const a = adjustOf(item);
  return withAdjust(item, { ...a, mono: !a.mono });
}

/** Back to the whole picture as it was in the file: no crop, turn, mirror or tone. The box grows to show it all. */
export function resetPicture(item: PictureItem): PictureItem {
  const a = adjustOf(item);
  const whole = fullRect(item);
  const shrink = Math.min(1, MAX_BOX / whole.w, MAX_BOX / whole.h);
  const full: Rect = {
    x: whole.x + (whole.w * (1 - shrink)) / 2,
    y: whole.y + (whole.h * (1 - shrink)) / 2,
    w: whole.w * shrink,
    h: whole.h * shrink,
  };
  const local = placeLocalBox(item, full);
  const grown: PictureItem = { ...withAdjust(item, PLAIN_ADJUST), ...local };
  return a.turn % 2 === 1 ? swapAboutCentre(grown) : grown;
}
