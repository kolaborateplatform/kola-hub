// State and serialized command runner for the Posters screen, modeled on Slides.
import { extractErrorMessage } from "../../api.js";
import { registerCloseFlusher } from "../../close.js";
import { hasString, t } from "../../i18n.js";
import { refreshProjectData, renderApp, setNotice, state } from "../../state.js";
import { designApi } from "./api.js";
import { clearPictures, keepOnly, loadPictures, pictureUrl } from "./pictures.js";
import type {
  AlignEdge,
  AlignTo,
  Axis,
  Colour,
  CombineMode,
  DesignCommand,
  DesignRow,
  DesignState,
  DesignSvgAdded,
  DesignTable,
  Item,
  ItemProps,
  ItemView,
  OrderTo,
  PageSize,
  PictureRow,
  SvgSkipped,
  Template,
  TraceMode,
} from "./types.js";

export type EditorTool = "select" | "pan" | "pen";

export interface OpenDesign {
  sessionId: string;
  projectId: string;
  fileId: string;
  fileName: string;
  state: DesignState;
  selectedId: number | null;
  selectedIds: number[];
  recovered: boolean;
  recoveryKeptAside: boolean;
  /** Uncommitted edit to the selected item (e.g. while typing text). */
  itemDraft: Item | null;
  /** Uncommitted design title while typing. */
  titleDraft: string | null;
  /** Canvas zoom factor (1 = fit) and pan offset in CSS pixels. */
  zoom: number;
  panX: number;
  panY: number;
  tool: EditorTool;
  panelTab: "edit" | "layers";
  editingPathId: number | null;
  /** The picture whose crop handles are showing. */
  croppingId: number | null;
}

export interface PicturePicker {
  /** A picture from the project, a drawing (SVG file), or a picture to trace into shapes. */
  kind: "picture" | "drawing" | "trace";
  pictureId: string | null;
  alt: string;
  mode?: TraceMode;
  busy?: boolean;
  error: string | null;
}

export interface BulkProblem {
  row: number;
  kind: "overflow" | "empty";
  columns?: string[];
}

export interface BulkState {
  fileId: string | null;
  sheet: string | null;
  loading: boolean;
  error: string | null;
  table: DesignTable | null;
  previewRow: number;
  problems: BulkProblem[];
}

/** A PDF being made: pages drawn and sent one at a time. */
export interface PdfRun {
  sessionId: string;
  total: number;
  done: number;
  cancelled: boolean;
  /** The pages are all in and the file is being published, which can no longer be stopped. */
  finishing?: boolean;
}

export interface PostersUi {
  projectId: string | null;
  rows: DesignRow[] | null;
  listError: string | null;
  loadingList: boolean;
  pictures: PictureRow[];
  drawings: PictureRow[];
  open: OpenDesign | null;
  newTitle: string;
  newTemplate: Template;
  formError: string | null;
  picker: PicturePicker | null;
  bulk: BulkState | null;
  exportingPng: boolean;
  exportingSvg: boolean;
  tracing: boolean;
  pdf: PdfRun | null;
  live: string;
  focusKey: string | null;
  focusSel: [number, number] | null;
}

export const ui: PostersUi = {
  projectId: null,
  rows: null,
  listError: null,
  loadingList: false,
  pictures: [],
  drawings: [],
  open: null,
  newTitle: "",
  newTemplate: "poster",
  formError: null,
  picker: null,
  bulk: null,
  exportingPng: false,
  exportingSvg: false,
  tracing: false,
  pdf: null,
  live: "",
  focusKey: null,
  focusSel: null,
};

const MAX_FLUSH_ROUNDS = 12;

export function postersError(err: unknown): string {
  if (err && typeof err === "object") {
    const code = (err as { code?: unknown }).code;
    if (typeof code === "string" && hasString(`posters.error.${code}`)) {
      return t(`posters.error.${code}`);
    }
  }
  return extractErrorMessage(err);
}

function fail(err: unknown): void {
  setNotice("red", postersError(err));
}

let pointerDown = false;
let redrawLater = false;
if (typeof window !== "undefined") {
  window.addEventListener("pointerdown", () => {
    pointerDown = true;
  }, true);
  window.addEventListener("pointerup", () => {
    pointerDown = false;
    if (redrawLater) {
      redrawLater = false;
      setTimeout(renderApp, 0);
    }
  }, true);
}

export function redraw(): void {
  if (pointerDown) redrawLater = true;
  else renderApp();
}

let chain: Promise<void> = Promise.resolve();

export function run(task: () => Promise<void>): Promise<void> {
  const next = chain.then(async () => {
    try {
      await task();
    } catch (err) {
      fail(err);
    }
    redraw();
  });
  chain = next;
  return next;
}

/** Stops the PDF being made, if any. The run notices at its next step and tells the app to drop its working file. */
export function cancelPdf(): void {
  const run = ui.pdf;
  if (!run || run.finishing) return;
  run.cancelled = true;
  void designApi.pdfCancel(run.sessionId).catch(() => undefined);
}

export function copyValue<T>(value: T): T {
  return JSON.parse(JSON.stringify(value)) as T;
}

export function findItemInList(items: Item[], id: number): Item | null {
  for (const item of items) {
    if (item.id === id) return item;
    if (item.kind === "group") {
      const inner = findItemInList(item.children, id);
      if (inner) return inner;
    }
  }
  return null;
}

export function setSelection(open: OpenDesign, ids: number[]): void {
  const unique: number[] = [];
  for (const id of ids) {
    if (!unique.includes(id)) unique.push(id);
  }
  open.selectedIds = unique;
  open.selectedId = unique.length === 1 ? unique[0] : null;
  if (open.editingPathId !== null && open.editingPathId !== open.selectedId) {
    open.editingPathId = null;
  }
  if (open.itemDraft && open.itemDraft.id !== open.selectedId) {
    open.itemDraft = null;
  }
  if (open.croppingId !== null && open.croppingId !== open.selectedId) {
    open.croppingId = null;
  }
}

export function selectedView(open: OpenDesign): ItemView | null {
  if (open.selectedId === null) return null;
  const top = open.state.items.find((v) => v.item.id === open.selectedId);
  if (top) return top;
  for (const v of open.state.items) {
    if (v.item.kind === "group") {
      const inner = findItemInList(v.item.children, open.selectedId);
      if (inner) return { item: inner, pictureMissing: v.pictureMissing };
    }
  }
  return null;
}

export function currentItem(open: OpenDesign): Item | null {
  if (open.selectedId === null) return null;
  if (open.itemDraft && open.itemDraft.id === open.selectedId) return open.itemDraft;
  return selectedView(open)?.item ?? null;
}

export function selectedItems(open: OpenDesign): Item[] {
  const out: Item[] = [];
  const all = effectiveItems(open).map((v) => v.item);
  for (const id of open.selectedIds) {
    const found = findItemInList(all, id);
    if (found) out.push(found);
  }
  return out;
}

export function effectiveItems(open: OpenDesign): ItemView[] {
  if (!open.itemDraft) return open.state.items;
  const draft = open.itemDraft;
  const patch = (item: Item): Item => {
    if (item.id === draft.id) return draft;
    if (item.kind === "group") return { ...item, children: item.children.map(patch) };
    return item;
  };
  return open.state.items.map((v) => ({ ...v, item: patch(v.item) }));
}

function keepSelectionValid(open: OpenDesign): void {
  if (open.selectedIds.length === 0) return;
  const roots = open.state.items.map((v) => v.item);
  const valid = open.selectedIds.filter((id) => findItemInList(roots, id) !== null);
  setSelection(open, valid);
}

export async function flushDraft(): Promise<boolean> {
  const open = ui.open;
  if (!open) return true;
  if (open.titleDraft !== null) {
    const title = open.titleDraft;
    if (title.trim() !== "" && title !== open.state.title) {
      try {
        open.state = await designApi.apply(open.sessionId, { kind: "setTitle", title });
        if (open.titleDraft === title) open.titleDraft = null;
      } catch (err) {
        fail(err);
        return false;
      }
    } else {
      open.titleDraft = null;
    }
  }
  for (let round = 0; round < MAX_FLUSH_ROUNDS; round += 1) {
    const draft = open.itemDraft;
    if (!draft) return true;
    const saved = findItemInList(open.state.items.map((v) => v.item), draft.id);
    if (!saved || JSON.stringify(draft) === JSON.stringify(saved)) {
      open.itemDraft = null;
      return true;
    }
    const sent = JSON.stringify(draft);
    try {
      open.state = await designApi.apply(open.sessionId, { kind: "setItem", id: draft.id, item: draft });
    } catch (err) {
      fail(err);
      return false;
    }
    if (open.itemDraft && JSON.stringify(open.itemDraft) === sent) open.itemDraft = null;
  }
  return open.itemDraft === null;
}

export function commitDraft(): Promise<void> {
  return run(async () => {
    await flushDraft();
  });
}

export async function apply(command: DesignCommand): Promise<boolean> {
  const open = ui.open;
  if (!open) return false;
  if (!(await flushDraft())) return false;
  open.state = await designApi.apply(open.sessionId, command);
  keepSelectionValid(open);
  syncPictures(open);
  return true;
}

/** Every picture on the page, including those inside groups. `itemId` is the top level item that holds it. */
function pagePictures(items: ItemView[]): { itemId: number; pictureId: string; missing: boolean }[] {
  const found: { itemId: number; pictureId: string; missing: boolean }[] = [];
  const visit = (list: Item[], top: ItemView): void => {
    for (const item of list) {
      if (item.kind === "picture") {
        found.push({ itemId: top.item.id, pictureId: item.pictureId, missing: top.pictureMissing });
      } else if (item.kind === "group") {
        visit(item.children, top);
      }
    }
  };
  for (const view of items) visit([view.item], view);
  return found;
}

export function syncPictures(open: OpenDesign): void {
  const ids = pagePictures(open.state.items)
    .filter((p) => !p.missing)
    .map((p) => p.pictureId);
  keepOnly(open.sessionId, ids);
  if (ids.length > 0) {
    void loadPictures(open.sessionId, ids).then((arrived) => {
      if (arrived > 0 && ui.open?.sessionId === open.sessionId) redraw();
    });
  }
}

/** Loads every picture on the page. False, with a message, when one cannot be shown, so no export prints a gap. */
export async function loadAllDesignPictures(open: OpenDesign): Promise<boolean> {
  const pictures = pagePictures(open.state.items);
  await loadPictures(open.sessionId, pictures.map((p) => p.pictureId));
  const failed = pictures.find((p) => pictureUrl(open.sessionId, p.pictureId) === null);
  if (!failed) return true;
  setSelection(open, [failed.itemId]);
  setNotice("red", t("posters.picturesNotReady"));
  return false;
}

export function resolvePictureUrl(pictureId: string): string | null {
  if (!ui.open) return null;
  return pictureUrl(ui.open.sessionId, pictureId);
}

/** Pixel size of a picture the open design uses, which a turned or cropped picture needs to be drawn. */
export function resolvePictureSize(pictureId: string): { width: number; height: number } | null {
  const info = ui.open?.state.pictures.find((p) => p.id === pictureId);
  return info && info.width > 0 && info.height > 0 ? { width: info.width, height: info.height } : null;
}

/** Shows or hides the crop handles of the chosen picture. */
export function setCropping(on: boolean): void {
  const open = ui.open;
  if (!open) return;
  open.croppingId = on && open.selectedId !== null ? open.selectedId : null;
  ui.live = t(on ? "posters.live.cropOn" : "posters.live.cropOff");
  redraw();
}

export function selectItems(ids: number[], liveMsg?: string): void {
  const open = ui.open;
  if (!open) return;
  const same = ids.length === open.selectedIds.length && ids.every((id, i) => open.selectedIds[i] === id);
  if (same) return;
  const live =
    liveMsg ??
    (ids.length === 0
      ? t("posters.live.deselected")
      : t("posters.live.selectedMany", undefined, ids.length));
  if (open.itemDraft) {
    void run(async () => {
      if (!(await flushDraft())) return;
      if (!ui.open) return;
      setSelection(ui.open, ids);
      ui.live = live;
    });
    return;
  }
  setSelection(open, ids);
  ui.live = live;
  redraw();
}

export function selectItem(id: number | null, label?: string): void {
  selectItems(
    id === null ? [] : [id],
    id === null ? t("posters.live.deselected") : t("posters.live.selected", { label: label ?? "" }),
  );
}

export function toggleSelectItem(id: number): void {
  const open = ui.open;
  if (!open) return;
  const has = open.selectedIds.includes(id);
  const next = has ? open.selectedIds.filter((x) => x !== id) : [...open.selectedIds, id];
  selectItems(next);
}

export function selectAllItems(): void {
  const open = ui.open;
  if (!open) return;
  const ids = open.state.items.filter((v) => !v.item.hidden).map((v) => v.item.id);
  selectItems(ids);
}

/** Moves one or more items by whole tenths of a millimetre. */
export function moveItems(ids: number[], dx: number, dy: number, liveMsg?: string): Promise<void> {
  return run(async () => {
    if (ids.length === 0 || (dx === 0 && dy === 0)) return;
    const items = ui.open?.state.items.map((v) => v.item) ?? [];
    const held = ids.every((id) => {
      const item = findItemInList(items, id);
      return item?.kind === "line" && item.from !== undefined && item.to !== undefined;
    });
    if (held) {
      // The engine would put it straight back, so say why instead of recording an empty step.
      ui.live = t("posters.live.heldByBoth");
      return;
    }
    if (await apply({ kind: "moveItems", ids, dx: Math.round(dx), dy: Math.round(dy) })) {
      if (liveMsg) ui.live = liveMsg;
    }
  });
}

/** Applies a change to the item as it is once earlier edits are in, so a stale copy can never undo typed words. */
export function changeItem(id: number, change: (item: Item) => Item, liveMsg?: string): Promise<void> {
  return run(async () => {
    const open = ui.open;
    if (!open || !(await flushDraft())) return;
    const current = findItemInList(open.state.items.map((v) => v.item), id);
    if (!current) return;
    if (await apply({ kind: "setItem", id, item: change(current) })) {
      if (liveMsg) ui.live = liveMsg;
    }
  });
}

export function setItemProps(ids: number[], props: ItemProps, liveMsg?: string): Promise<void> {
  return run(async () => {
    if (ids.length === 0) return;
    if (await apply({ kind: "setItemProps", ids, ...props })) {
      if (liveMsg) ui.live = liveMsg;
    }
  });
}

export function rotateSelected(byTenths: number): Promise<void> {
  return run(async () => {
    const open = ui.open;
    if (!open || open.selectedIds.length === 0) return;
    if (await apply({ kind: "rotateItems", ids: [...open.selectedIds], by: Math.round(byTenths) })) {
      ui.live = t("posters.live.rotated");
    }
  });
}

export function groupSelected(): Promise<void> {
  return run(async () => {
    const open = ui.open;
    if (!open || open.selectedIds.length === 0) return;
    if (await apply({ kind: "groupItems", ids: [...open.selectedIds] })) {
      if (open.state.created.length > 0) {
        setSelection(open, [open.state.created[0]]);
        ui.focusKey = `item-${open.state.created[0]}`;
      }
      ui.live = t("posters.live.grouped");
    }
  });
}

export function ungroupSelected(): Promise<void> {
  return run(async () => {
    const open = ui.open;
    if (!open || open.selectedIds.length === 0) return;
    const before = new Set(open.state.items.map((v) => v.item.id));
    if (await apply({ kind: "ungroupItems", ids: [...open.selectedIds] })) {
      const next =
        open.state.created.length > 0
          ? open.state.created
          : open.state.items.filter((v) => !before.has(v.item.id)).map((v) => v.item.id);
      setSelection(open, next);
      ui.live = t("posters.live.ungrouped");
    }
  });
}

export function connectSelected(): Promise<void> {
  return run(async () => {
    const open = ui.open;
    if (!open || open.selectedIds.length !== 2) return;
    const [from, to] = open.selectedIds;
    if (await apply({ kind: "connectItems", from, to, startArrow: false, endArrow: false })) {
      if (open.state.created.length > 0) {
        setSelection(open, [open.state.created[0]]);
        ui.focusKey = `item-${open.state.created[0]}`;
      }
      ui.live = t("posters.live.connected");
    }
  });
}

export function combineSelected(mode: CombineMode): Promise<void> {
  return run(async () => {
    const open = ui.open;
    if (!open || open.selectedIds.length < 2) return;
    if (await apply({ kind: "combineItems", ids: [...open.selectedIds], mode })) {
      if (open.state.created.length > 0) {
        setSelection(open, [open.state.created[0]]);
        ui.focusKey = `item-${open.state.created[0]}`;
      }
      ui.live = t(
        mode === "join"
          ? "posters.live.joined"
          : mode === "cutOut"
            ? "posters.live.cutOut"
            : "posters.live.keptOverlap",
      );
    }
  });
}

export function canOutlineItem(item: Item | null): boolean {
  if (!item || item.locked || item.hidden) return false;
  if (item.kind === "line") return true;
  return item.kind === "path" && item.fill === null && item.stroke !== null && item.strokeWidth > 0;
}

export function outlineSelected(): Promise<void> {
  return run(async () => {
    const open = ui.open;
    if (!open || open.selectedIds.length !== 1) return;
    const item = currentItem(open);
    if (!canOutlineItem(item) || !item) return;
    if (await apply({ kind: "outlineItem", id: item.id })) {
      if (open.state.created.length > 0) {
        setSelection(open, [open.state.created[0]]);
        ui.focusKey = `item-${open.state.created[0]}`;
      }
      open.editingPathId = null;
      ui.live = t("posters.live.outlined");
    }
  });
}

export function alignSelected(edge: AlignEdge, to: AlignTo): Promise<void> {
  return run(async () => {
    const open = ui.open;
    if (!open || open.selectedIds.length === 0) return;
    if (await apply({ kind: "alignItems", ids: [...open.selectedIds], edge, to })) {
      ui.live = t("posters.live.aligned");
    }
  });
}

export function distributeSelected(axis: Axis): Promise<void> {
  return run(async () => {
    const open = ui.open;
    if (!open || open.selectedIds.length < 3) return;
    if (await apply({ kind: "distributeItems", ids: [...open.selectedIds], axis })) {
      ui.live = t("posters.live.distributed");
    }
  });
}

function defaultNewItem(open: OpenDesign, kind: "text" | "rect" | "ellipse" | "line"): Item {
  const { width: pw, height: ph } = open.state;
  const cx = Math.round(pw / 2);
  const cy = Math.round(ph / 2);
  if (kind === "text") {
    const w = Math.min(1200, Math.round(pw * 0.6));
    const h = 240;
    return { id: 0, kind: "text", x: Math.round(cx - w / 2), y: Math.round(cy - h / 2), w, h, text: t("posters.defaultText"), size: 110, bold: false, align: "center", color: "black" };
  }
  if (kind === "rect") {
    const w = Math.min(700, Math.round(pw * 0.35));
    const h = Math.min(460, Math.round(ph * 0.22));
    return { id: 0, kind: "rect", x: Math.round(cx - w / 2), y: Math.round(cy - h / 2), w, h, fill: "greenLight", stroke: "greenDark", strokeWidth: 12 };
  }
  if (kind === "ellipse") {
    const s = Math.min(500, Math.round(Math.min(pw, ph) * 0.26));
    return { id: 0, kind: "ellipse", x: Math.round(cx - s / 2), y: Math.round(cy - s / 2), w: s, h: s, fill: "yellow", stroke: "greenDark", strokeWidth: 10 };
  }
  const w = Math.min(900, Math.round(pw * 0.45));
  return { id: 0, kind: "line", x: Math.round(cx - w / 2), y: cy, w, h: 0, color: "greenDark", strokeWidth: 16, flip: false, cap: "round" };
}

export function addNewItem(kind: "text" | "rect" | "ellipse" | "line"): Promise<void> {
  return run(async () => {
    const open = ui.open;
    if (!open) return;
    const beforeIds = new Set(open.state.items.map((v) => v.item.id));
    if (await apply({ kind: "addItem", item: defaultNewItem(open, kind) })) {
      const addedId = open.state.created[0] ?? open.state.items.find((v) => !beforeIds.has(v.item.id))?.item.id;
      if (addedId !== undefined) {
        setSelection(open, [addedId]);
        ui.focusKey = `item-${addedId}`;
      }
      ui.live = t("posters.live.added");
    }
  });
}

export function addItemDirect(item: Item): Promise<number | null> {
  let createdId: number | null = null;
  return run(async () => {
    const open = ui.open;
    if (!open) return;
    const beforeIds = new Set(open.state.items.map((v) => v.item.id));
    if (await apply({ kind: "addItem", item })) {
      createdId = open.state.created[0] ?? open.state.items.find((v) => !beforeIds.has(v.item.id))?.item.id ?? null;
      if (createdId !== null) {
        setSelection(open, [createdId]);
        ui.focusKey = `item-${createdId}`;
      }
      ui.live = t("posters.live.added");
    }
  }).then(() => createdId);
}

export function removeSelected(): Promise<void> {
  return run(async () => {
    const open = ui.open;
    if (!open || open.selectedIds.length === 0) return;
    const ids = [...open.selectedIds];
    open.itemDraft = null;
    const cmd: DesignCommand = ids.length === 1 ? { kind: "removeItem", id: ids[0] } : { kind: "removeItems", ids };
    if (await apply(cmd)) {
      setSelection(open, []);
      ui.live = t("posters.live.removed");
    }
  });
}

export function copySelected(): Promise<void> {
  return run(async () => {
    const open = ui.open;
    if (!open || open.selectedIds.length === 0) return;
    const beforeIds = new Set(open.state.items.map((v) => v.item.id));
    const cmd: DesignCommand =
      open.selectedIds.length === 1
        ? { kind: "copyItem", id: open.selectedIds[0] }
        : { kind: "copyItems", ids: [...open.selectedIds] };
    if (await apply(cmd)) {
      const added =
        open.state.created.length > 0
          ? open.state.created
          : open.state.items.filter((v) => !beforeIds.has(v.item.id)).map((v) => v.item.id);
      if (added.length > 0) setSelection(open, added);
      ui.live = t("posters.live.added");
    }
  });
}

export function orderSelected(to: OrderTo): Promise<void> {
  return run(async () => {
    const open = ui.open;
    if (!open || open.selectedIds.length === 0) return;
    const cmd: DesignCommand =
      open.selectedIds.length === 1
        ? { kind: "orderItem", id: open.selectedIds[0], to }
        : { kind: "orderItems", ids: [...open.selectedIds], to };
    await apply(cmd);
  });
}

export function orderItemById(id: number, to: OrderTo): Promise<void> {
  return run(async () => {
    await apply({ kind: "orderItem", id, to });
  });
}

export function centerSelected(): Promise<void> {
  return run(async () => {
    const open = ui.open;
    if (!open) return;
    if (!(await flushDraft())) return;
    const item = currentItem(open);
    if (!item) return;
    const next: Item = {
      ...copyValue(item),
      x: Math.round((open.state.width - item.w) / 2),
      y: Math.round((open.state.height - item.h) / 2),
    };
    await apply({ kind: "setItem", id: item.id, item: next });
    ui.live = t("posters.live.moved");
  });
}

export function setPage(size: PageSize, landscape: boolean, background: Colour): Promise<void> {
  return run(async () => {
    await apply({ kind: "setPage", size, landscape: size === "square" ? false : landscape, background });
  });
}

export function undo(): Promise<void> {
  return run(async () => {
    const open = ui.open;
    if (!open) return;
    if (!(await flushDraft())) return;
    open.state = await designApi.undo(open.sessionId);
    keepSelectionValid(open);
    syncPictures(open);
  });
}

export function redo(): Promise<void> {
  return run(async () => {
    const open = ui.open;
    if (!open) return;
    if (!(await flushDraft())) return;
    open.state = await designApi.redo(open.sessionId);
    keepSelectionValid(open);
    syncPictures(open);
  });
}

export function openPicturePicker(): Promise<void> {
  return run(async () => {
    const open = ui.open;
    if (!open) return;
    if (!(await flushDraft())) return;
    const project = state.activeProject;
    if (project) {
      ui.pictures = await designApi.listPictures(project.id).catch(() => ui.pictures);
    }
    ui.picker = { kind: "picture", pictureId: ui.pictures[0]?.id ?? null, alt: "", error: null };
    ui.focusKey = "ps-pick-alt";
  });
}

export function openDrawingPicker(): Promise<void> {
  return run(async () => {
    const open = ui.open;
    if (!open) return;
    if (!(await flushDraft())) return;
    const project = state.activeProject;
    if (project) {
      ui.drawings = await designApi.listDrawings(project.id).catch(() => ui.drawings);
    }
    ui.picker = { kind: "drawing", pictureId: ui.drawings[0]?.id ?? null, alt: "", error: null };
    ui.focusKey = "ps-pick-first";
  });
}

export function openTracePicker(): Promise<void> {
  return run(async () => {
    const open = ui.open;
    if (!open) return;
    if (!(await flushDraft())) return;
    const project = state.activeProject;
    if (project) {
      ui.pictures = await designApi.listPictures(project.id).catch(() => ui.pictures);
    }
    ui.picker = {
      kind: "trace",
      pictureId: ui.pictures[0]?.id ?? null,
      alt: "",
      mode: "logo",
      busy: false,
      error: null,
    };
    ui.focusKey = "ps-pick-first";
  });
}

function leftOutText(skipped: SvgSkipped): string {
  const parts: string[] = [];
  if (skipped.words > 0) parts.push(t("posters.svg.words", { count: skipped.words }, skipped.words));
  if (skipped.pictures > 0) parts.push(t("posters.svg.pictures", { count: skipped.pictures }, skipped.pictures));
  if (skipped.effects > 0) parts.push(t("posters.svg.effects", { count: skipped.effects }, skipped.effects));
  if (skipped.other > 0) parts.push(t("posters.svg.other", { count: skipped.other }, skipped.other));
  return parts.join(", ");
}

function applyAddedShapes(open: OpenDesign, added: DesignSvgAdded, addedKey: string, leftOutKey: string): void {
  open.state = added.state;
  const created = added.state.created[0];
  if (created !== undefined) setSelection(open, [created]);
  ui.picker = null;
  syncPictures(open);
  const left = leftOutText(added.skipped);
  ui.live = left ? t(leftOutKey, { things: left }) : t(addedKey);
  if (left) setNotice("amber", ui.live);
}

/** Opens a drawing file as one group of shapes. A refusal keeps the window open with the reason beside the list. */
export function addChosenDrawing(fileId: string): Promise<void> {
  return run(async () => {
    const open = ui.open;
    if (!open) return;
    if (!(await flushDraft())) return;
    let added: DesignSvgAdded;
    try {
      added = await designApi.addSvg(open.sessionId, fileId);
    } catch (err) {
      if (ui.picker) ui.picker.error = postersError(err);
      else throw err;
      return;
    }
    applyAddedShapes(open, added, "posters.svg.added", "posters.svg.addedLeftOut");
  });
}

/** Traces a picture into one group of editable shapes. Keeps the picker open with a plain message if refused. */
export function traceChosenPicture(fileId: string, mode: TraceMode): Promise<void> {
  return run(async () => {
    const open = ui.open;
    if (!open) return;
    if (!(await flushDraft())) return;
    ui.tracing = true;
    if (ui.picker) {
      ui.picker.busy = true;
      ui.picker.error = null;
    }
    redraw();
    let added: DesignSvgAdded;
    try {
      added = await designApi.tracePicture(open.sessionId, fileId, mode);
    } catch (err) {
      if (ui.picker) ui.picker.error = postersError(err);
      else throw err;
      return;
    } finally {
      ui.tracing = false;
      if (ui.picker) ui.picker.busy = false;
    }
    applyAddedShapes(open, added, "posters.trace.added", "posters.trace.addedLeftOut");
  });
}

export function addChosenPicture(pictureId: string, alt: string): Promise<void> {
  return run(async () => {
    const open = ui.open;
    if (!open) return;
    if (!(await flushDraft())) return;
    const beforeIds = new Set(open.state.items.map((v) => v.item.id));
    open.state = await designApi.addPicture(open.sessionId, pictureId, alt);
    const added = open.state.items.find((v) => !beforeIds.has(v.item.id));
    if (added) setSelection(open, [added.item.id]);
    ui.picker = null;
    syncPictures(open);
    ui.live = t("posters.live.added");
  });
}

export async function loadList(): Promise<void> {
  const project = state.activeProject;
  if (!project || ui.loadingList) return;
  ui.loadingList = true;
  ui.projectId = project.id;
  try {
    const [rows, pictures] = await Promise.all([
      designApi.list(project.id),
      designApi.listPictures(project.id).catch(() => [] as PictureRow[]),
    ]);
    if (state.activeProject?.id === project.id) {
      ui.rows = rows;
      ui.pictures = pictures;
      ui.listError = null;
    }
  } catch (err) {
    ui.rows = [];
    ui.listError = postersError(err);
  } finally {
    ui.loadingList = false;
  }
  redraw();
}

function activateOpened(projectId: string, fileId: string, opened: Awaited<ReturnType<typeof designApi.open>>): void {
  ui.open = {
    sessionId: opened.sessionId,
    projectId,
    fileId,
    fileName: opened.fileName,
    state: opened.state,
    selectedId: null,
    selectedIds: [],
    recovered: opened.recovered,
    recoveryKeptAside: Boolean(opened.recoveryKeptAside),
    itemDraft: null,
    titleDraft: null,
    zoom: 1,
    panX: 0,
    panY: 0,
    tool: "select",
    panelTab: "edit",
    editingPathId: null,
    croppingId: null,
  };
  ui.picker = null;
  ui.bulk = null;
  syncPictures(ui.open);
}

let leaveRefused: string | null = null;

/** True when the open design may be left. A second try drops an edit that cannot be kept, so nobody gets stuck. */
async function readyToLeave(open: OpenDesign): Promise<boolean> {
  if (await flushDraft()) {
    leaveRefused = null;
    return true;
  }
  if (leaveRefused !== open.sessionId) {
    leaveRefused = open.sessionId;
    setNotice("amber", t("posters.closeAgain"));
    return false;
  }
  leaveRefused = null;
  open.itemDraft = null;
  open.titleDraft = null;
  return true;
}

export function openDesign(fileId: string): Promise<void> {
  return run(async () => {
    const project = state.activeProject;
    if (!project) return;
    if (ui.open) {
      if (!(await readyToLeave(ui.open))) return;
      cancelPdf();
      await designApi.close(ui.open.sessionId);
      ui.open = null;
      clearPictures();
    }
    const opened = await designApi.open(project.id, fileId);
    ui.pictures = await designApi.listPictures(project.id).catch(() => ui.pictures);
    activateOpened(project.id, fileId, opened);
  });
}

export function createDesign(): Promise<void> {
  return run(async () => {
    const project = state.activeProject;
    if (!project || ui.open) return;
    ui.formError = null;
    const title = ui.newTitle.trim();
    if (!title) {
      ui.formError = t("posters.error.bad-title");
      return;
    }
    let file;
    try {
      file = await designApi.create(project.id, title, ui.newTemplate);
    } catch (err) {
      ui.formError = postersError(err);
      return;
    }
    ui.newTitle = "";
    await refreshProjectData().catch(() => undefined);
    ui.rows = await designApi.list(project.id).catch(() => ui.rows);
    const opened = await designApi.open(project.id, file.id);
    activateOpened(project.id, file.id, opened);
  });
}

export function closeDesign(): Promise<void> {
  return run(async () => {
    const open = ui.open;
    if (!open) return;
    if (!(await readyToLeave(open))) return;
    cancelPdf();
    await designApi.close(open.sessionId);
    ui.open = null;
    ui.picker = null;
    ui.bulk = null;
    clearPictures();
    ui.rows = null;
    ui.focusKey = null;
    void loadList();
  });
}

registerCloseFlusher(() => run(async () => void (await flushDraft())));

export function saveDesign(): Promise<void> {
  return run(async () => {
    const open = ui.open;
    if (!open) return;
    if (!(await flushDraft())) return;
    const saved = await designApi.save(open.sessionId);
    open.state = await designApi.state(open.sessionId);
    await refreshProjectData().catch(() => undefined);
    setNotice("green", t("posters.saved", { name: saved.name }));
  });
}

export function checkProject(): void {
  const project = state.activeProject;
  if (ui.open && ui.open.projectId !== project?.id) {
    const id = ui.open.sessionId;
    cancelPdf();
    ui.open = null;
    ui.picker = null;
    ui.bulk = null;
    clearPictures();
    void designApi.close(id).catch(() => undefined);
  }
  if (ui.projectId !== (project?.id ?? null)) {
    ui.projectId = project?.id ?? null;
    ui.rows = null;
    ui.listError = null;
    ui.pictures = [];
    ui.formError = null;
  }
}
