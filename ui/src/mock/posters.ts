// Browser stand-in for every design_* command, including sample designs, pictures and tables.
import { pageDimensions } from "../screens/posters/colours.js";
import type {
  Colour,
  DesignCommand,
  DesignOpened,
  DesignRow,
  DesignState,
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

/** The browser stand-in keeps one page, in the version 1 shape. The real service holds several pages. */
interface Design {
  version: number;
  title: string;
  size: PageSize;
  landscape: boolean;
  background: Colour;
  items: Item[];
}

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

function stateOf(open: OpenSession): DesignState {
  const { width, height } = pageDimensions(open.design.size, open.design.landscape);
  const picIds = [...new Set(open.design.items.filter((i) => i.kind === "picture").map((i) => i.pictureId))];
  return {
    title: open.design.title,
    pages: [{ id: 1, name: "", size: open.design.size, landscape: open.design.landscape }],
    page: 1,
    created: [],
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

function getSession(id: unknown): OpenSession {
  const s = sessions.get(String(id));
  if (!s) fail("not-found", "That design session is no longer open.");
  return s;
}

function applyCmd(design: Design, cmd: DesignCommand): void {
  switch (cmd.kind) {
    case "addItem": {
      if (design.items.length >= MAX_ITEMS) fail("too-big", "Too many items on one page.");
      const nextId = Math.max(0, ...design.items.map((i) => i.id)) + 1;
      design.items.push({ ...copy(cmd.item), id: nextId });
      return;
    }
    case "setItem": {
      const idx = design.items.findIndex((i) => i.id === cmd.id);
      if (idx < 0) fail("no-such-item", "That item is no longer on the page.");
      design.items[idx] = { ...copy(cmd.item), id: cmd.id };
      return;
    }
    case "removeItem": {
      const idx = design.items.findIndex((i) => i.id === cmd.id);
      if (idx < 0) fail("no-such-item", "That item is no longer on the page.");
      design.items.splice(idx, 1);
      return;
    }
    case "copyItem": {
      if (design.items.length >= MAX_ITEMS) fail("too-big", "Too many items on one page.");
      const src = design.items.find((i) => i.id === cmd.id);
      if (!src) fail("no-such-item", "That item is no longer on the page.");
      const nextId = Math.max(0, ...design.items.map((i) => i.id)) + 1;
      design.items.push({ ...copy(src), id: nextId, x: src.x + 50, y: src.y + 50 });
      return;
    }
    case "orderItem": {
      const idx = design.items.findIndex((i) => i.id === cmd.id);
      if (idx < 0) fail("no-such-item", "That item is no longer on the page.");
      const [item] = design.items.splice(idx, 1);
      if (cmd.to === "front") design.items.push(item);
      else if (cmd.to === "back") design.items.unshift(item);
      else if (cmd.to === "forward") design.items.splice(Math.min(design.items.length, idx + 1), 0, item);
      else design.items.splice(Math.max(0, idx - 1), 0, item);
      return;
    }
    case "moveItems": {
      const idSet = new Set(cmd.ids);
      const shift = (item: Item): void => {
        if (item.locked) fail("locked", "Unlock that item before changing it.");
        item.x += cmd.dx;
        item.y += cmd.dy;
        if (item.kind === "group") {
          for (const ch of item.children) shift(ch);
        }
      };
      for (const item of design.items) {
        if (idSet.has(item.id)) shift(item);
      }
      return;
    }
    case "setPage": {
      design.size = cmd.size;
      design.landscape = cmd.size === "square" ? false : cmd.landscape;
      design.background = cmd.background;
      return;
    }
    case "setTitle": {
      const trimmed = cmd.title.trim();
      if (!trimmed || trimmed.length > MAX_TITLE) fail("bad-title", "Invalid title.");
      design.title = trimmed;
      return;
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
    applyCmd(open.design, args.command as DesignCommand);
    open.undo.push(before);
    if (open.undo.length > MAX_UNDO) open.undo.shift();
    open.redo = [];
    open.unsaved = true;
    return stateOf(open);
  },

  design_select_page: (args): DesignState => {
    const open = getSession(args.sessionId);
    if (Number(args.page) !== 1) fail("no-such-page", "That page does not exist.");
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
    designs.set(id, { name, design: copy(open.design) });
    open.unsaved = false;
    return { id, name };
  },

  design_save_picture: (args): SavedDesignFile => {
    const open = getSession(args.sessionId);
    const base = open.fileName.replace(/\.khdesign$/i, "");
    return { id: `png-${seq++}`, name: `${base}.png` };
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
    if (job.added >= job.pages || typeof args.dataBase64 !== "string" || args.dataBase64 === "") {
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
