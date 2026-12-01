// Shapes of the Design commands. They match docs/contracts/design.md and the Rust results,
// which `scripts/check-contract.sh` compares. Nothing here holds a file path.

export type PageSize = "a5" | "a4" | "a3" | "square";
export type Colour = "green" | "greenDark" | "greenLight" | "grey" | "yellow" | "white" | "black";
export type Align = "left" | "center" | "right";
export type PictureFit = "cover" | "contain";
export type Template = "blank" | "poster" | "flyer" | "certificate" | "social";
export type OrderTo = "front" | "back" | "forward" | "backward";

export type ItemBody =
  | { kind: "text"; text: string; size: number; bold: boolean; align: Align; color: Colour }
  | { kind: "rect"; fill: Colour | null; stroke: Colour | null; strokeWidth: number }
  | { kind: "ellipse"; fill: Colour | null; stroke: Colour | null; strokeWidth: number }
  | { kind: "line"; color: Colour; strokeWidth: number; flip: boolean }
  | { kind: "picture"; pictureId: string; alt: string; fit: PictureFit };

export type Item = { id: number; x: number; y: number; w: number; h: number } & ItemBody;

export interface Design {
  version: number;
  title: string;
  size: PageSize;
  landscape: boolean;
  background: Colour;
  items: Item[];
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

/** One change. A refused change leaves the design as it was. */
export type DesignCommand =
  | { kind: "addItem"; item: Item }
  | { kind: "setItem"; id: number; item: Item }
  | { kind: "removeItem"; id: number }
  | { kind: "copyItem"; id: number }
  | { kind: "orderItem"; id: number; to: OrderTo }
  | { kind: "setPage"; size: PageSize; landscape: boolean; background: Colour }
  | { kind: "setTitle"; title: string };
