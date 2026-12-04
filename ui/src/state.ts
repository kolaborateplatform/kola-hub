import { api, extractErrorMessage } from "./api.js";
import type {
  CleanSession,
  CleanTab,
  FileRow,
  Profile,
  ProjectView,
  RecentProject,
  ReuseResult,
  Route,
  Settings,
  SpellingGroup,
  Step,
  TrashItem, CleanState } from "./types.js";

export interface SpellingSuggestion {
  column: string;
  groups: SpellingGroup[];
}

export interface AppState {
  route: Route;
  version: string;
  settings: Settings;
  recentProjects: RecentProject[];
  activeProject: ProjectView | null;
  files: FileRow[];
  selectedFileId: string | null;
  trash: TrashItem[];
  cleanFileId: string | null;
  cleanSession: CleanSession | null;
  cleanProfile: Profile | null;
  cleanSpellingSuggestions: SpellingSuggestion[];
  cleanTab: CleanTab;
  cleanPreviewStep: Step | null;
  cleanReuseResult: ReuseResult | null;
  notice: { tone: "green" | "amber" | "red"; text: string } | null;
}

const DEFAULT_LIMIT = 5 * 1024 * 1024 * 1024;
const SUCCESS_NOTICE_MS = 8000;
const MAX_SPELLING_DISTINCT = 200;
const MAX_RECENT_ERROR_CODES = 10;
const recentErrorCodes: string[] = [];

export const state: AppState = {
  route: "home",
  version: "0.5.0",
  settings: {
    language: "en",
    updateCheck: true,
    storageLimit: DEFAULT_LIMIT,
    trashRetentionDays: 30,
    labellerName: null,
    aiAccess: false,
    helperName: null,
    helperContact: null,
    textSize: "normal",
    highContrast: false,
  },
  recentProjects: [],
  activeProject: null,
  files: [],
  selectedFileId: null,
  trash: [],
  cleanFileId: null,
  cleanSession: null,
  cleanProfile: null,
  cleanSpellingSuggestions: [],
  cleanTab: "profile",
  cleanPreviewStep: null,
  cleanReuseResult: null,
  notice: null,
};

let renderCallback: (() => void) | null = null;
let noticeTimer: ReturnType<typeof setTimeout> | null = null;

function cancelNoticeTimer(): void {
  if (noticeTimer !== null) {
    clearTimeout(noticeTimer);
    noticeTimer = null;
  }
}

export function setRenderer(fn: () => void): void {
  renderCallback = fn;
}

export function renderApp(): void {
  if (renderCallback) {
    renderCallback();
  }
}

export function setNotice(tone: "green" | "amber" | "red", text: string): void {
  cancelNoticeTimer();
  state.notice = { tone, text };
  if (tone === "green") {
    noticeTimer = setTimeout(() => {
      noticeTimer = null;
      if (state.notice?.tone === "green") {
        state.notice = null;
        renderApp();
      }
    }, SUCCESS_NOTICE_MS);
  }
  renderApp();
}

export function clearNotice(): void {
  cancelNoticeTimer();
  state.notice = null;
  renderApp();
}

export function clearSuccessNotice(): void {
  if (state.notice?.tone === "green") {
    cancelNoticeTimer();
    state.notice = null;
  }
}

/** Removes any message, errors included, when the person starts something new. */
export function dropNotice(): void {
  cancelNoticeTimer();
  state.notice = null;
}

function extractSafeErrorCode(err: unknown): string {
  if (err && typeof err === "object") {
    const code = (err as Record<string, unknown>).code;
    if (typeof code === "string") {
      const trimmed = code.trim();
      if (/^[a-z0-9._-]{1,64}$/i.test(trimmed)) return trimmed;
    }
  }
  return "unknown";
}

/** In-memory list of recent error codes only (never messages, which could hold file names). */
export function getRecentErrorCodes(): readonly string[] {
  return recentErrorCodes;
}

export function showError(err: unknown): void {
  recentErrorCodes.push(extractSafeErrorCode(err));
  if (recentErrorCodes.length > MAX_RECENT_ERROR_CODES) {
    recentErrorCodes.shift();
  }
  setNotice("red", extractErrorMessage(err));
}

// Each look at the table gets a number. Only the newest one may change what is shown.
let latestScan = 0;

/** Looks for look alike spellings one column at a time, then redraws. The table is usable meanwhile. */
async function scanSpellingSuggestions(sessionId: string, profile: Profile, scan: number): Promise<void> {
  const candidates = profile.columns.filter(
    (col) => col.detectedType === "text" && col.distinct <= MAX_SPELLING_DISTINCT,
  );
  const found: SpellingSuggestion[] = [];
  for (const col of candidates) {
    if (scan !== latestScan) return;
    const groups = await api.cleanSuggestGroups(sessionId, col.name).catch(() => []);
    if (groups.length > 0) found.push({ column: col.name, groups });
  }
  if (scan !== latestScan || state.cleanSession?.sessionId !== sessionId) return;
  state.cleanSpellingSuggestions = found;
  if (found.length > 0 && state.route === "clean") renderApp();
}

export async function refreshProjectData(): Promise<void> {
  if (!state.activeProject) {
    state.files = [];
    state.trash = [];
    return;
  }
  const pid = state.activeProject.id;
  const [files, trash] = await Promise.all([api.filesList(pid), api.trashList(pid)]);
  state.files = files;
  state.trash = trash;
  if (state.selectedFileId && !files.some((f) => f.id === state.selectedFileId)) {
    state.selectedFileId = null;
  }
}

type ProjectSwitchGuard = (nextProjectId: string) => Promise<boolean>;

const projectSwitchGuards = new Set<ProjectSwitchGuard>();

/** Lets a screen block a folder switch when its open work cannot be safely closed. */
export function registerProjectSwitchGuard(guard: ProjectSwitchGuard): void {
  projectSwitchGuards.add(guard);
}

/** False when a screen's open work means the folder cannot be changed yet. The screen says why. */
async function canSwitchTo(nextProjectId: string): Promise<boolean> {
  if (!state.activeProject || state.activeProject.id === nextProjectId) return true;
  for (const guard of projectSwitchGuards) {
    if (!(await guard(nextProjectId))) return false;
  }
  return true;
}

export async function openProjectView(view: ProjectView): Promise<boolean> {
  // A message about the last attempt to open a folder no longer applies.
  dropNotice();
  if (!(await canSwitchTo(view.id))) return false;
  latestOpen += 1;
  if (state.cleanSession) {
    await api.cleanClose(state.cleanSession.sessionId).catch(() => undefined);
    state.cleanFileId = null;
    state.cleanSession = null;
    state.cleanProfile = null;
    state.cleanSpellingSuggestions = [];
    state.cleanPreviewStep = null;
    state.cleanReuseResult = null;
  }
  state.activeProject = view;
  state.recentProjects = await api.projectsRecent();
  await refreshProjectData();
  renderApp();
  return true;
}

export async function pickAndOpenProject(): Promise<boolean> {
  try {
    const view = await api.projectPick();
    if (!view) return false;
    return await openProjectView(view);
  } catch (err) {
    showError(err);
    return false;
  }
}

export async function createAndOpenProject(name: string): Promise<ProjectView | null> {
  try {
    // Asked before the folder is made, so a refusal leaves nothing behind. A new folder has no id yet.
    dropNotice();
    if (!(await canSwitchTo(""))) return null;
    const view = await api.projectCreate(name);
    const opened = await openProjectView(view);
    return opened ? view : null;
  } catch (err) {
    showError(err);
    return null;
  }
}

export async function openExampleProject(): Promise<boolean> {
  try {
    const view = await api.projectOpenExample();
    return await openProjectView(view);
  } catch (err) {
    showError(err);
    return false;
  }
}

export async function openProjectFolder(projectId: string): Promise<void> {
  try {
    await api.projectOpenInFileManager(projectId);
  } catch (err) {
    showError(err);
  }
}

// Opening a large file is slow, so only the answer to the latest request may be shown.
let latestOpen = 0;

export async function openCleanFile(fileId: string, sheet?: string): Promise<void> {
  if (!state.activeProject) return;
  clearSuccessNotice();
  const request = ++latestOpen;
  const previous = state.cleanSession;
  try {
    // A new sheet opens beside the old one, so a sheet that fails to open leaves the person's work on screen.
    if (previous && sheet === undefined) {
      await api.cleanClose(previous.sessionId).catch(() => undefined);
      state.cleanFileId = null;
      state.cleanSession = null;
    }
    const session = await api.cleanOpen(state.activeProject.id, fileId, sheet);
    let profile: Profile;
    try {
      profile = await api.cleanProfile(session.sessionId);
    } catch (err) {
      await api.cleanClose(session.sessionId).catch(() => undefined);
      throw err;
    }
    if (request !== latestOpen) {
      await api.cleanClose(session.sessionId).catch(() => undefined);
      return;
    }
    if (previous && sheet !== undefined) {
      await api.cleanClose(previous.sessionId).catch(() => undefined);
    }
    state.cleanFileId = fileId;
    state.cleanSession = session;
    state.cleanProfile = profile;
    state.cleanSpellingSuggestions = [];
    if (sheet === undefined) state.cleanTab = "profile";
    state.cleanPreviewStep = null;
    state.cleanReuseResult = null;
    state.route = "clean";
    renderApp();
    void scanSpellingSuggestions(session.sessionId, profile, ++latestScan);
  } catch (err) {
    showError(err);
  }
}

export async function refreshCleanProfile(): Promise<void> {
  if (!state.cleanSession) return;
  const sessionId = state.cleanSession.sessionId;
  const scan = ++latestScan;
  const profile = await api.cleanProfile(sessionId);
  if (scan !== latestScan || state.cleanSession?.sessionId !== sessionId) return;
  state.cleanProfile = profile;
  state.cleanSpellingSuggestions = [];
  void scanSpellingSuggestions(sessionId, profile, scan);
}

/** Takes a Clean reply only if the file it was asked about is still the open one. */
export function applyCleanState(sessionId: string, next: CleanState): void {
  if (state.cleanSession?.sessionId === sessionId) state.cleanSession.state = next;
}

export function navigate(route: Route): void {
  clearSuccessNotice();
  // A warning or error belongs to the screen it was raised on.
  if (route !== state.route) state.notice = null;
  // A file still opening must not pull the person back to Clean after they moved on.
  latestOpen += 1;
  state.route = route;
  renderApp();
}
