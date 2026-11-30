// Real pictures for the slides. The bytes come from the engine one picture at a time and are kept as data
// addresses for the open deck only, so a closed deck leaves nothing behind.
import { slidesApi } from "./api.js";

const MAX_CACHED = 50;
/** Text size of the cached data addresses. Decoded pixels cost far more, so this stays well under the limit. */
const MAX_CACHED_CHARS = 24 * 1024 * 1024;

let owner = "";
const ready = new Map<string, string>();
let cachedChars = 0;
const failed = new Set<string>();
const pending = new Map<string, Promise<void>>();

function forSession(sessionId: string): void {
  if (owner === sessionId) return;
  owner = sessionId;
  ready.clear();
  cachedChars = 0;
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
          // Dropped by keepOnly while on its way: the picture is no longer wanted.
          if (owner !== sessionId || pending.get(id) !== job) return;
          const url = `data:${data.mime};base64,${data.base64}`;
          if (ready.size >= MAX_CACHED || cachedChars + url.length > MAX_CACHED_CHARS) failed.add(id);
          else {
            ready.set(id, url);
            cachedChars += url.length;
          }
        })
        .catch(() => {
          if (owner === sessionId && pending.get(id) === job) failed.add(id);
        })
        .finally(() => {
          if (owner === sessionId && pending.get(id) === job) pending.delete(id);
        });
      pending.set(id, job);
    }
    jobs.push(job);
  }
  return Promise.all(jobs).then(() => ready.size - before);
}

/**
 * Keeps only these pictures, so the editor holds the pictures of the slide on screen and nothing else. The
 * engine has no small preview command (no image decoder is a dependency), so releasing is how memory stays bounded.
 */
export function keepOnly(sessionId: string, ids: string[]): void {
  forSession(sessionId);
  const keep = new Set(ids);
  for (const [id, url] of ready) {
    if (keep.has(id)) continue;
    ready.delete(id);
    cachedChars -= url.length;
  }
  for (const id of failed) if (!keep.has(id)) failed.delete(id);
  for (const id of pending.keys()) if (!keep.has(id)) pending.delete(id);
}

/** Forgets every picture. Called when a deck closes. */
export function clearPictures(): void {
  owner = "";
  cachedChars = 0;
  ready.clear();
  failed.clear();
  pending.clear();
}
