// Browser stand-in for the Slides commands, so a screen can be built without the desktop shell.
// It follows the same rules as the Rust side in the ways a screen can notice: error codes, caps,
// undo and redo, new versions beside the original, and files that are never overwritten.
import type {
  DeckOpened,
  DeckState,
  ExportView,
  PptxImportView,
  Slide,
  SlideCommand,
  SlideLayout,
  SlideView,
} from "../screens/slides/types.js";
import type { MockHandlers } from "./types.js";

const MAX_DECKS = 3;
const MAX_SLIDES = 200;
const MAX_UNDO = 100;
const MAX_TITLE = 120;
const MAX_TABLE_ROWS = 15;
const OVERFLOW_CHARS = 1200;

interface Deck {
  title: string;
  slides: Slide[];
}

interface Open {
  projectId: string;
  fileId: string;
  fileName: string;
  deck: Deck;
  undo: Deck[];
  redo: Deck[];
  unsaved: boolean;
}

const decks = new Map<string, { name: string; deck: Deck }>();
const sessions = new Map<string, Open>();
const extraFiles: { id: string; name: string }[] = [];
let counter = 0;

function fail(code: string, message: string): never {
  throw { code, message };
}

function blank(id: number, layout: SlideLayout): Slide {
  return { id, layout, title: "", body: [], right: [], table: [], picture: null, notes: "" };
}

function copy<T>(value: T): T {
  return JSON.parse(JSON.stringify(value)) as T;
}

function view(slide: Slide): SlideView {
  const chars = slide.body.join("").length + slide.right.join("").length;
  const overflow = chars > OVERFLOW_CHARS;
  return {
    slide: copy(slide),
    fit: { titlePt: slide.layout === "title" ? 48 : 36, bodyPt: overflow ? 16 : 28, overflow },
    pictureMissing: false,
  };
}

function stateOf(open: Open): DeckState {
  return {
    title: open.deck.title,
    slides: open.deck.slides.map(view),
    canUndo: open.undo.length > 0,
    canRedo: open.redo.length > 0,
    unsaved: open.unsaved,
    journalFailed: false,
    pictures: [...new Set(open.deck.slides.flatMap((s) => (s.picture ? [s.picture.id] : [])))].map(
      (id) => ({ id, width: 640, height: 480, kind: "png" as const }),
    ),
  };
}

function session(id: unknown): Open {
  const open = sessions.get(String(id));
  if (!open) fail("not-found", "That item could not be found.");
  return open;
}

function slot(deck: Deck, index: number): number {
  if (!Number.isInteger(index) || index < 0 || index >= deck.slides.length) {
    fail("no-such-slide", "That slide does not exist.");
  }
  return index;
}

function change(deck: Deck, command: SlideCommand): void {
  switch (command.kind) {
    case "addSlide": {
      if (deck.slides.length >= MAX_SLIDES) fail("too-big", "That is too much.");
      const at = Math.min(command.index ?? deck.slides.length, deck.slides.length);
      const id = Math.max(0, ...deck.slides.map((s) => s.id)) + 1;
      deck.slides.splice(at, 0, blank(id, command.layout));
      return;
    }
    case "removeSlide": {
      const at = slot(deck, command.index);
      if (deck.slides.length === 1) fail("last-slide", "A presentation needs at least one slide.");
      deck.slides.splice(at, 1);
      return;
    }
    case "copySlide": {
      const at = slot(deck, command.index);
      const id = Math.max(...deck.slides.map((s) => s.id)) + 1;
      deck.slides.splice(at + 1, 0, { ...copy(deck.slides[at]), id });
      return;
    }
    case "moveSlide": {
      const from = slot(deck, command.from);
      const to = slot(deck, command.to);
      const [moved] = deck.slides.splice(from, 1);
      deck.slides.splice(to, 0, moved);
      return;
    }
    case "setSlide": {
      const at = slot(deck, command.index);
      deck.slides[at] = { ...copy(command.slide), id: deck.slides[at].id };
      return;
    }
    case "setTitle":
      if (command.title.length > MAX_TITLE) fail("too-big", "That is too much.");
      deck.title = command.title;
  }
}

function nameFor(base: string, extension: string, taken: (name: string) => boolean): string {
  for (let n = 1; n < 1000; n += 1) {
    const name = n === 1 ? `${base}.${extension}` : `${base} ${n}.${extension}`;
    if (!taken(name)) return name;
  }
  return fail("too-many-copies", "Too many files share that name. Move some away and try again.");
}

function taken(name: string): boolean {
  return [...decks.values()].some((d) => d.name === name) || extraFiles.some((f) => f.name === name);
}

function sampleDeck(title: string): Deck {
  const first = blank(1, "title");
  first.title = title;
  return { title, slides: [first] };
}

function seed(): void {
  if (decks.size > 0) return;
  const deck = sampleDeck("Market day plan");
  const bullets = blank(2, "bullets");
  bullets.title = "What we will do";
  bullets.body = ["Count the stock", "Set the prices", "Open at eight"];
  deck.slides.push(bullets);
  decks.set("deck-market", { name: "Market day plan.khslides", deck });
}

function record(deck: Deck, fileName: string, unsaved: boolean, projectId: string, fileId: string): Open {
  return { projectId, fileId, fileName, deck: copy(deck), undo: [], redo: [], unsaved };
}

function mutate(open: Open, edit: (deck: Deck) => void): DeckState {
  const next = copy(open.deck);
  edit(next);
  open.undo.push(open.deck);
  if (open.undo.length > MAX_UNDO) open.undo.shift();
  open.deck = next;
  open.redo = [];
  open.unsaved = true;
  return stateOf(open);
}

export const slidesHandlers: MockHandlers = {
  slides_list: () => {
    seed();
    return [...decks.entries()].map(([id, d]) => ({ id, name: d.name, sizeBytes: 2_048 }));
  },
  slides_list_powerpoint: () => [
    { id: "ppt-budget", name: "Budget review.pptx", sizeBytes: 311_000 },
    { id: "ppt-old", name: "Old pitch.pptx", sizeBytes: 94_000 },
  ],
  slides_import_pptx: (args) => {
    seed();
    const fileId = String(args.fileId);
    const source = fileId === "ppt-budget" ? "Budget review" : fileId === "ppt-old" ? "Old pitch" : null;
    if (source === null) fail("not-found", "That item could not be found.");
    const name = nameFor(source, "khslides", taken);
    counter += 1;
    const id = `deck-import-${counter}`;
    decks.set(id, { name, deck: sampleDeck(source) });
    const report: PptxImportView = {
      file: { id, name },
      slides: 1,
      leftOut: [
        { kind: "pictures", count: 2 },
        { kind: "textStyle", count: 5 },
        { kind: "hiddenSlides", count: 1 },
      ],
    };
    return report;
  },
  slides_list_pictures: () => [
    { id: "pic-stall", name: "stall.png", sizeBytes: 84_000 },
    { id: "pic-field", name: "field.jpg", sizeBytes: 212_000 },
  ],
  slides_create: (args) => {
    seed();
    const title = String(args.title ?? "").trim();
    if (title === "" || title.length > MAX_TITLE) {
      fail("bad-title", "Give the presentation a title of up to 120 letters.");
    }
    const base = title.replace(/[^\p{L}\p{N}_-]+/gu, " ").trim() || "Presentation";
    const name = nameFor(base, "khslides", taken);
    counter += 1;
    const id = `deck-new-${counter}`;
    decks.set(id, { name, deck: sampleDeck(title) });
    return { id, name };
  },
  slides_open: (args) => {
    seed();
    const fileId = String(args.fileId);
    const found = decks.get(fileId);
    if (!found) fail("not-found", "That item could not be found.");
    if ([...sessions.values()].some((s) => s.fileId === fileId)) {
      fail("already-open", "This presentation is already open. Close it first.");
    }
    if (sessions.size >= MAX_DECKS) {
      fail("too-many-open", "Too many presentations are open. Close one first.");
    }
    counter += 1;
    const sessionId = `d${counter}`;
    const open = record(found.deck, found.name, false, String(args.projectId), fileId);
    sessions.set(sessionId, open);
    const opened: DeckOpened = {
      sessionId,
      fileName: found.name,
      recovered: false,
      state: stateOf(open),
    };
    return opened;
  },
  slides_close: (args) => {
    sessions.delete(String(args.sessionId));
  },
  slides_state: (args) => stateOf(session(args.sessionId)),
  slides_apply: (args) => {
    const open = session(args.sessionId);
    const command = args.command as SlideCommand;
    return mutate(open, (deck) => change(deck, command));
  },
  slides_undo: (args) => {
    const open = session(args.sessionId);
    const previous = open.undo.pop();
    if (previous) {
      open.redo.push(open.deck);
      open.deck = previous;
      open.unsaved = true;
    }
    return stateOf(open);
  },
  slides_redo: (args) => {
    const open = session(args.sessionId);
    const next = open.redo.pop();
    if (next) {
      open.undo.push(open.deck);
      open.deck = next;
      open.unsaved = true;
    }
    return stateOf(open);
  },
  slides_add_picture: (args) => {
    const open = session(args.sessionId);
    const index = Number(args.index);
    const id = String(args.fileId);
    const alt = String(args.alt ?? "").trim();
    return mutate(open, (deck) => {
      const at = slot(deck, index);
      deck.slides[at].layout = "picture";
      deck.slides[at].picture = { id, alt };
    });
  },
  slides_dashboard_charts: () => [
    { index: 0, title: "Sales by market", usable: true },
    { index: 1, title: "Orders by week", usable: false },
  ],
  slides_add_chart: (args) => {
    const open = session(args.sessionId);
    if (Number(args.chart) !== 0) fail("chart-empty", "That chart has no numbers to show. Open the dashboard to see why.");
    const table = [["Group", "Sum of amount"]];
    for (let i = 0; i < 20; i += 1) table.push([`Market ${i + 1}`, String((i + 1) * 10)]);
    const cut = table.length > MAX_TABLE_ROWS;
    const state = mutate(open, (deck) => {
      const at = Math.min(Number(args.after) + 1, deck.slides.length);
      counter += 1;
      const slide = blank(counter + 1000, "table");
      slide.title = "Sales by market";
      slide.table = table.slice(0, MAX_TABLE_ROWS);
      deck.slides.splice(at, 0, slide);
    });
    return {
      state,
      notice: cut
        ? "The table was cut to fit the slide. The chart has more numbers than a slide can hold."
        : null,
    };
  },
  slides_picture_data: (args) => {
    const open = session(args.sessionId);
    const used = open.deck.slides.some((sl) => sl.picture?.id === String(args.pictureId));
    if (!used) fail("not-found", "That file could not be found.");
    // A one pixel PNG.
    return {
      mime: "image/png",
      base64:
        "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNkYPhfDwAChwGA60e6kgAAAABJRU5ErkJggg==",
    };
  },
  slides_save: (args) => {
    const open = session(args.sessionId);
    const base = open.fileName.replace(/\.khslides$/i, "");
    const name = nameFor(`${base} (saved)`, "khslides", taken);
    counter += 1;
    const id = `deck-saved-${counter}`;
    decks.set(id, { name, deck: copy(open.deck) });
    open.unsaved = false;
    return { id, name };
  },
  slides_export: (args) => {
    const open = session(args.sessionId);
    const base = open.fileName.replace(/\.khslides$/i, "");
    const name = nameFor(base, "pptx", taken);
    counter += 1;
    const file = { id: `file-pptx-${counter}`, name };
    extraFiles.push(file);
    const pictureSlides = open.deck.slides.filter((s) => s.picture !== null).length;
    const overflowing = open.deck.slides.flatMap((s, i) => (view(s).fit.overflow ? [i] : []));
    const report: ExportView = {
      file,
      slides: open.deck.slides.length,
      picturesPlaced: pictureSlides,
      picturesMissing: 0,
      overflowing,
    };
    return report;
  },
};
