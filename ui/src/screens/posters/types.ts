// Shapes of the Design commands. They match docs/contracts/design.md and the Rust results,
// which `scripts/check-contract.sh` compares. Nothing here holds a file path.

export type PageSize = "a5" | "a4" | "a3" | "square";
export type BrandName = "green" | "greenDark" | "greenLight" | "grey" | "yellow" | "white" | "black";
/** A brand name, or `#rrggbb` or `#rrggbbaa` (lower case; the last two digits are the opacity). */
export type Colour = BrandName | `#${string}`;
export type Align = "left" | "center" | "right";
export type PictureFit = "cover" | "contain";
export type Template = "blank" | "poster" | "flyer" | "certificate" | "social";
export type OrderTo = "front" | "back" | "forward" | "backward";
export type Cap = "butt" | "round" | "square";
export type Join = "miter" | "round" | "bevel";
export type FillRule = "nonzero" | "evenodd";
export type AlignEdge = "left" | "centerX" | "right" | "top" | "centerY" | "bottom";
export type AlignTo = "selection" | "page";
export type Axis = "horizontal" | "vertical";
/** Join, cut the top shapes out of the bottom one, or keep only the area they all cover. */
export type CombineMode = "join" | "cutOut" | "keepOverlap";
/** How a picture is traced into editable shapes. */
export type TraceMode = "logo" | "lineArt";

export interface Stop {
  /** Thousandths along the blend, 0 to 1000. */
  offset: number;
  color: Colour;
}
export type Gradient =
  | { kind: "linear"; angle: number; stops: Stop[] }
  | { kind: "radial"; cx: number; cy: number; radius: number; stops: Stop[] };
/** One colour or a blend. */
export type Paint = Colour | Gradient;

/** Path points are whole hundredths of a millimetre from the item's top left. */
export type Segment = [number, number] | [number, number, number, number, number, number];
export interface Subpath {
  closed: boolean;
  start: [number, number];
  segments: Segment[];
}

/**
 * How a picture is turned, mirrored, cut and toned; the file is never changed. The crop sides are thousandths of the
 * turned picture (each 0 to 1000, an opposite pair at most 950 together). `turn` is quarter turns clockwise, 0 to 3,
 * and `mirror` flips left to right after the turn. `brightness` and `contrast` run from -100 to 100.
 */
export interface PictureAdjust {
  cropLeft: number;
  cropTop: number;
  cropRight: number;
  cropBottom: number;
  turn: number;
  mirror: boolean;
  brightness: number;
  contrast: number;
  mono: boolean;
}

export type ItemBody =
  | { kind: "text"; text: string; size: number; bold: boolean; align: Align; color: Colour }
  | { kind: "rect"; fill: Paint | null; stroke: Paint | null; strokeWidth: number; join?: Join }
  | { kind: "ellipse"; fill: Paint | null; stroke: Paint | null; strokeWidth: number }
  | {
      kind: "line";
      color: Colour;
      strokeWidth: number;
      flip: boolean;
      reverse?: boolean;
      cap?: Cap;
      from?: number;
      to?: number;
      startArrow?: boolean;
      endArrow?: boolean;
    }
  | { kind: "picture"; pictureId: string; alt: string; fit: PictureFit; adjust?: PictureAdjust }
  | {
      kind: "path";
      fill: Paint | null;
      stroke: Paint | null;
      strokeWidth: number;
      cap?: Cap;
      join?: Join;
      fillRule?: FillRule;
      subpaths: Subpath[];
    }
  | { kind: "group"; children: Item[] };

/** Layer fields. Rotation is tenths of a degree, clockwise, 0 to 3599, about the middle of the box. */
export interface ItemLayer {
  rotation?: number;
  name?: string;
  hidden?: boolean;
  locked?: boolean;
}

export type Item = { id: number; x: number; y: number; w: number; h: number } & ItemLayer & ItemBody;

export interface Page {
  id: number;
  name: string;
  size: PageSize;
  landscape: boolean;
  background: Colour;
  items: Item[];
}

export interface Design {
  version: number;
  title: string;
  pages: Page[];
}

export interface PageView {
  id: number;
  name: string;
  size: PageSize;
  landscape: boolean;
}

export interface ItemView {
  item: Item;
  pictureMissing: boolean;
}

export interface PictureInfo {
  id: string;
  width: number;
  height: number;
  kind: "png" | "jpeg";
}

export interface PictureData {
  mime: "image/png" | "image/jpeg";
  base64: string;
}

export interface DesignState {
  title: string;
  /** All pages in order. The fields below describe the page shown. */
  pages: PageView[];
  /** The id of the page shown. */
  page: number;
  /** Ids of the items and pages the last change made, in the order made. */
  created: number[];
  size: PageSize;
  landscape: boolean;
  background: Colour;
  /** Page width and height in tenths of a millimetre. */
  width: number;
  height: number;
  items: ItemView[];
  canUndo: boolean;
  canRedo: boolean;
  unsaved: boolean;
  journalFailed: boolean;
  pictures: PictureInfo[];
}

export interface DesignOpened {
  sessionId: string;
  fileName: string;
  recovered: boolean;
  recoveryKeptAside: boolean;
  state: DesignState;
}

export interface DesignRow {
  id: string;
  name: string;
  sizeBytes: number;
}

export interface PictureRow {
  id: string;
  name: string;
  sizeBytes: number;
}

/** What was in a drawing (SVG) file but could not be kept. Each is a count. */
export interface SvgSkipped {
  words: number;
  pictures: number;
  effects: number;
  other: number;
}

export interface DesignSvgAdded {
  state: DesignState;
  skipped: SvgSkipped;
}

export interface SavedDesignFile {
  id: string;
  name: string;
}

export interface DesignTable {
  columns: string[];
  rows: string[][];
  truncated: boolean;
  sheets: string[];
}

export interface ItemProps {
  name?: string | null;
  hidden?: boolean | null;
  locked?: boolean | null;
  rotation?: number | null;
}

/** One change. A refused change leaves the design as it was. Each is one undo step. */
export type DesignCommand =
  | { kind: "addItem"; item: Item; page?: number | null; parent?: number | null }
  | { kind: "setItem"; id: number; item: Item }
  | { kind: "removeItem"; id: number }
  | { kind: "removeItems"; ids: number[] }
  | { kind: "copyItem"; id: number }
  | { kind: "copyItems"; ids: number[] }
  | { kind: "connectItems"; from: number; to: number; startArrow?: boolean; endArrow?: boolean }
  | { kind: "orderItem"; id: number; to: OrderTo }
  | { kind: "orderItems"; ids: number[]; to: OrderTo }
  | { kind: "moveItems"; ids: number[]; dx: number; dy: number }
  | { kind: "rotateItems"; ids: number[]; by: number }
  | ({ kind: "setItemProps"; ids: number[] } & ItemProps)
  | { kind: "groupItems"; ids: number[] }
  | { kind: "ungroupItems"; ids: number[] }
  | { kind: "combineItems"; ids: number[]; mode: CombineMode }
  | { kind: "outlineItem"; id: number }
  | { kind: "alignItems"; ids: number[]; edge: AlignEdge; to: AlignTo }
  | { kind: "distributeItems"; ids: number[]; axis: Axis }
  | { kind: "setPage"; page?: number | null; size: PageSize; landscape: boolean; background: Colour; name?: string | null }
  | { kind: "addPage"; after?: number | null; size: PageSize; landscape: boolean; background: Colour }
  | { kind: "duplicatePage"; page: number }
  | { kind: "removePage"; page: number }
  | { kind: "movePage"; page: number; to: number }
  | { kind: "setTitle"; title: string };
