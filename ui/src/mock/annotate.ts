import type {
  Agreement,
  AnnotateSession,
  Choice,
  Decision,
  DisagreementPage,
  ExportedFile,
  FileColumns,
  LabelsReport,
  QueueView,
  RecordView,
  ReviewInfo,
  SetInfo,
  SetSpec,
} from "../screens/annotate/types.js";
import type { MockHandlers } from "./types.js";

// A small in-memory stand-in for the Annotate commands, so a screen can be built in a browser.
// It follows the contract in docs/contracts/annotate.md, not every rule of the engine.

const SAMPLE_TEXTS = [
  "Great service, quick and friendly.",
  "Terrible, never again.",
  "It was okay, nothing special.",
  "Loved the new menu.",
  "The queue was far too long.",
  "Fine for the price.",
];
// Forty invented records, built from short parts so the list is long enough to page and jump through.
const OPENINGS = ["Great service", "Terrible wait", "It was okay", "Loved the new menu", "The queue was long", "Fine for the price", "Very friendly staff", "Cold food again"];
const ENDINGS = ["today.", "on Friday.", "this week.", "for the family.", "at lunch."];
function buildTexts(): string[] {
  const out = [...SAMPLE_TEXTS];
  for (let i = 0; out.length < 40; i++) out.push(`${OPENINGS[i % OPENINGS.length]} ${ENDINGS[(i * 3) % ENDINGS.length]}`);
  return out;
}
const SESSION_ID = "a1";
const MAX_RECENT = 8;
const FILE_NAME = "reviews.csv";
const COLUMNS = ["id", "comment"];

interface RecState {
  labels: number[];
  skipped: boolean;
  flagged: boolean;
}
interface MockSet {
  info: SetInfo;
  texts: string[];
  state: Map<number, RecState>;
  cursor: number;
  history: { index: number; before: RecState | null; cursor: number }[];
  redo: { index: number; after: RecState | null; nextCursor: number }[];
  reviews: { id: number; labeller: string; labels: Map<number, number[]>; decisions: Map<number, Decision> }[];
}

const sets = new Map<number, MockSet>();
let nextSet = 1;
let nextReview = 1;
let isOpen = false;

function fail(code: string, message: string): never {
  throw { code, message };
}

function setOf(args: Record<string, unknown>): MockSet {
  const s = sets.get(Number(args.setId));
  if (!s) fail("not-found", "That set could not be found.");
  return s;
}

function sessionCheck(args: Record<string, unknown>): void {
  if (!isOpen || args.sessionId !== SESSION_ID) fail("not-found", "That item could not be found.");
}

function view(s: MockSet): QueueView {
  const states = [...s.state.values()];
  const labelled = states.filter((r) => r.labels.length > 0).length;
  const skipped = states.filter((r) => r.skipped && r.labels.length === 0).length;
  const total = s.texts.length;
  const at = (i: number): RecordView => {
    const r = s.state.get(i);
    return {
      index: i,
      text: s.texts[i],
      labels: r ? [...r.labels].sort((a, b) => a - b) : [],
      skipped: r?.skipped ?? false,
      flagged: r?.flagged ?? false,
    };
  };
  const touched = [...s.history].reverse().map((h) => h.index);
  const seen = [...new Set(touched)].slice(0, MAX_RECENT);
  return {
    current: total > 0 ? at(s.cursor) : null,
    progress: {
      total,
      labelled,
      skipped,
      flagged: states.filter((r) => r.flagged).length,
      cursor: s.cursor,
      done: labelled + skipped >= total,
    },
    canUndo: s.history.length > 0,
    canRedo: s.redo.length > 0,
    recent: seen.map((i) => ({
      index: i,
      snippet: s.texts[i].slice(0, 40),
      labels: at(i).labels,
      skipped: at(i).skipped,
    })),
  };
}

function change(s: MockSet, apply: (r: RecState) => void, advance: boolean): QueueView {
  const before = s.state.get(s.cursor);
  s.redo = [];
  s.history.push({ index: s.cursor, before: before ? { ...before, labels: [...before.labels] } : null, cursor: s.cursor });
  const next: RecState = before ? { ...before, labels: [...before.labels] } : { labels: [], skipped: false, flagged: false };
  apply(next);
  s.state.set(s.cursor, next);
  if (advance) s.cursor = Math.min(s.cursor + 1, s.texts.length - 1);
  return view(s);
}

function makeSet(spec: SetSpec, texts: string[]): SetInfo {
  if (spec.labels.length === 0 || spec.name.trim() === "") {
    fail("invalid", "A set needs a name and between 1 and 9 labels.");
  }
  const info: SetInfo = { ...spec, id: nextSet++, packId: `pack-${texts.length}-${nextSet}`, recordCount: texts.length };
  sets.set(info.id, { info, texts, state: new Map(), cursor: 0, history: [], redo: [], reviews: [] });
  return info;
}

function agreement(set: MockSet, reviewId: number): { a: Agreement; rows: { index: number; a: number[]; b: number[] }[] } {
  const review = set.reviews.find((r) => r.id === reviewId);
  if (!review) fail("not-found", "That labels file could not be found.");
  const rows: { index: number; a: number[]; b: number[] }[] = [];
  let onlyA = 0;
  let onlyB = 0;
  let agreed = 0;
  const countA = new Map<number, number>();
  const countB = new Map<number, number>();
  const bump = (m: Map<number, number>, k: number): void => void m.set(k, (m.get(k) ?? 0) + 1);
  for (let i = 0; i < set.texts.length; i++) {
    const a = set.state.get(i)?.labels ?? [];
    const b = review.labels.get(i) ?? [];
    if (a.length && b.length) {
      if (a.length === 1 && b.length === 1) {
        bump(countA, a[0]);
        bump(countB, b[0]);
      }
      if (a.join() === b.join()) agreed++;
      else rows.push({ index: i, a, b });
    } else if (a.length) onlyA++;
    else if (b.length) onlyB++;
  }
  const compared = agreed + rows.length;
  let pe = 0;
  for (const [k, n] of countA) pe += (n / compared) * ((countB.get(k) ?? 0) / compared);
  const po = compared ? agreed / compared : 0;
  const kappa = !set.info.multi && compared > 0 && pe < 1 ? (po - pe) / (1 - pe) : null;
  return {
    rows,
    a: {
      compared,
      agreed,
      percent: compared ? (agreed / compared) * 100 : null,
      kappa,
      onlyA,
      onlyB,
      disagreements: rows.length,
      decided: rows.filter((r) => review.decisions.has(r.index)).length,
    },
  };
}

function reviewOf(args: Record<string, unknown>): { set: MockSet; review: MockSet["reviews"][number] } {
  for (const set of sets.values()) {
    const review = set.reviews.find((r) => r.id === Number(args.reviewId));
    if (review) return { set, review };
  }
  return fail("not-found", "That labels file could not be found.");
}

function saved(name: string): ExportedFile {
  return { name };
}

export const annotateHandlers: MockHandlers = {
  annotate_open: () => {
    isOpen = true;
    const session: AnnotateSession = { sessionId: SESSION_ID, sets: [...sets.values()].map((s) => s.info) };
    return session;
  },
  annotate_close: () => {
    isOpen = false;
  },
  annotate_sets: (a) => {
    sessionCheck(a);
    return [...sets.values()].map((s) => s.info);
  },
  annotate_file_columns: (a): FileColumns => {
    sessionCheck(a);
    const isXlsx = String(a.fileId ?? "").includes("xlsx");
    if (isXlsx) {
      const sheets = ["Responses", "Notes"];
      const sheet = typeof a.sheet === "string" && sheets.includes(a.sheet) ? a.sheet : sheets[0];
      const columns = sheet === "Notes" ? ["id", "note"] : COLUMNS;
      return { fileName: "survey.xlsx", sheets, sheet, columns, rowCount: buildTexts().length };
    }
    return { fileName: FILE_NAME, sheets: [], sheet: null, columns: COLUMNS, rowCount: buildTexts().length };
  },
  annotate_create_set: (a) => {
    sessionCheck(a);
    if (Number(a.column) < 0 || Number(a.column) >= COLUMNS.length) {
      fail("invalid", "Pick the column that holds the text.");
    }
    return makeSet(a.spec as SetSpec, buildTexts());
  },
  annotate_update_set: (a) => {
    sessionCheck(a);
    const s = setOf(a);
    const spec = a.spec as SetSpec;
    for (const r of s.state.values()) {
      for (const key of r.labels) {
        const old = s.info.labels.find((l) => l.key === key);
        const now = spec.labels.find((l) => l.key === key);
        if (!now || (old && old.name.trim().toLowerCase() !== now.name.trim().toLowerCase())) {
          fail("invalid", "A label that is already in use cannot be removed, renamed or moved to another number key.");
        }
      }
    }
    s.info = { ...s.info, ...spec };
    s.redo = [];
    return s.info;
  },
  annotate_delete_set: (a) => {
    sessionCheck(a);
    const s = setOf(a);
    sets.delete(s.info.id);
  },
  annotate_queue: (a) => {
    sessionCheck(a);
    return view(setOf(a));
  },
  annotate_label: (a) => {
    sessionCheck(a);
    const s = setOf(a);
    const key = Number(a.key);
    if (!s.info.labels.some((l) => l.key === key)) fail("invalid", "That number key is not one of the labels.");
    return change(
      s,
      (r) => {
        r.skipped = false;
        if (s.info.multi) {
          r.labels = r.labels.includes(key) ? r.labels.filter((k) => k !== key) : [...r.labels, key];
        } else {
          r.labels = [key];
        }
      },
      !s.info.multi,
    );
  },
  annotate_skip: (a) => {
    sessionCheck(a);
    return change(setOf(a), (r) => {
      r.skipped = true;
      r.labels = [];
    }, true);
  },
  annotate_toggle_flag: (a) => {
    sessionCheck(a);
    return change(setOf(a), (r) => {
      r.flagged = !r.flagged;
    }, false);
  },
  annotate_undo: (a) => {
    sessionCheck(a);
    const s = setOf(a);
    const last = s.history.pop();
    if (last) {
      const cur = s.state.get(last.index);
      s.redo.push({
        index: last.index,
        after: cur ? { ...cur, labels: [...cur.labels] } : null,
        nextCursor: s.cursor,
      });
      if (last.before) s.state.set(last.index, last.before);
      else s.state.delete(last.index);
      s.cursor = last.cursor;
    }
    return view(s);
  },
  annotate_redo: (a) => {
    sessionCheck(a);
    const s = setOf(a);
    const last = s.redo.pop();
    if (last) {
      const before = s.state.get(last.index);
      s.history.push({
        index: last.index,
        before: before ? { ...before, labels: [...before.labels] } : null,
        cursor: last.index,
      });
      if (last.after) s.state.set(last.index, last.after);
      else s.state.delete(last.index);
      s.cursor = last.nextCursor;
    }
    return view(s);
  },
  annotate_move_to: (a) => {
    sessionCheck(a);
    const s = setOf(a);
    s.cursor = Math.max(0, Math.min(Number(a.index), s.texts.length - 1));
    return view(s);
  },
  annotate_move_by: (a) => {
    sessionCheck(a);
    const s = setOf(a);
    s.cursor = Math.max(0, Math.min(s.cursor + Number(a.delta), s.texts.length - 1));
    return view(s);
  },
  annotate_records: (a): RecordView[] => {
    sessionCheck(a);
    const s = setOf(a);
    const start = Number(a.start);
    const count = Math.min(Number(a.count), 500);
    return s.texts.slice(start, start + count).map((text, i) => {
      const r = s.state.get(start + i);
      return { index: start + i, text, labels: r?.labels ?? [], skipped: r?.skipped ?? false, flagged: r?.flagged ?? false };
    });
  },
  annotate_pack_make: (a) => {
    sessionCheck(a);
    return saved(`${setOf(a).info.name} pack.khpack`);
  },
  annotate_pack_open: (a) => {
    sessionCheck(a);
    return makeSet(
      { name: "Shared reviews", multi: false, notes: "", labeller: String(a.labeller), labels: [
        { key: 1, name: "Good", description: "", colour: "" },
        { key: 2, name: "Bad", description: "", colour: "" },
      ] },
      buildTexts(),
    );
  },
  annotate_labels_save: (a) => {
    sessionCheck(a);
    return saved(`${setOf(a).info.name} labels.khlabels`);
  },
  annotate_labels_load: (a): LabelsReport => {
    sessionCheck(a);
    const s = setOf(a);
    const labels = new Map<number, number[]>();
    s.texts.forEach((_, i) => labels.set(i, [s.info.labels[i % s.info.labels.length].key]));
    const review = { id: nextReview++, labeller: "Ben", labels, decisions: new Map<number, Decision>() };
    s.reviews.push(review);
    return { reviewId: review.id, labeller: review.labeller, accepted: labels.size, rejectedCount: 0, rejected: [] };
  },
  annotate_reviews: (a): ReviewInfo[] => {
    sessionCheck(a);
    return setOf(a).reviews.map((r) => ({ id: r.id, labeller: r.labeller }));
  },
  annotate_delete_review: (a) => {
    sessionCheck(a);
    const { set, review } = reviewOf(a);
    set.reviews = set.reviews.filter((r) => r !== review);
  },
  annotate_agreement: (a) => {
    sessionCheck(a);
    const { set } = reviewOf(a);
    return agreement(set, Number(a.reviewId)).a;
  },
  annotate_disagreements: (a): DisagreementPage => {
    sessionCheck(a);
    const { set, review } = reviewOf(a);
    const { rows } = agreement(set, review.id);
    const offset = Number(a.offset);
    const limit = Math.min(Number(a.limit), 500);
    return {
      total: rows.length,
      items: rows.slice(offset, offset + limit).map((r) => ({
        index: r.index,
        text: set.texts[r.index],
        labelsA: r.a,
        labelsB: r.b,
        decision: review.decisions.get(r.index) ?? null,
      })),
    };
  },
  annotate_decide: (a): Decision => {
    sessionCheck(a);
    const { set, review } = reviewOf(a);
    const row = agreement(set, review.id).rows.find((r) => r.index === Number(a.index));
    if (!row) fail("invalid", "Those two labellers do not disagree on that record.");
    const choice = a.choice as Choice;
    const labels = choice === "labellerA" ? row.a : choice === "labellerB" ? row.b : (a.otherLabels as number[]);
    const decision: Decision = { choice, labels, decidedBy: String(a.decidedBy) };
    review.decisions.set(row.index, decision);
    return decision;
  },
  annotate_clear_decision: (a) => {
    sessionCheck(a);
    reviewOf(a).review.decisions.delete(Number(a.index));
  },
  annotate_export: (a) => {
    sessionCheck(a);
    const ext = a.format === "jsonl" ? "jsonl" : "csv";
    return saved(`${setOf(a).info.name} labelled.${ext}`);
  },
};
