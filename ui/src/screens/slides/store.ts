// What the Slides screen remembers. It lives here and not in the page, because the app redraws the whole
// screen after most changes. Every action goes through `run`, one at a time, so two clicks never race.
import { extractErrorMessage } from "../../api.js";
import { registerCloseFlusher } from "../../close.js";
import { hasString, t } from "../../i18n.js";
import { refreshProjectData, renderApp, setNotice, state } from "../../state.js";
import { slidesApi } from "./api.js";
import { clearPictures, keepOnly, loadPictures, pictureUrl } from "./pictures.js";
import type { SlideLook } from "./slideview.js";
import type {
  DeckRow,
  DeckState,
  PictureRow,
  Slide,
  SlideCommand,
  SlideLayout,
  SlideView,
} from "./types.js";

export interface OpenDeck {
  sessionId: string;
  projectId: string;
  fileId: string;
  fileName: string;
  state: DeckState;
  selected: number;
  recovered: boolean;
  recoveryKeptAside: boolean;
  /** Text typed into the chosen slide that is not yet sent to the engine. */
  draft: Slide | null;
  /** Typed but not yet sent presentation title. */
  titleDraft: string | null;
}

export interface Picker {
  pictureId: string | null;
  alt: string;
  error: string | null;
}

export interface Ui {
  projectId: string | null;
  rows: DeckRow[] | null;
  powerpoint: DeckRow[];
  listError: string | null;
  loadingList: boolean;
  pictures: PictureRow[];
  open: OpenDeck | null;
  creating: boolean;
  newTitle: string;
  formError: string | null;
  newLayout: SlideLayout;
  picker: Picker | null;
  warnings: string[];
  live: string;
  presenting: boolean;
  focusKey: string | null;
  focusSel: [number, number] | null;
  scroll: { editor: number; strip: number; list: number; pick: number; ppt: number };
}

export const ui: Ui = {
  projectId: null,
  rows: null,
  powerpoint: [],
  listError: null,
  loadingList: false,
  pictures: [],
  open: null,
  creating: false,
  newTitle: "",
  formError: null,
  newLayout: "bullets",
  picker: null,
  warnings: [],
  live: "",
  presenting: false,
  focusKey: null,
  focusSel: null,
  scroll: { editor: 0, strip: 0, list: 0, pick: 0, ppt: 0 },
};

const MAX_FLUSH_ROUNDS = 20;
const LAYOUTS: SlideLayout[] = ["title", "bullets", "twoColumns", "table", "picture"];
export const layoutList = (): SlideLayout[] => LAYOUTS;

export function slidesError(err: unknown): string {
  if (err && typeof err === "object") {
    const code = (err as { code?: unknown }).code;
    if (typeof code === "string" && hasString(`slides.error.${code}`)) {
      return t(`slides.error.${code}`);
    }
  }
  return extractErrorMessage(err);
}

function fail(err: unknown): void {
  setNotice("red", slidesError(err));
}

// Redrawing between a mouse press and its click would swallow the click, so wait for the button to come up.
let pointerDown = false;
let redrawLater = false;
if (typeof window !== "undefined") {
  window.addEventListener(
    "pointerdown",
    () => {
      pointerDown = true;
    },
    true,
  );
  window.addEventListener(
    "pointerup",
    () => {
      pointerDown = false;
      if (redrawLater) {
        redrawLater = false;
        setTimeout(renderApp, 0);
      }
    },
    true,
  );
}

export function redraw(): void {
  if (pointerDown) redrawLater = true;
  else renderApp();
}

let chain: Promise<void> = Promise.resolve();

/** Runs actions one after the other. A failure is shown in plain words and never stops the next action. */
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

export function currentSlide(open: OpenDeck): Slide {
  return open.draft ?? open.state.slides[open.selected].slide;
}

function sameSlide(a: Slide, b: Slide): boolean {
  return JSON.stringify(a) === JSON.stringify(b);
}

/** Sends typed text to the engine. Returns false when it was refused; the text stays in the draft. */
export async function flushDraft(): Promise<boolean> {
  const open = ui.open;
  if (!open) return true;
  if (open.titleDraft !== null) {
    const title = open.titleDraft;
    if (title.trim() !== "" && title !== open.state.title) {
      try {
        open.state = await slidesApi.apply(open.sessionId, { kind: "setTitle", title });
        // Typing may have gone on while the engine worked; only a sent title is dropped.
        if (open.titleDraft === title) open.titleDraft = null;
      } catch (err) {
        fail(err);
        return false;
      }
    } else if (title.trim() === "" || title === open.state.title) {
      open.titleDraft = null;
    }
  }
  // Typing can go on while the engine works, so send again until nothing is left.
  for (let round = 0; round < MAX_FLUSH_ROUNDS; round += 1) {
    const draft = open.draft;
    if (draft === null) return true;
    const index = open.selected;
    const saved = open.state.slides[index];
    if (!saved || sameSlide(draft, saved.slide)) {
      open.draft = null;
      return true;
    }
    const sent = JSON.stringify(draft);
    try {
      open.state = await slidesApi.apply(open.sessionId, { kind: "setSlide", index, slide: draft });
    } catch (err) {
      fail(err);
      return false;
    }
    if (open.draft && JSON.stringify(open.draft) === sent) open.draft = null;
  }
  return open.draft === null;
}

export function keepSelectionValid(open: OpenDeck): void {
  open.selected = Math.max(0, Math.min(open.selected, open.state.slides.length - 1));
}

async function apply(command: SlideCommand): Promise<boolean> {
  const open = ui.open;
  if (!open) return false;
  if (!(await flushDraft())) return false;
  open.state = await slidesApi.apply(open.sessionId, command);
  keepSelectionValid(open);
  return true;
}

export function choose(index: number): Promise<void> {
  return run(async () => {
    const open = ui.open;
    if (!open || index === open.selected) return;
    if (!(await flushDraft())) return;
    open.selected = Math.max(0, Math.min(index, open.state.slides.length - 1));
    ui.live = t("slides.selected", { number: open.selected + 1, total: open.state.slides.length });
  });
}

export function addSlide(layout: SlideLayout): Promise<void> {
  return run(async () => {
    const open = ui.open;
    if (!open) return;
    const at = open.selected + 1;
    if (await apply({ kind: "addSlide", index: at, layout })) {
      open.selected = at;
      ui.live = t("slides.added", { number: at + 1 });
    }
  });
}

export function copySlide(): Promise<void> {
  return run(async () => {
    const open = ui.open;
    if (!open) return;
    if (await apply({ kind: "copySlide", index: open.selected })) {
      open.selected += 1;
      ui.live = t("slides.copied", { number: open.selected + 1 });
    }
  });
}

export function removeSlide(): Promise<void> {
  return run(async () => {
    const open = ui.open;
    if (!open) return;
    if (await apply({ kind: "removeSlide", index: open.selected })) {
      ui.live = t("slides.removed");
    }
  });
}

export function moveSlide(delta: number): Promise<void> {
  return run(async () => {
    const open = ui.open;
    if (!open) return;
    const to = open.selected + delta;
    if (to < 0 || to >= open.state.slides.length) return;
    if (await apply({ kind: "moveSlide", from: open.selected, to })) {
      open.selected = to;
      ui.live = t("slides.movedTo", { number: to + 1, total: open.state.slides.length });
    }
  });
}

export function setLayout(layout: SlideLayout): Promise<void> {
  return run(async () => {
    const open = ui.open;
    if (!open) return;
    const slide = { ...structuredCopy(currentSlide(open)), layout };
    if (layout === "table" && slide.table.length === 0) slide.table = [["", ""], ["", ""]];
    open.draft = slide;
    await flushDraft();
  });
}

export function structuredCopy<T>(value: T): T {
  return JSON.parse(JSON.stringify(value)) as T;
}

export function undo(): Promise<void> {
  return run(async () => {
    const open = ui.open;
    if (!open) return;
    if (!(await flushDraft())) return;
    open.state = await slidesApi.undo(open.sessionId);
    keepSelectionValid(open);
  });
}

export function redo(): Promise<void> {
  return run(async () => {
    const open = ui.open;
    if (!open) return;
    if (!(await flushDraft())) return;
    open.state = await slidesApi.redo(open.sessionId);
    keepSelectionValid(open);
  });
}

export function commitDraft(): Promise<void> {
  return run(async () => {
    await flushDraft();
  });
}

export function savePicture(pictureId: string, alt: string): Promise<boolean> {
  let done = false;
  return run(async () => {
    const open = ui.open;
    if (!open) return;
    if (!(await flushDraft())) return;
    open.state = await slidesApi.addPicture(open.sessionId, open.selected, pictureId, alt);
    ui.picker = null;
    done = true;
  }).then(() => done);
}

export async function loadList(): Promise<void> {
  const project = state.activeProject;
  if (!project || ui.loadingList) return;
  ui.loadingList = true;
  ui.projectId = project.id;
  try {
    const [rows, pictures, powerpoint] = await Promise.all([
      slidesApi.list(project.id),
      slidesApi.listPictures(project.id).catch(() => [] as PictureRow[]),
      slidesApi.listPowerpoint(project.id).catch(() => [] as DeckRow[]),
    ]);
    if (state.activeProject?.id === project.id) {
      ui.rows = rows;
      ui.pictures = pictures;
      ui.powerpoint = powerpoint;
      ui.listError = null;
    }
  } catch (err) {
    ui.rows = [];
    ui.listError = slidesError(err);
  } finally {
    ui.loadingList = false;
  }
  redraw();
}

export function openDeck(fileId: string): Promise<void> {
  return run(() => openDeckNow(fileId));
}

async function openDeckNow(fileId: string): Promise<void> {
  const project = state.activeProject;
  if (!project || ui.open) return;
  const opened = await slidesApi.open(project.id, fileId);
  ui.open = {
    sessionId: opened.sessionId,
    projectId: project.id,
    fileId,
    fileName: opened.fileName,
    state: opened.state,
    selected: 0,
    recovered: opened.recovered,
    recoveryKeptAside: Boolean(opened.recoveryKeptAside),
    draft: null,
    titleDraft: null,
  };
  ui.picker = null;
  ui.warnings = [];
  ui.scroll.strip = 0;
  ui.scroll.editor = 0;
  ui.pictures = await slidesApi.listPictures(project.id).catch(() => ui.pictures);
}

/** Makes a new deck from the text of a PowerPoint file, opens it, and says what was left out. */
export function importPowerpoint(fileId: string): Promise<void> {
  return run(async () => {
    const project = state.activeProject;
    if (!project || ui.open) return;
    const report = await slidesApi.importPptx(project.id, fileId);
    await refreshProjectData().catch(() => undefined);
    await openDeckNow(report.file.id);
    if (!ui.open) return;
    ui.warnings = [
      t("slides.importLook"),
      ...report.leftOut.map((item) => t(`slides.leftOut.${item.kind}`, { count: item.count }, item.count)),
    ];
    setNotice("green", t("slides.imported", { name: report.file.name }));
  });
}

export function createDeck(): Promise<void> {
  return run(async () => {
    const project = state.activeProject;
    if (!project || ui.open) return;
    ui.formError = null;
    let file;
    try {
      file = await slidesApi.create(project.id, ui.newTitle);
    } catch (err) {
      ui.formError = slidesError(err);
      return;
    }
    ui.creating = false;
    ui.newTitle = "";
    await refreshProjectData().catch(() => undefined);
    ui.rows = await slidesApi.list(project.id).catch(() => ui.rows);
    const opened = await slidesApi.open(project.id, file.id);
    ui.open = {
      sessionId: opened.sessionId,
      projectId: project.id,
      fileId: file.id,
      fileName: opened.fileName,
      state: opened.state,
      selected: 0,
      recovered: opened.recovered,
      recoveryKeptAside: Boolean(opened.recoveryKeptAside),
      draft: null,
      titleDraft: null,
    };
    ui.warnings = [];
  });
}

/** Closes the open deck. Changes are already in the safety copy, so nothing is lost. */
export function closeDeck(): Promise<void> {
  return run(async () => {
    const open = ui.open;
    if (!open) return;
    await flushDraft();
    // Rust refuses when the safety copy cannot be written; the deck then stays open and the reason is shown.
    await slidesApi.close(open.sessionId);
    ui.open = null;
    ui.picker = null;
    ui.presenting = false;
    clearPictures();
    ui.rows = null;
    ui.focusKey = null;
    void loadList();
  });
}

// Closing the window: send what is typed before the window goes.
registerCloseFlusher(() => run(async () => void (await flushDraft())));

export function saveDeck(): Promise<void> {
  return run(async () => {
    const open = ui.open;
    if (!open) return;
    if (!(await flushDraft())) return;
    const saved = await slidesApi.save(open.sessionId);
    open.state = await slidesApi.state(open.sessionId);
    await refreshProjectData().catch(() => undefined);
    setNotice("green", t("slides.saved", { name: saved.name }));
  });
}

export function exportDeck(): Promise<void> {
  return run(async () => {
    const open = ui.open;
    if (!open) return;
    if (!(await flushDraft())) return;
    const report = await slidesApi.exportPptx(open.sessionId);
    await refreshProjectData().catch(() => undefined);
    const warnings: string[] = [];
    if (report.overflowing.length > 0) {
      warnings.push(
        t("slides.exportOverflow", { numbers: report.overflowing.map((n) => n + 1).join(", ") }),
      );
    }
    if (report.picturesMissing > 0) {
      warnings.push(t("slides.exportMissing", { count: report.picturesMissing }, report.picturesMissing));
    }
    ui.warnings = warnings;
    setNotice("green", t("slides.exported", { name: report.file.name }));
  });
}

export function openPicker(): Promise<void> {
  return run(async () => {
    const open = ui.open;
    if (!open) return;
    if (!(await flushDraft())) return;
    const project = state.activeProject;
    if (project) ui.pictures = await slidesApi.listPictures(project.id).catch(() => ui.pictures);
    const existing = open.state.slides[open.selected].slide.picture;
    ui.picker = { pictureId: existing?.id ?? null, alt: existing?.alt ?? "", error: null };
    ui.focusKey = "pick-list";
  });
}

/** A deck belongs to the folder it was opened from. Another folder means closing it first. */
export function checkProject(): void {
  const project = state.activeProject;
  if (ui.open && ui.open.projectId !== project?.id) {
    const id = ui.open.sessionId;
    ui.open = null;
    ui.picker = null;
    ui.presenting = false;
    clearPictures();
    void slidesApi.close(id).catch(() => undefined);
  }
  if (ui.projectId !== (project?.id ?? null)) {
    ui.projectId = project?.id ?? null;
    ui.rows = null;
    ui.listError = null;
    ui.pictures = [];
    ui.creating = false;
  }
}

export function pictureName(id: string): string | null {
  return ui.pictures.find((p) => p.id === id)?.name ?? null;
}

/** What a slide needs to draw its picture: the name, whether it is missing, and the picture itself when loaded. */
export function slideLook(view: SlideView): SlideLook {
  const id = view.slide.picture?.id ?? null;
  const sessionId = ui.open?.sessionId ?? "";
  return {
    pictureName: id ? pictureName(id) : null,
    pictureMissing: view.pictureMissing,
    pictureUrl: id && !view.pictureMissing ? pictureUrl(sessionId, id) : null,
  };
}

/** Loads the pictures of these slides. Resolves to how many arrived. */
export function loadSlidePictures(views: SlideView[]): Promise<number> {
  const sessionId = ui.open?.sessionId;
  if (!sessionId) return Promise.resolve(0);
  const ids = views
    .filter((v) => v.slide.picture && !v.pictureMissing)
    .map((v) => v.slide.picture?.id ?? "");
  return loadPictures(sessionId, ids);
}

/** Drops every loaded picture except those of the slides on screen. The full screen show and print load their own. */
export function keepSlidePictures(views: SlideView[]): void {
  const sessionId = ui.open?.sessionId;
  if (!sessionId) return;
  keepOnly(
    sessionId,
    views.flatMap((v) => (v.slide.picture ? [v.slide.picture.id] : [])),
  );
}
