// Picture data cache for the open design. Bytes stay in memory as data: URLs for the active session only.
import { designApi } from "./api.js";

const MAX_CACHED = 50;
/** About 40 MiB of picture files as text, the same total one Slides export may carry. */
const MAX_CACHED_CHARS = 56 * 1024 * 1024;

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

export function pictureUrl(sessionId: string, pictureId: string): string | null {
  forSession(sessionId);
  return ready.get(pictureId) ?? null;
}

export function loadPictures(sessionId: string, ids: string[]): Promise<number> {
  forSession(sessionId);
  const jobs: Promise<void>[] = [];
  const before = ready.size;
  for (const id of new Set(ids)) {
    if (!id || ready.has(id) || failed.has(id)) continue;
    let job = pending.get(id);
    if (!job) {
      job = designApi
        .pictureData(sessionId, id)
        .then((data) => {
          if (owner !== sessionId || pending.get(id) !== job) return;
          const url = `data:${data.mime};base64,${data.base64}`;
          if (ready.size >= MAX_CACHED || cachedChars + url.length > MAX_CACHED_CHARS) {
            failed.add(id);
          } else {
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

export function clearPictures(): void {
  owner = "";
  cachedChars = 0;
  ready.clear();
  failed.clear();
  pending.clear();
}
