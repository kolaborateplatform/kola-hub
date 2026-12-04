// Shapes of the Slides commands. They match docs/contracts/slides.md and the Rust results,
// which `scripts/check-contract.sh` compares. Nothing here holds a file path.

export type SlideLayout = "title" | "bullets" | "twoColumns" | "table" | "picture";

export interface PictureRef {
  id: string;
  alt: string;
}

export interface Slide {
  id: number;
  layout: SlideLayout;
  title: string;
  body: string[];
  right: string[];
  table: string[][];
  picture: PictureRef | null;
  notes: string;
}

export interface FitView {
  titlePt: number;
  bodyPt: number;
  overflow: boolean;
}

export interface SlideView {
  slide: Slide;
  fit: FitView;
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

export interface DeckState {
  title: string;
  slides: SlideView[];
  canUndo: boolean;
  canRedo: boolean;
  unsaved: boolean;
  journalFailed: boolean;
  pictures: PictureInfo[];
}

export interface DeckOpened {
  sessionId: string;
  fileName: string;
  recovered: boolean;
  recoveryKeptAside?: boolean;
  state: DeckState;
}

export interface DeckRow {
  id: string;
  name: string;
  sizeBytes: number;
}

export interface PictureRow {
  id: string;
  name: string;
  sizeBytes: number;
}

export interface SavedDeckFile {
  id: string;
  name: string;
}

export interface ExportView {
  file: SavedDeckFile;
  slides: number;
  picturesPlaced: number;
  picturesMissing: number;
  overflowing: number[];
}

export type LeftOutKind =
  | "pictures"
  | "charts"
  | "objects"
  | "media"
  | "shapes"
  | "extraTables"
  | "animations"
  | "comments"
  | "macros"
  | "hiddenSlides"
  | "nestedBullets"
  | "textStyle"
  | "cutText"
  | "extraSlides"
  | "skippedSlides";

export interface LeftOut {
  kind: LeftOutKind;
  count: number;
}

/** What opening a PowerPoint file made: a new deck, and what the file had that the deck does not keep. */
export interface PptxImportView {
  file: SavedDeckFile;
  slides: number;
  leftOut: LeftOut[];
}

/** One change. Slide numbers count from 0. */
export type SlideCommand =
  | { kind: "addSlide"; index: number | null; layout: SlideLayout }
  | { kind: "insertSlide"; index: number | null; slide: Slide }
  | { kind: "removeSlide"; index: number }
  | { kind: "copySlide"; index: number }
  | { kind: "moveSlide"; from: number; to: number }
  | { kind: "setSlide"; index: number; slide: Slide }
  | { kind: "setTitle"; title: string };

/** A saved dashboard that can give a chart. */
export interface DashboardChoice {
  id: string;
  name: string;
}

/** One chart of a saved dashboard. */
export interface ChartChoice {
  index: number;
  title: string;
  usable: boolean;
}

/** The deck after a chart slide was added. `notice` is set when the table was cut. */
export interface ChartAdded {
  state: DeckState;
  notice: string | null;
}
