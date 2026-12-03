// State and actions for the Annotate screen. The app redraws the whole screen, so everything the person
// has typed or chosen lives here and never only in the page.
import { renderApp, setNotice, showError, state } from "../../state.js";
import { t } from "../../i18n.js";
import { annotateApi } from "./api.js";
import type {
  Agreement,
  Choice,
  DisagreementPage,
  ExportFormat,
  FileColumns,
  LabelDef,
  LabelsReport,
  QueueView,
  ReviewInfo,
  SetInfo,
  SetSpec,
} from "./types.js";

export type AnnotateTab = "label" | "labels" | "share" | "compare" | "export";

export const MAX_LABELS = 9;
export const PAGE_SIZE = 20;
export const COLOURS = ["green", "blue", "amber", "red", "teal", "grey"] as const;

export interface FormFocus {
  id: string;
  start: number | null;
  end: number | null;
}

export interface AnnotateState {
  projectId: string | null;
  sessionId: string | null;
  opening: boolean;
  failedFor: string | null;
  sets: SetInfo[];
  setId: number | null;
  queue: QueueView | null;
  tab: AnnotateTab;
  creating: boolean;
  newFileId: string | null;
  newSheet: string | null;
  newColumns: FileColumns | null;
  newColumn: number;
  draft: SetSpec | null;
  draftFor: number | null;
  confirmDeleteSet: number | null;
  reviews: ReviewInfo[];
  reviewId: number | null;
  report: LabelsReport | null;
  agreement: Agreement | null;
  disagreements: DisagreementPage | null;
  disOffset: number;
  otherFor: number | null;
  otherLabels: number[];
  decidedBy: string;
  packLabeller: string;
  exportFormat: ExportFormat;
  exportReview: number | null;
  keepLabeller: boolean;
  onlyAgreed: boolean;
  jumpTo: string;
  focus: FormFocus | null;
  scroll: Partial<Record<AnnotateTab, number>>;
}

export const A: AnnotateState = {
  projectId: null,
  sessionId: null,
  opening: false,
  failedFor: null,
  sets: [],
  setId: null,
  queue: null,
  tab: "label",
  creating: false,
  newFileId: null,
  newSheet: null,
  newColumns: null,
  newColumn: 0,
  draft: null,
  draftFor: null,
  confirmDeleteSet: null,
  reviews: [],
  reviewId: null,
  report: null,
  agreement: null,
  disagreements: null,
  disOffset: 0,
  otherFor: null,
  otherLabels: [],
  decidedBy: "",
  packLabeller: "",
  exportFormat: "csv",
  exportReview: null,
  keepLabeller: false,
  onlyAgreed: false,
  jumpTo: "",
  focus: null,
  scroll: {},
};

let openToken = 0;
let chain: Promise<void> = Promise.resolve();

export function redraw(keepFocus = false): void {
  if (!keepFocus) A.focus = null;
  renderApp();
}

export function currentSet(): SetInfo | null {
  return A.sets.find((s) => s.id === A.setId) ?? null;
}

export function labellerName(): string {
  return state.settings.labellerName ?? "";
}

export function blankSpec(): SetSpec {
  return {
    name: "",
    multi: false,
    notes: "",
    labeller: labellerName(),
    labels: [{ key: 1, name: "", description: "", colour: COLOURS[0] }],
  };
}

export function copySpec(spec: SetSpec): SetSpec {
  // Only the spec fields, so a set's id and pack id are never sent back as part of an edit.
  return {
    name: spec.name,
    multi: spec.multi,
    notes: spec.notes,
    labeller: spec.labeller,
    labels: spec.labels.map((l) => ({ ...l })),
  };
}

export function nextFreeKey(labels: LabelDef[]): number | null {
  for (let k = 1; k <= MAX_LABELS; k++) {
    if (!labels.some((l) => l.key === k)) return k;
  }
  return null;
}

function resetReview(): void {
  A.reviews = [];
  A.reviewId = null;
  A.report = null;
  A.agreement = null;
  A.disagreements = null;
  A.disOffset = 0;
  A.otherFor = null;
  A.otherLabels = [];
  A.exportReview = null;
  A.onlyAgreed = false;
}

function resetSessionState(): void {
  A.sessionId = null;
  A.sets = [];
  A.setId = null;
  A.queue = null;
  A.creating = false;
  A.newFileId = null;
  A.newSheet = null;
  A.newColumns = null;
  A.draft = null;
  A.draftFor = null;
  A.confirmDeleteSet = null;
  resetReview();
}

/** Opens or closes the session so it follows the open project. Called whenever the screen is drawn. */
export function syncSession(): void {
  const pid = state.activeProject?.id ?? null;
  if (A.projectId !== pid) {
    closeSession();
    A.failedFor = null;
  }
  if (!pid || A.sessionId || A.opening || A.failedFor === pid) return;
  void openSession(pid);
}

export function closeSession(): void {
  openToken += 1;
  const sid = A.sessionId;
  A.opening = false;
  A.projectId = null;
  resetSessionState();
  if (sid) void annotateApi.close(sid).catch(() => undefined);
}

export function retryOpen(): void {
  A.failedFor = null;
  redraw();
}

async function openSession(pid: string): Promise<void> {
  const token = ++openToken;
  A.opening = true;
  A.projectId = pid;
  try {
    const session = await annotateApi.open(pid);
    if (token !== openToken || state.route !== "annotate") {
      await annotateApi.close(session.sessionId).catch(() => undefined);
      if (token === openToken) {
        A.opening = false;
        A.projectId = null;
      }
      return;
    }
    A.sessionId = session.sessionId;
    A.sets = session.sets;
    A.opening = false;
    if (session.sets.length > 0) await selectSet(session.sets[0].id);
  } catch (err) {
    if (token !== openToken) return;
    A.opening = false;
    A.failedFor = pid;
    showError(err);
  }
  redraw();
}

let selectToken = 0;

export async function selectSet(setId: number): Promise<void> {
  if (!A.sessionId) return;
  const sid = A.sessionId;
  const token = ++selectToken;
  try {
    const queue = await annotateApi.queue(sid, setId);
    // Only the latest choice counts, however late an earlier answer arrives.
    if (A.sessionId !== sid || token !== selectToken) return;
    A.setId = setId;
    A.queue = queue;
    A.creating = false;
    A.draft = null;
    A.draftFor = null;
    A.confirmDeleteSet = null;
    resetReview();
    A.decidedBy = currentSet()?.labeller ?? labellerName();
    A.jumpTo = "";
    redraw();
  } catch (err) {
    showError(err);
  }
}

async function refreshSets(): Promise<void> {
  if (!A.sessionId) return;
  A.sets = await annotateApi.sets(A.sessionId);
}

function enqueue(run: (sid: string, setId: number) => Promise<QueueView>): void {
  chain = chain.then(async () => {
    const sid = A.sessionId;
    const setId = A.setId;
    if (!sid || setId === null) return;
    try {
      const queue = await run(sid, setId);
      if (A.sessionId === sid && A.setId === setId) A.queue = queue;
    } catch (err) {
      showError(err);
      try {
        const queue = await annotateApi.queue(sid, setId);
        if (A.sessionId === sid && A.setId === setId) A.queue = queue;
      } catch {
        // The first error is already shown.
      }
    }
    if (A.sessionId === sid && A.setId === setId) redraw();
  });
}

export const queueActions = {
  label: (key: number): void => enqueue((s, i) => annotateApi.label(s, i, key)),
  skip: (): void => enqueue((s, i) => annotateApi.skip(s, i)),
  flag: (): void => enqueue((s, i) => annotateApi.toggleFlag(s, i)),
  undo: (): void => enqueue((s, i) => annotateApi.undo(s, i)),
  redo: (): void => enqueue((s, i) => annotateApi.redo(s, i)),
  by: (delta: number): void => enqueue((s, i) => annotateApi.moveBy(s, i, delta)),
  to: (index: number): void => enqueue((s, i) => annotateApi.moveTo(s, i, index)),
};

const ID_EXACT = new Set([
  "id",
  "ids",
  "uid",
  "uuid",
  "guid",
  "pk",
  "key",
  "index",
  "idx",
  "row",
  "rowid",
  "rownum",
  "recordid",
  "itemid",
  "caseid",
  "userid",
  "seq",
  "serial",
  "no",
  "no.",
  "num",
  "number",
  "code",
  "#",
]);

function isIdLikeColumn(name: string): boolean {
  const trimmed = name.trim();
  if (trimmed === "") return false;
  const lower = trimmed.toLowerCase();
  if (ID_EXACT.has(lower)) return true;
  if (/(?:^|[_\s-])(id|uid|uuid|guid|idx|index|key|pk|num|number|no\.?|code)$/.test(lower)) {
    return true;
  }
  if (/^(id|uid|uuid|guid|idx)[_\s-]/.test(lower)) return true;
  if (/[a-z](?:Id|ID|Uuid|UUID|Key|Idx)$/.test(trimmed)) return true;
  return false;
}

export function pickDefaultTextColumn(columns: string[]): number {
  const idx = columns.findIndex((col) => !isIdLikeColumn(col));
  return idx >= 0 ? idx : 0;
}

/** Only the newest column request may fill the form. */
let columnRequest = 0;

export async function chooseFile(fileId: string, sheet: string | null = null): Promise<void> {
  if (!A.sessionId) return;
  const request = ++columnRequest;
  try {
    const cols = await annotateApi.fileColumns(A.sessionId, fileId, sheet);
    if (request !== columnRequest) return;
    A.newFileId = fileId;
    A.newSheet = cols.sheet;
    A.newColumns = cols;
    A.newColumn = pickDefaultTextColumn(cols.columns);
    if (!A.draft || A.draftFor !== null) {
      A.draft = blankSpec();
      A.draftFor = null;
    }
    redraw();
  } catch (err) {
    showError(err);
  }
}

export function startCreate(): void {
  A.creating = true;
  A.newFileId = null;
  A.newSheet = null;
  A.newColumns = null;
  A.draft = blankSpec();
  A.draftFor = null;
  redraw();
}

export function cancelCreate(): void {
  A.creating = false;
  A.newFileId = null;
  A.newSheet = null;
  A.newColumns = null;
  A.draft = null;
  redraw();
}

/** Returns the first problem with the form in plain words, or null. */
export function specProblem(spec: SetSpec): string | null {
  if (spec.name.trim() === "") return t("annotate.problemName");
  if (spec.labels.length === 0) return t("annotate.problemNoLabels");
  if (spec.labels.some((l) => l.name.trim() === "")) return t("annotate.problemLabelName");
  const names = spec.labels.map((l) => l.name.trim().toLowerCase());
  if (new Set(names).size !== names.length) return t("annotate.problemSameName");
  return null;
}

export async function saveNewSet(): Promise<void> {
  if (!A.sessionId || !A.newFileId || !A.draft) return;
  const problem = specProblem(A.draft);
  if (problem) {
    setNotice("amber", problem);
    return;
  }
  try {
    const info = await annotateApi.createSet(A.sessionId, A.newFileId, A.newSheet, A.newColumn, A.draft);
    await refreshSets();
    await selectSet(info.id);
    A.tab = "label";
    setNotice("green", t("annotate.setCreated", { name: info.name }));
  } catch (err) {
    showError(err);
  }
}

export async function saveSetEdits(): Promise<void> {
  if (!A.sessionId || A.setId === null || !A.draft) return;
  const problem = specProblem(A.draft);
  if (problem) {
    setNotice("amber", problem);
    return;
  }
  try {
    await annotateApi.updateSet(A.sessionId, A.setId, A.draft);
    await refreshSets();
    A.queue = await annotateApi.queue(A.sessionId, A.setId);
    A.draft = null;
    A.draftFor = null;
    setNotice("green", t("annotate.setSaved"));
  } catch (err) {
    showError(err);
  }
}

export async function deleteCurrentSet(): Promise<void> {
  if (!A.sessionId || A.setId === null) return;
  const set = currentSet();
  const setId = A.setId;
  const name = set?.name ?? "";
  try {
    await annotateApi.deleteSet(A.sessionId, setId);
    A.confirmDeleteSet = null;
    await refreshSets();
    if (A.sets.length > 0) {
      await selectSet(A.sets[0].id);
      A.tab = "label";
    } else {
      A.setId = null;
      A.queue = null;
      A.draft = null;
      A.draftFor = null;
      A.creating = true;
      resetReview();
      redraw();
    }
    setNotice("green", t("annotate.setDeleted", { name }));
  } catch (err) {
    showError(err);
  }
}

export async function savedFile(
  run: (sid: string, setId: number) => Promise<{ name: string } | null>,
): Promise<void> {
  if (!A.sessionId || A.setId === null) return;
  try {
    const out = await run(A.sessionId, A.setId);
    if (out) setNotice("green", t("annotate.savedFile", { name: out.name }));
  } catch (err) {
    showError(err);
  }
}

export async function openPack(): Promise<void> {
  if (!A.sessionId) return;
  const name = A.packLabeller.trim();
  if (name === "") {
    setNotice("amber", t("annotate.problemYourName"));
    return;
  }
  try {
    const info = await annotateApi.packOpen(A.sessionId, name);
    if (!info) return;
    await refreshSets();
    await selectSet(info.id);
    A.tab = "label";
    setNotice("green", t("annotate.packOpened", { name: info.name }));
  } catch (err) {
    showError(err);
  }
}

export async function loadReviews(keep?: number | null): Promise<void> {
  if (!A.sessionId || A.setId === null) return;
  A.reviews = await annotateApi.reviews(A.sessionId, A.setId);
  const want = keep ?? A.reviewId;
  A.reviewId = A.reviews.some((r) => r.id === want) ? want : (A.reviews[0]?.id ?? null);
  await loadAgreement();
}

export async function loadAgreement(): Promise<void> {
  const sid = A.sessionId;
  const rid = A.reviewId;
  if (!sid || rid === null) {
    A.agreement = null;
    A.disagreements = null;
    return;
  }
  try {
    const [agreement, page] = await Promise.all([
      annotateApi.agreement(sid, rid),
      annotateApi.disagreements(sid, rid, A.disOffset, PAGE_SIZE),
    ]);
    if (A.sessionId === sid && A.reviewId === rid) {
      A.agreement = agreement;
      A.disagreements = page;
    }
  } catch (err) {
    showError(err);
  }
}

export async function loadTheirLabels(): Promise<void> {
  if (!A.sessionId || A.setId === null) return;
  try {
    const report = await annotateApi.labelsLoad(A.sessionId, A.setId);
    if (!report) return;
    A.report = report;
    A.disOffset = 0;
    await loadReviews(report.reviewId);
    A.tab = "compare";
    redraw();
  } catch (err) {
    showError(err);
  }
}

export async function chooseReview(id: number): Promise<void> {
  A.reviewId = id;
  A.disOffset = 0;
  A.otherFor = null;
  A.report = null;
  await loadAgreement();
  redraw();
}

export async function removeReview(): Promise<void> {
  if (!A.sessionId || A.reviewId === null) return;
  try {
    await annotateApi.deleteReview(A.sessionId, A.reviewId);
    A.report = null;
    A.reviewId = null;
    A.disOffset = 0;
    await loadReviews();
    if (A.exportReview !== null && !A.reviews.some((r) => r.id === A.exportReview)) A.exportReview = null;
    redraw();
  } catch (err) {
    showError(err);
  }
}

export async function pageDisagreements(offset: number): Promise<void> {
  A.disOffset = Math.max(0, offset);
  A.otherFor = null;
  await loadAgreement();
  redraw();
}

export async function decide(index: number, choice: Choice, other: number[]): Promise<void> {
  if (!A.sessionId || A.reviewId === null) return;
  const by = A.decidedBy.trim();
  if (by === "") {
    setNotice("amber", t("annotate.problemDecidedBy"));
    return;
  }
  try {
    await annotateApi.decide(A.sessionId, A.reviewId, index, choice, other, by);
    A.otherFor = null;
    await loadAgreement();
    redraw();
  } catch (err) {
    showError(err);
  }
}

export async function clearDecision(index: number): Promise<void> {
  if (!A.sessionId || A.reviewId === null) return;
  try {
    await annotateApi.clearDecision(A.sessionId, A.reviewId, index);
    await loadAgreement();
    redraw();
  } catch (err) {
    showError(err);
  }
}

export async function runExport(): Promise<void> {
  const review = A.exportReview;
  await savedFile((sid, setId) =>
    annotateApi.export(sid, setId, A.exportFormat, {
      review,
      keepLabeller: A.keepLabeller,
      onlyAgreed: review !== null && A.onlyAgreed,
    }),
  );
}

/** Opens a tab and loads what it needs. */
export async function showTab(tab: AnnotateTab): Promise<void> {
  A.tab = tab;
  A.otherFor = null;
  A.confirmDeleteSet = null;
  if (tab === "compare" || tab === "export") {
    try {
      await loadReviews();
    } catch (err) {
      showError(err);
    }
  }
  redraw();
}
