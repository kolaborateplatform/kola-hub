// Real pictures for the slides. The bytes come from the engine one picture at a time and are kept as data
// addresses for the open deck only, so a closed deck leaves nothing behind.
import { slidesApi } from "./api.js";

const MAX_CACHED = 50;

let owner = "";
const ready = new Map<string, string>();
const failed = new Set<string>();
const pending = new Map<string, Promise<void>>();

function forSession(sessionId: string): void {
  if (owner === sessionId) return;
  owner = sessionId;
  ready.clear();
  failed.clear();
  pending.clear();
}

/** The picture as an address an image can show, or null while it is loading or when it cannot be shown. */
export function pictureUrl(sessionId: string, pictureId: string): string | null {
  forSession(sessionId);
  return ready.get(pictureId) ?? null;
}

/**
 * Loads the pictures that are not yet known and says how many arrived. Never fails: a picture that cannot be
 * had stays a labelled box.
 */
export function loadPictures(sessionId: string, ids: string[]): Promise<number> {
  forSession(sessionId);
  const jobs: Promise<void>[] = [];
  const before = ready.size;
  for (const id of new Set(ids)) {
    if (ready.has(id) || failed.has(id)) continue;
    let job = pending.get(id);
    if (!job) {
      job = slidesApi
        .pictureData(sessionId, id)
        .then((data) => {
          if (owner !== sessionId) return;
          if (ready.size >= MAX_CACHED) failed.add(id);
          else ready.set(id, `data:${data.mime};base64,${data.base64}`);
        })
        .catch(() => {
          if (owner === sessionId) failed.add(id);
        })
        .finally(() => {
          if (owner === sessionId) pending.delete(id);
        });
      pending.set(id, job);
    }
    jobs.push(job);
  }
  return Promise.all(jobs).then(() => ready.size - before);
}

/** Forgets every picture. Called when a deck closes. */
export function clearPictures(): void {
  owner = "";
  ready.clear();
  failed.clear();
  pending.clear();
}
