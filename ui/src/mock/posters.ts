// Browser stand-in for every design_* command, including sample designs, pictures and tables.
import { pageDimensions } from "../screens/posters/colours.js";
import type {
  Colour,
  DesignCommand,
  DesignOpened,
  DesignRow,
  DesignState,
  DesignSvgAdded,
  DesignTable,
  Item,
  PageSize,
  PictureData,
  PictureRow,
  SavedDesignFile,
  Template,
} from "../screens/posters/types.js";
import type { MockHandlers } from "./types.js";

const MAX_OPEN = 3;
const MAX_ITEMS = 200;
const MAX_UNDO = 100;
const MAX_TITLE = 120;

// Tiny valid 1x1 green PNG for browser preview picture rendering.
const SAMPLE_PNG_BASE64 =
  "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==";

interface StoredPage {
  id: number;
  name: string;
  size: PageSize;
  landscape: boolean;
  background: Colour;
  items: Item[];
}

/**
 * The fields at the top describe the page on show, so the item commands below work on them as they are.
 * `pages` holds every page; the entry of the page on show is out of date until `syncPages` runs.
 */
interface Design {
  version: number;
  title: string;
  size: PageSize;
  landscape: boolean;
  background: Colour;
  items: Item[];
  pages?: StoredPage[];
  pageId?: number;
}

const MAX_PAGES = 50;

interface OpenSession {
  projectId: string;
  fileId: string;
  fileName: string;
  design: Design;
  undo: Design[];
  redo: Design[];
  unsaved: boolean;
}

const designs = new Map<string, { name: string; design: Design }>();
const sessions = new Map<string, OpenSession>();
let seq = 1;
const MOCK_MAX_PDF_PAGES = 500;
/** Pages announced and pages added, for the PDF being made in each session. */
const savedPdfs = new Set<string>();
const pdfJobs = new Map<string, { pages: number; added: number }>();

function copy<T>(value: T): T {
  return JSON.parse(JSON.stringify(value)) as T;
}

function fail(code: string, message: string): never {
  throw { code, message };
}

function makeTemplate(title: string, template: Template): Design {
  if (template === "certificate") {
    return {
      version: 1,
      title,
      size: "a4",
      landscape: true,
      background: "white",
      items: [
        { id: 1, kind: "rect", x: 100, y: 100, w: 2770, h: 1900, fill: "greenLight", stroke: "greenDark", strokeWidth: 24 },
        { id: 2, kind: "text", x: 240, y: 260, w: 2490, h: 220, text: "CERTIFICATE OF COMPLETION", size: 130, bold: true, align: "center", color: "greenDark" },
        { id: 3, kind: "text", x: 340, y: 600, w: 2290, h: 120, text: "Presented to", size: 80, bold: false, align: "center", color: "grey" },
        { id: 4, kind: "text", x: 240, y: 800, w: 2490, h: 260, text: "{Name}", size: 170, bold: true, align: "center", color: "black" },
        { id: 5, kind: "line", x: 640, y: 1120, w: 1690, h: 0, color: "green", strokeWidth: 14, flip: false },
        { id: 6, kind: "text", x: 340, y: 1220, w: 2290, h: 200, text: "For completing {Course} on {Date}", size: 85, bold: false, align: "center", color: "grey" },
      ],
    };
  }
  if (template === "flyer") {
    return {
      version: 1,
      title,
      size: "a5",
      landscape: false,
      background: "white",
      items: [
        { id: 1, kind: "rect", x: 0, y: 0, w: 1480, h: 460, fill: "green", stroke: null, strokeWidth: 0 },
        { id: 2, kind: "text", x: 120, y: 130, w: 1240, h: 220, text: title, size: 120, bold: true, align: "center", color: "white" },
        { id: 3, kind: "text", x: 120, y: 600, w: 1240, h: 600, text: "When: Saturday 9:00 AM\nWhere: Community Hall\nBring a friend!", size: 85, bold: false, align: "left", color: "black" },
      ],
    };
  }
  if (template === "social") {
    return {
      version: 1,
      title,
      size: "square",
      landscape: false,
      background: "greenLight",
      items: [
        { id: 1, kind: "ellipse", x: 1350, y: -150, w: 800, h: 800, fill: "yellow", stroke: null, strokeWidth: 0 },
        { id: 2, kind: "text", x: 160, y: 640, w: 1680, h: 420, text: title, size: 160, bold: true, align: "center", color: "greenDark" },
        { id: 3, kind: "text", x: 240, y: 1180, w: 1520, h: 220, text: "Share your news in clear, bold words.", size: 90, bold: false, align: "center", color: "grey" },
      ],
    };
  }
  if (template === "poster") {
    return {
      version: 1,
      title,
      size: "a4",
      landscape: false,
      background: "white",
      items: [
        { id: 1, kind: "rect", x: 0, y: 0, w: 2100, h: 680, fill: "greenDark", stroke: null, strokeWidth: 0 },
        { id: 2, kind: "text", x: 140, y: 180, w: 1820, h: 360, text: title, size: 160, bold: true, align: "center", color: "white" },
        { id: 3, kind: "rect", x: 140, y: 840, w: 1820, h: 220, fill: "yellow", stroke: null, strokeWidth: 0 },
        { id: 4, kind: "text", x: 180, y: 890, w: 1740, h: 140, text: "Saturday 14 December  9:00 AM", size: 95, bold: true, align: "center", color: "black" },
        { id: 5, kind: "text", x: 160, y: 1220, w: 1780, h: 900, text: "Fresh produce, local crafts and community notices.\n\nCentral Market Square\nEveryone welcome.", size: 90, bold: false, align: "left", color: "grey" },
      ],
    };
  }
  return { version: 1, title, size: "a4", landscape: false, background: "white", items: [] };
}

designs.set("des-poster", {
  name: "Market day poster.khdesign",
  design: makeTemplate("Market Day Poster", "poster"),
});
designs.set("des-cert", {
  name: "Training certificate.khdesign",
  design: makeTemplate("Training Certificate", "certificate"),
});

const MOCK_PICTURES: PictureRow[] = [
  { id: "pic-stall", name: "market_stall.png", sizeBytes: 184_200 },
  { id: "pic-logo", name: "coop_badge.png", sizeBytes: 42_500 },
];

function stateOf(open: OpenSession, created: number[] = []): DesignState {
  const { width, height } = pageDimensions(open.design.size, open.design.landscape);
  const picIds: string[] = [];
  const collectPics = (list: Item[]): void => {
    for (const i of list) {
      if (i.kind === "picture" && !picIds.includes(i.pictureId)) picIds.push(i.pictureId);
      else if (i.kind === "group") collectPics(i.children);
    }
  };
  collectPics(open.design.items);
  return {
    title: open.design.title,
    pages: syncPages(open.design).map((p) => ({ id: p.id, name: p.name, size: p.size, landscape: p.landscape })),
    page: open.design.pageId ?? 1,
    created,
    size: open.design.size,
    landscape: open.design.landscape,
    background: open.design.background,
    width,
    height,
    items: open.design.items.map((item) => ({ item: copy(item), pictureMissing: false })),
    canUndo: open.undo.length > 0,
    canRedo: open.redo.length > 0,
    unsaved: open.unsaved,
    journalFailed: false,
    pictures: picIds.map((id) => ({ id, width: 640, height: 480, kind: "png" })),
  };
}

function syncPages(design: Design): StoredPage[] {
  const pageId = design.pageId ?? 1;
  design.pageId = pageId;
  const pages = (design.pages ??= [
    { id: pageId, name: "", size: design.size, landscape: design.landscape, background: design.background, items: [] },
  ]);
  const shown = pages.find((p) => p.id === pageId);
  if (shown) {
    shown.size = design.size;
    shown.landscape = design.landscape;
    shown.background = design.background;
    shown.items = design.items;
  }
  return pages;
}

function showStoredPage(design: Design, page: StoredPage): void {
  design.pageId = page.id;
  design.size = page.size;
  design.landscape = page.landscape;
  design.background = page.background;
  design.items = page.items;
}

function allItemIds(pages: StoredPage[]): number {
  return Math.max(0, ...pages.map((p) => maxItemId(p.items)));
}

/** Gives every item in a copied page a new id, and returns the largest id now used. */
function renumber(list: Item[], next: number): number {
  let id = next;
  for (const item of list) {
    id += 1;
    item.id = id;
    if (item.kind === "group") id = renumber(item.children, id);
  }
  return id;
}

function pageCommand(design: Design, cmd: DesignCommand): number[] | null {
  const pages = syncPages(design);
  switch (cmd.kind) {
    case "addPage": {
      if (pages.length >= MAX_PAGES) fail("too-big", "A design can have 50 pages.");
      const id = Math.max(...pages.map((p) => p.id)) + 1;
      const page: StoredPage = { id, name: "", size: cmd.size, landscape: cmd.size === "square" ? false : cmd.landscape, background: cmd.background, items: [] };
      const after = pages.findIndex((p) => p.id === cmd.after);
      pages.splice(after >= 0 ? after + 1 : pages.length, 0, page);
      showStoredPage(design, page);
      return [id];
    }
    case "duplicatePage": {
      if (pages.length >= MAX_PAGES) fail("too-big", "A design can have 50 pages.");
      const from = pages.find((p) => p.id === cmd.page);
      if (!from) fail("no-such-page", "That page does not exist.");
      const id = Math.max(...pages.map((p) => p.id)) + 1;
      const page: StoredPage = { ...copy(from), id };
      renumber(page.items, allItemIds(pages));
      pages.splice(pages.indexOf(from) + 1, 0, page);
      showStoredPage(design, page);
      return [id];
    }
    case "removePage": {
      const index = pages.findIndex((p) => p.id === cmd.page);
      if (index < 0) fail("no-such-page", "That page does not exist.");
      if (pages.length < 2) fail("last-page", "A design needs at least one page.");
      pages.splice(index, 1);
      if (cmd.page === design.pageId) showStoredPage(design, pages[Math.min(index, pages.length - 1)]);
      return [];
    }
    case "movePage": {
      const index = pages.findIndex((p) => p.id === cmd.page);
      if (index < 0 || cmd.to < 0 || cmd.to >= pages.length) fail("no-such-page", "That page does not exist.");
      const [moved] = pages.splice(index, 1);
      pages.splice(cmd.to, 0, moved);
      return [];
    }
    default:
      return null;
  }
}

function maxItemId(list: Item[]): number {
  let max = 0;
  for (const i of list) {
    if (i.id > max) max = i.id;
    if (i.kind === "group") max = Math.max(max, maxItemId(i.children));
  }
  return max;
}

function normalizePath(item: Extract<Item, { kind: "path" }>): void {
  let minX = Infinity;
  let minY = Infinity;
  let maxX = -Infinity;
  let maxY = -Infinity;
  const pt = (x: number, y: number): void => {
    const px = item.x * 10 + x;
    const py = item.y * 10 + y;
    if (px < minX) minX = px;
    if (py < minY) minY = py;
    if (px > maxX) maxX = px;
    if (py > maxY) maxY = py;
  };
  for (const sub of item.subpaths) {
    pt(sub.start[0], sub.start[1]);
    for (const seg of sub.segments) {
      if (seg.length === 2) pt(seg[0], seg[1]);
      else {
        pt(seg[0], seg[1]);
        pt(seg[2], seg[3]);
        pt(seg[4], seg[5]);
      }
    }
  }
  if (!Number.isFinite(minX)) return;
  const nx = Math.floor(minX / 10);
  const ny = Math.floor(minY / 10);
  const nw = Math.max(1, Math.ceil(maxX / 10) - nx);
  const nh = Math.max(1, Math.ceil(maxY / 10) - ny);
  const shiftX = (item.x - nx) * 10;
  const shiftY = (item.y - ny) * 10;
  item.x = nx;
  item.y = ny;
  item.w = nw;
  item.h = nh;
  for (const sub of item.subpaths) {
    sub.start = [Math.round(sub.start[0] + shiftX), Math.round(sub.start[1] + shiftY)];
    sub.segments = sub.segments.map((seg) =>
      seg.length === 2
        ? [Math.round(seg[0] + shiftX), Math.round(seg[1] + shiftY)]
        : [
            Math.round(seg[0] + shiftX),
            Math.round(seg[1] + shiftY),
            Math.round(seg[2] + shiftX),
            Math.round(seg[3] + shiftY),
            Math.round(seg[4] + shiftX),
            Math.round(seg[5] + shiftY),
          ],
    );
  }
}

function groupBounds(children: Item[]): { x: number; y: number; w: number; h: number } {
  let minX = Infinity;
  let minY = Infinity;
  let maxX = -Infinity;
  let maxY = -Infinity;
  for (const c of children) {
    if (c.x < minX) minX = c.x;
    if (c.y < minY) minY = c.y;
    if (c.x + c.w > maxX) maxX = c.x + c.w;
    if (c.y + c.h > maxY) maxY = c.y + c.h;
  }
  if (!Number.isFinite(minX)) return { x: 0, y: 0, w: 1, h: 1 };
  return { x: minX, y: minY, w: Math.max(1, maxX - minX), h: Math.max(1, maxY - minY) };
}

function visitItem(list: Item[], id: number, fn: (item: Item, arr: Item[], idx: number) => void): boolean {
  for (let i = 0; i < list.length; i++) {
    const item = list[i];
    if (item.id === id) {
      fn(item, list, i);
      return true;
    }
    if (item.kind === "group" && visitItem(item.children, id, fn)) {
      const b = groupBounds(item.children);
      item.x = b.x;
      item.y = b.y;
      item.w = b.w;
      item.h = b.h;
      return true;
    }
  }
  return false;
}

function shiftItem(item: Item, dx: number, dy: number): void {
  if (item.locked) fail("locked", "Unlock that item before changing it.");
  item.x += dx;
  item.y += dy;
  if (item.kind === "group") {
    for (const ch of item.children) shiftItem(ch, dx, dy);
  }
}

function getSession(id: unknown): OpenSession {
  const s = sessions.get(String(id));
  if (!s) fail("not-found", "That design session is no longer open.");
  return s;
}

function applyCmd(design: Design, cmd: DesignCommand): number[] {
  const { width: pageW, height: pageH } = pageDimensions(design.size, design.landscape);
  switch (cmd.kind) {
    case "addItem": {
      if (design.items.length >= MAX_ITEMS) fail("too-big", "Too many items on one page.");
      const nextId = maxItemId(design.items) + 1;
      const item = { ...copy(cmd.item), id: nextId } as Item;
      if (item.kind === "path") normalizePath(item);
      design.items.push(item);
      return [nextId];
    }
    case "setItem": {
      const ok = visitItem(design.items, cmd.id, (_old, arr, idx) => {
        if (arr[idx].locked) fail("locked", "Unlock that item before changing it.");
        const next = { ...copy(cmd.item), id: cmd.id } as Item;
        if (next.kind === "path") normalizePath(next);
        arr[idx] = next;
      });
      if (!ok) fail("no-such-item", "That item is no longer on the page.");
      return [];
    }
    case "removeItem": {
      const ok = visitItem(design.items, cmd.id, (item, arr, idx) => {
        if (item.locked) fail("locked", "Unlock that item before changing it.");
        arr.splice(idx, 1);
      });
      if (!ok) fail("no-such-item", "That item is no longer on the page.");
      return [];
    }
    case "removeItems": {
      for (const id of cmd.ids) {
        visitItem(design.items, id, (item, arr, idx) => {
          if (item.locked) fail("locked", "Unlock that item before changing it.");
          arr.splice(idx, 1);
        });
      }
      return [];
    }
    case "copyItem": {
      if (design.items.length >= MAX_ITEMS) fail("too-big", "Too many items on one page.");
      let createdId = 0;
      const ok = visitItem(design.items, cmd.id, (src, arr) => {
        let nextId = maxItemId(design.items) + 1;
        const reId = (item: Item): Item => {
          const id = nextId++;
          if (item.kind === "group") return { ...item, id, children: item.children.map(reId) };
          return { ...item, id };
        };
        const dup = reId(copy(src));
        shiftItem(dup, 50, 50);
        createdId = dup.id;
        arr.push(dup);
      });
      if (!ok) fail("no-such-item", "That item is no longer on the page.");
      return [createdId];
    }
    case "orderItem": {
      const ok = visitItem(design.items, cmd.id, (item, arr, idx) => {
        if (item.locked) fail("locked", "Unlock that item before changing it.");
        arr.splice(idx, 1);
        if (cmd.to === "front") arr.push(item);
        else if (cmd.to === "back") arr.unshift(item);
        else if (cmd.to === "forward") arr.splice(Math.min(arr.length, idx + 1), 0, item);
        else arr.splice(Math.max(0, idx - 1), 0, item);
      });
      if (!ok) fail("no-such-item", "That item is no longer on the page.");
      return [];
    }
    case "orderItems": {
      const idSet = new Set(cmd.ids);
      const moving = design.items.filter((i) => idSet.has(i.id));
      for (const m of moving) if (m.locked) fail("locked", "Unlock that item before changing it.");
      const rest = design.items.filter((i) => !idSet.has(i.id));
      if (cmd.to === "front") design.items = [...rest, ...moving];
      else if (cmd.to === "back") design.items = [...moving, ...rest];
      else if (cmd.to === "forward") {
        for (let i = design.items.length - 2; i >= 0; i--) {
          if (idSet.has(design.items[i].id) && !idSet.has(design.items[i + 1].id)) {
            [design.items[i], design.items[i + 1]] = [design.items[i + 1], design.items[i]];
          }
        }
      } else {
        for (let i = 1; i < design.items.length; i++) {
          if (idSet.has(design.items[i].id) && !idSet.has(design.items[i - 1].id)) {
            [design.items[i], design.items[i - 1]] = [design.items[i - 1], design.items[i]];
          }
        }
      }
      return [];
    }
    case "moveItems": {
      for (const id of cmd.ids) {
        visitItem(design.items, id, (item) => shiftItem(item, cmd.dx, cmd.dy));
      }
      return [];
    }
    case "rotateItems": {
      for (const id of cmd.ids) {
        visitItem(design.items, id, (item) => {
          if (item.locked) fail("locked", "Unlock that item before changing it.");
          item.rotation = (((item.rotation ?? 0) + cmd.by) % 3600 + 3600) % 3600;
        });
      }
      return [];
    }
    case "setItemProps": {
      for (const id of cmd.ids) {
        const ok = visitItem(design.items, id, (item) => {
          if (cmd.rotation !== undefined && cmd.rotation !== null) {
            if (item.locked) fail("locked", "Unlock that item before changing it.");
            item.rotation = ((Math.round(cmd.rotation) % 3600) + 3600) % 3600;
          }
          if (cmd.name !== undefined && cmd.name !== null) item.name = cmd.name;
          if (cmd.hidden !== undefined && cmd.hidden !== null) item.hidden = cmd.hidden;
          if (cmd.locked !== undefined && cmd.locked !== null) item.locked = cmd.locked;
        });
        if (!ok) fail("no-such-item", "That item is no longer on the page.");
      }
      return [];
    }
    case "groupItems": {
      const idSet = new Set(cmd.ids);
      const picked = design.items.filter((i) => idSet.has(i.id));
      if (picked.length === 0) fail("bad-command", "Choose at least one item to group.");
      for (const p of picked) if (p.locked) fail("locked", "Unlock that item before changing it.");
      const lastIdx = design.items.reduce((acc, item, i) => (idSet.has(item.id) ? i : acc), 0);
      const beforeCount = design.items.slice(0, lastIdx + 1).filter((i) => !idSet.has(i.id)).length;
      const rest = design.items.filter((i) => !idSet.has(i.id));
      const b = groupBounds(picked);
      const gid = maxItemId(design.items) + 1;
      const grp: Item = { id: gid, kind: "group", x: b.x, y: b.y, w: b.w, h: b.h, children: picked };
      rest.splice(beforeCount, 0, grp);
      design.items = rest;
      return [gid];
    }
    case "ungroupItems": {
      const idSet = new Set(cmd.ids);
      const out: Item[] = [];
      const created: number[] = [];
      for (const item of design.items) {
        if (idSet.has(item.id) && item.kind === "group") {
          if (item.locked) fail("locked", "Unlock that item before changing it.");
          const rot = item.rotation ?? 0;
          for (const child of item.children) {
            if (rot) child.rotation = (((child.rotation ?? 0) + rot) % 3600 + 3600) % 3600;
            out.push(child);
            created.push(child.id);
          }
        } else {
          out.push(item);
        }
      }
      design.items = out;
      return created;
    }
    case "alignItems": {
      const idSet = new Set(cmd.ids);
      const picked = design.items.filter((i) => idSet.has(i.id));
      if (picked.length === 0) return [];
      for (const p of picked) if (p.locked) fail("locked", "Unlock that item before changing it.");
      const box = cmd.to === "page" ? { x: 0, y: 0, w: pageW, h: pageH } : groupBounds(picked);
      for (const item of picked) {
        let dx = 0;
        let dy = 0;
        if (cmd.edge === "left") dx = box.x - item.x;
        else if (cmd.edge === "centerX") dx = Math.round(box.x + box.w / 2 - (item.x + item.w / 2));
        else if (cmd.edge === "right") dx = box.x + box.w - (item.x + item.w);
        else if (cmd.edge === "top") dy = box.y - item.y;
        else if (cmd.edge === "centerY") dy = Math.round(box.y + box.h / 2 - (item.y + item.h / 2));
        else if (cmd.edge === "bottom") dy = box.y + box.h - (item.y + item.h);
        shiftItem(item, dx, dy);
      }
      return [];
    }
    case "distributeItems": {
      const idSet = new Set(cmd.ids);
      const picked = design.items.filter((i) => idSet.has(i.id));
      if (picked.length < 3) fail("bad-command", "Choose three or more items to spread evenly.");
      for (const p of picked) if (p.locked) fail("locked", "Unlock that item before changing it.");
      if (cmd.axis === "horizontal") {
        picked.sort((a, b) => a.x - b.x);
        const first = picked[0];
        const last = picked[picked.length - 1];
        const totalW = picked.reduce((s, i) => s + i.w, 0);
        const gap = (last.x + last.w - first.x - totalW) / (picked.length - 1);
        let cursor = first.x + first.w + gap;
        for (let i = 1; i < picked.length - 1; i++) {
          shiftItem(picked[i], Math.round(cursor) - picked[i].x, 0);
          cursor += picked[i].w + gap;
        }
      } else {
        picked.sort((a, b) => a.y - b.y);
        const first = picked[0];
        const last = picked[picked.length - 1];
        const totalH = picked.reduce((s, i) => s + i.h, 0);
        const gap = (last.y + last.h - first.y - totalH) / (picked.length - 1);
        let cursor = first.y + first.h + gap;
        for (let i = 1; i < picked.length - 1; i++) {
          shiftItem(picked[i], 0, Math.round(cursor) - picked[i].y);
          cursor += picked[i].h + gap;
        }
      }
      return [];
    }
    case "setPage": {
      design.size = cmd.size;
      design.landscape = cmd.size === "square" ? false : cmd.landscape;
      design.background = cmd.background;
      return [];
    }
    case "setTitle": {
      const trimmed = cmd.title.trim();
      if (!trimmed || trimmed.length > MAX_TITLE) fail("bad-title", "Invalid title.");
      design.title = trimmed;
      return [];
    }
    default:
      fail("bad-command", "The preview does not do that change yet.");
  }
}

export const postersHandlers: MockHandlers = {
  design_list: (): DesignRow[] =>
    [...designs.entries()].map(([id, entry]) => ({
      id,
      name: entry.name,
      sizeBytes: JSON.stringify(entry.design).length,
    })),

  design_list_pictures: (): PictureRow[] => [...MOCK_PICTURES],

  design_list_drawings: (): PictureRow[] => [{ id: "mock-logo-svg", name: "logo.svg", sizeBytes: 1200 }],

  design_create: (args): SavedDesignFile => {
    const title = String(args.title ?? "").trim();
    if (!title || title.length > MAX_TITLE || /[\\/:*?"<>|]/.test(title)) {
      fail("bad-title", "Please enter a valid title.");
    }
    const template = (args.template as Template) || "blank";
    let name = `${title}.khdesign`;
    let n = 2;
    const existing = new Set([...designs.values()].map((d) => d.name.toLowerCase()));
    while (existing.has(name.toLowerCase())) {
      name = `${title} ${n}.khdesign`;
      n += 1;
    }
    const id = `des-${seq++}`;
    designs.set(id, { name, design: makeTemplate(title, template) });
    return { id, name };
  },

  design_open: (args): DesignOpened => {
    const fileId = String(args.fileId ?? "");
    const projectId = String(args.projectId ?? "");
    for (const s of sessions.values()) {
      if (s.fileId === fileId) fail("already-open", "That design is already open.");
    }
    if (sessions.size >= MAX_OPEN) fail("too-many-open", "Close another design first.");
    const entry = designs.get(fileId);
    if (!entry) fail("not-found", "Design not found.");
    const sessionId = `ds-${seq++}`;
    const open: OpenSession = {
      projectId,
      fileId,
      fileName: entry.name,
      design: copy(entry.design),
      undo: [],
      redo: [],
      unsaved: false,
    };
    sessions.set(sessionId, open);
    return {
      sessionId,
      fileName: open.fileName,
      recovered: false,
      recoveryKeptAside: false,
      state: stateOf(open),
    };
  },

  design_close: (args): void => {
    sessions.delete(String(args.sessionId ?? ""));
    pdfJobs.delete(String(args.sessionId ?? ""));
  },

  design_state: (args): DesignState => stateOf(getSession(args.sessionId)),

  design_apply: (args): DesignState => {
    const open = getSession(args.sessionId);
    const before = copy(open.design);
    const command = args.command as DesignCommand;
    const created = pageCommand(open.design, command) ?? applyCmd(open.design, command);
    open.undo.push(before);
    if (open.undo.length > MAX_UNDO) open.undo.shift();
    open.redo = [];
    open.unsaved = true;
    return stateOf(open, created);
  },

  design_select_page: (args): DesignState => {
    const open = getSession(args.sessionId);
    const page = syncPages(open.design).find((p) => p.id === Number(args.page));
    if (!page) fail("no-such-page", "That page does not exist.");
    showStoredPage(open.design, page);
    return stateOf(open);
  },

  design_undo: (args): DesignState => {
    const open = getSession(args.sessionId);
    const prev = open.undo.pop();
    if (prev) {
      open.redo.push(copy(open.design));
      open.design = prev;
      open.unsaved = true;
    }
    return stateOf(open);
  },

  design_redo: (args): DesignState => {
    const open = getSession(args.sessionId);
    const next = open.redo.pop();
    if (next) {
      open.undo.push(copy(open.design));
      open.design = next;
      open.unsaved = true;
    }
    return stateOf(open);
  },

  design_add_picture: (args): DesignState => {
    const open = getSession(args.sessionId);
    const pictureId = String(args.fileId ?? "");
    const alt = String(args.alt ?? "");
    const { width, height } = pageDimensions(open.design.size, open.design.landscape);
    const w = Math.round(width * 0.4);
    const h = Math.round(w * 0.75);
    const nextId = Math.max(0, ...open.design.items.map((i) => i.id)) + 1;
    const item: Item = {
      id: nextId,
      kind: "picture",
      x: Math.round((width - w) / 2),
      y: Math.round((height - h) / 2),
      w,
      h,
      pictureId,
      alt,
      fit: "contain",
    };
    open.undo.push(copy(open.design));
    if (open.undo.length > MAX_UNDO) open.undo.shift();
    open.redo = [];
    open.design.items.push(item);
    open.unsaved = true;
    return stateOf(open);
  },

  design_add_svg: (args): DesignSvgAdded => {
    const open = getSession(args.sessionId);
    const { width, height } = pageDimensions(open.design.size, open.design.landscape);
    const w = Math.round(width * 0.5);
    const h = Math.round(w / 2);
    const x = Math.round((width - w) / 2);
    const y = Math.round((height - h) / 2);
    const nextId = maxItemId(open.design.items) + 1;
    const shape: Item = {
      id: nextId + 1,
      kind: "path",
      x,
      y,
      w,
      h,
      fill: "green",
      stroke: null,
      strokeWidth: 0,
      subpaths: [
        {
          closed: true,
          start: [0, 0],
          segments: [[w * 10, 0], [w * 10, h * 10], [0, h * 10]],
        },
      ],
    };
    const group: Item = { id: nextId, kind: "group", x, y, w, h, name: "Drawing", children: [shape] };
    open.undo.push(copy(open.design));
    if (open.undo.length > MAX_UNDO) open.undo.shift();
    open.redo = [];
    open.design.items.push(group);
    open.unsaved = true;
    return { state: stateOf(open, [nextId]), skipped: { words: 1, pictures: 0, effects: 0, other: 0 } };
  },

  design_trace_picture: (args): DesignSvgAdded => {
    const open = getSession(args.sessionId);
    const { width, height } = pageDimensions(open.design.size, open.design.landscape);
    const w = Math.round(width * 0.5);
    const h = Math.round(w / 2);
    const x = Math.round((width - w) / 2);
    const y = Math.round((height - h) / 2);
    const nextId = maxItemId(open.design.items) + 1;
    const shape: Item = {
      id: nextId + 1,
      kind: "path",
      x,
      y,
      w,
      h,
      fill: "green",
      stroke: null,
      strokeWidth: 0,
      subpaths: [
        {
          closed: true,
          start: [0, 0],
          segments: [[w * 10, 0], [w * 10, h * 10], [0, h * 10]],
        },
      ],
    };
    const group: Item = { id: nextId, kind: "group", x, y, w, h, name: "Traced shapes", children: [shape] };
    open.undo.push(copy(open.design));
    if (open.undo.length > MAX_UNDO) open.undo.shift();
    open.redo = [];
    open.design.items.push(group);
    open.unsaved = true;
    return { state: stateOf(open, [nextId]), skipped: { words: 0, pictures: 0, effects: 0, other: 0 } };
  },

  design_picture_data: (): PictureData => ({
    mime: "image/png",
    base64: SAMPLE_PNG_BASE64,
  }),

  design_save: (args): SavedDesignFile => {
    const open = getSession(args.sessionId);
    const base = open.fileName.replace(/\.khdesign$/i, "");
    let name = `${base} (saved).khdesign`;
    let n = 2;
    const existing = new Set([...designs.values()].map((d) => d.name.toLowerCase()));
    while (existing.has(name.toLowerCase())) {
      name = `${base} (saved ${n}).khdesign`;
      n += 1;
    }
    const id = `des-saved-${seq++}`;
    syncPages(open.design);
    designs.set(id, { name, design: copy(open.design) });
    open.unsaved = false;
    return { id, name };
  },

  design_save_picture: (args): SavedDesignFile => {
    const open = getSession(args.sessionId);
    const base = open.fileName.replace(/\.khdesign$/i, "");
    return { id: `png-${seq++}`, name: `${base}.png` };
  },

  design_save_svg: (args): SavedDesignFile => {
    const open = getSession(args.sessionId);
    const svg = String(args.svg ?? "").trim();
    if (!svg.includes("<svg") || !svg.endsWith("</svg>")) {
      fail("bad-picture", "The SVG could not be made.");
    }
    const base = open.fileName.replace(/\.khdesign$/i, "");
    return { id: `svg-${seq++}`, name: `${base}.svg` };
  },

  design_pdf_begin: (args): void => {
    getSession(args.sessionId);
    const sid = String(args.sessionId);
    const pages = Number(args.pages);
    if (!Number.isInteger(pages) || pages < 1 || pages > MOCK_MAX_PDF_PAGES) {
      fail("too-big", "A PDF can have 1 to 500 pages.");
    }
    pdfJobs.set(sid, { pages, added: 0 });
  },

  design_pdf_page: (args): number => {
    getSession(args.sessionId);
    const sid = String(args.sessionId);
    const job = pdfJobs.get(sid);
    if (!job) fail("no-pdf", "There is no PDF being made. Start again.");
    const svg = typeof args.svg === "string" ? args.svg : "";
    const width = Number(args.width);
    const height = Number(args.height);
    if (
      job.added >= job.pages ||
      !svg.includes("<svg") ||
      !Number.isInteger(width) ||
      !Number.isInteger(height) ||
      width < 1 ||
      height < 1
    ) {
      pdfJobs.delete(sid);
      fail("bad-picture", "A page of the PDF could not be used. Try again.");
    }
    job.added += 1;
    return job.added;
  },

  design_pdf_finish: (args): SavedDesignFile => {
    const open = getSession(args.sessionId);
    const sid = String(args.sessionId);
    const job = pdfJobs.get(sid);
    if (!job) fail("no-pdf", "There is no PDF being made. Start again.");
    pdfJobs.delete(sid);
    if (job.added !== job.pages) {
      fail("pdf-incomplete", "Not every page was made, so no PDF was saved.");
    }
    const base = open.fileName.replace(/\.khdesign$/i, "");
    let name = `${base}.pdf`;
    for (let n = 2; savedPdfs.has(name.toLowerCase()); n += 1) name = `${base} ${n}.pdf`;
    savedPdfs.add(name.toLowerCase());
    return { id: `pdf-${seq++}`, name };
  },

  design_pdf_cancel: (args): void => {
    pdfJobs.delete(String(args.sessionId ?? ""));
  },

  design_table: (args): DesignTable => {
    const fileId = String(args.fileId ?? "");
    const sheet = args.sheet ? String(args.sheet) : null;
    if (fileId === "f-budget") {
      const sheets = ["Participants", "Mentors"];
      if (sheet === "Mentors") {
        return {
          columns: ["Name", "Course", "Date"],
          rows: [
            ["Grace Kato", "Market Pricing", "14 December 2026"],
            ["David Ouma", "Record Keeping", "14 December 2026"],
          ],
          truncated: false,
          sheets,
        };
      }
      return {
        columns: ["Name", "Course", "Date"],
        rows: [
          ["Amina Nsubuga", "Record Keeping", "14 December 2026"],
          ["Sam Okello", "Market Pricing", "14 December 2026"],
          ["", "Record Keeping", "14 December 2026"],
          ["Beatrice Namono with an unusually long ceremonial title for testing text overflow", "Record Keeping", "14 December 2026"],
        ],
        truncated: false,
        sheets,
      };
    }
    return {
      columns: ["Name", "Course", "Date"],
      rows: [
        ["Amina Nsubuga", "Record Keeping", "14 December 2026"],
        ["Sam Okello", "Market Pricing", "14 December 2026"],
        ["", "Market Pricing", "14 December 2026"],
      ],
      truncated: false,
      sheets: [],
    };
  },
};
