import { el, type IconName } from "../dom.js";
import { t } from "../i18n.js";
import type { PaletteCommand } from "../palette.js";
import { shortcutHint } from "../shortcuts.js";
import { renderApp, showError, state } from "../state.js";
import type { Route } from "../types.js";
import { renderBackupScreen } from "./backup.js";
import { renderFilesScreen } from "./files.js";
import { renderHomeScreen } from "./home.js";
import { renderSettingsScreen } from "./settings.js";
import type { ScreenParts } from "./types.js";

export type ToolArea = "data" | "documents" | "design";

export interface AreaDef {
  id: ToolArea;
  labelKey: string;
}

export const TOOL_AREAS: readonly AreaDef[] = [
  { id: "data", labelKey: "area.data" },
  { id: "documents", labelKey: "area.documents" },
  { id: "design", labelKey: "area.design" },
];

export const AREA_LABEL_KEYS: Record<ToolArea, string> = {
  data: "area.data",
  documents: "area.documents",
  design: "area.design",
};

interface BaseScreenDef {
  route: Route;
  labelKey: string;
  paletteKey: string;
  icon: IconName;
  /** The key pressed with Ctrl, if the screen has one. */
  key?: string;
  /** False shows the "Soon" tag. */
  built: boolean;
  render: () => ScreenParts;
  /** Called whenever another screen is drawn. */
  leave?: () => void;
  undo?: () => void;
  redo?: () => void;
  commands?: () => PaletteCommand[];
}

export interface ToolScreenDef extends BaseScreenDef {
  group: "tool";
  /** Which area owns this tool in the rail, Home and search. */
  area: ToolArea;
  /** Short description for the Home tile. */
  homeDescKey?: string;
  /** Catalogue key with comma-separated everyday search words. */
  keywordsKey: string;
}

export interface ChromeScreenDef extends BaseScreenDef {
  group: "main" | "bottom";
}

export type ScreenDef = ToolScreenDef | ChromeScreenDef;

interface LoadedTool {
  render: () => ScreenParts;
  leave?: () => void;
  undo?: () => void;
  redo?: () => void;
  commands?: () => PaletteCommand[];
}

type LazyMeta =
  | Omit<ToolScreenDef, "render" | "leave" | "undo" | "redo" | "commands">
  | Omit<ChromeScreenDef, "render" | "leave" | "undo" | "redo" | "commands">;

const loadedTools = new Map<Route, LoadedTool>();
const loadingTools = new Map<Route, Promise<void>>();
const loadedStyles = new Set<string>();

function loadToolStyle(name: string): Promise<void> {
  if (loadedStyles.has(name) || document.querySelector(`link[href="styles/${name}.css"]`)) {
    loadedStyles.add(name);
    return Promise.resolve();
  }
  loadedStyles.add(name);
  return new Promise((resolve) => {
    const link = document.createElement("link");
    link.rel = "stylesheet";
    link.href = `styles/${name}.css`;
    link.addEventListener("load", () => resolve(), { once: true });
    link.addEventListener("error", () => resolve(), { once: true });
    document.head.appendChild(link);
  });
}

function renderLoadingScreen(labelKey: string): ScreenParts {
  const header = el("div", "topbar");
  const headText = el("div", "topbar-text");
  headText.appendChild(el("h1", "topbar-title", t(labelKey)));
  header.appendChild(headText);

  const body = el("div", "page-body");
  const card = el("div", "card");
  const status = el("p", "muted", t("common.loading"));
  status.setAttribute("role", "status");
  card.appendChild(status);
  body.appendChild(card);

  return { header, body };
}

// Each tool module and stylesheet is loaded once on first open, keeping home-screen start-up light.
function lazyTool(meta: LazyMeta, load: () => Promise<LoadedTool>): ScreenDef {
  return {
    ...meta,
    render: () => {
      const mod = loadedTools.get(meta.route);
      if (mod) return mod.render();
      if (!loadingTools.has(meta.route)) {
        const pending = Promise.all([loadToolStyle(meta.route), load()])
          .then(([, resolved]) => {
            loadedTools.set(meta.route, resolved);
            loadingTools.delete(meta.route);
            if (state.route === meta.route) renderApp();
          })
          .catch((err) => {
            loadingTools.delete(meta.route);
            showError(err);
          });
        loadingTools.set(meta.route, pending);
      }
      return renderLoadingScreen(meta.labelKey);
    },
    leave: () => loadedTools.get(meta.route)?.leave?.(),
    undo: () => loadedTools.get(meta.route)?.undo?.(),
    redo: () => loadedTools.get(meta.route)?.redo?.(),
    commands: () => loadedTools.get(meta.route)?.commands?.() ?? [],
  };
}

function loadClean(): Promise<LoadedTool> {
  return import("./clean.js").then((mod) => ({
    render: mod.renderCleanScreen,
    leave: mod.destroyActiveCleanGrid,
    undo: () => {
      if (state.cleanSession) void mod.runCleanUndo();
    },
    redo: () => {
      if (state.cleanSession) void mod.runCleanRedo();
    },
    commands: () => {
      if (!state.cleanSession) return [];
      return [
        { id: "undo", label: t("palette.cleanUndo"), shortcut: shortcutHint("Z"), run: () => void mod.runCleanUndo() },
        { id: "redo", label: t("palette.cleanRedo"), shortcut: shortcutHint("Y"), run: () => void mod.runCleanRedo() },
        { id: "save", label: t("palette.cleanSave"), run: () => void mod.runCleanSave() },
      ];
    },
  }));
}

function loadSheets(): Promise<LoadedTool> {
  return import("./sheets/index.js").then((mod) => ({
    render: mod.renderSheetsScreen,
    leave: mod.leaveSheetsScreen,
    undo: mod.sheetsUndo,
    redo: mod.sheetsRedo,
    commands: mod.sheetsCommands,
  }));
}

function loadDocs(): Promise<LoadedTool> {
  return import("./docs/index.js").then((mod) => ({
    render: mod.renderDocsScreen,
    leave: mod.leaveDocsScreen,
    undo: mod.docsUndo,
    redo: mod.docsRedo,
    commands: mod.docsCommands,
  }));
}

function loadSlides(): Promise<LoadedTool> {
  return import("./slides/index.js").then((mod) => ({
    render: mod.renderSlidesScreen,
    leave: mod.leaveSlides,
    undo: mod.slidesUndo,
    redo: mod.slidesRedo,
    commands: mod.slidesCommands,
  }));
}

function loadDashboards(): Promise<LoadedTool> {
  return import("./dashboards/index.js").then((mod) => ({
    render: mod.renderDashboardsScreen,
    leave: mod.leaveDashboardsScreen,
    undo: () => void mod.runDashUndo(),
    redo: () => void mod.runDashRedo(),
    commands: mod.dashboardsCommands,
  }));
}

function loadAnnotate(): Promise<LoadedTool> {
  return import("./annotate/index.js").then((mod) => ({
    render: mod.renderAnnotateScreen,
    leave: mod.leaveAnnotate,
    undo: mod.annotateUndo,
    redo: mod.annotateRedo,
    commands: mod.annotateCommands,
  }));
}

function loadPosters(): Promise<LoadedTool> {
  return import("./posters/index.js").then((mod) => ({
    render: mod.renderPostersScreen,
    leave: mod.leavePosters,
    undo: mod.postersUndo,
    redo: mod.postersRedo,
    commands: mod.postersCommands,
  }));
}

function loadHelp(): Promise<LoadedTool> {
  return import("./help/index.js").then((mod) => ({
    render: mod.renderHelpScreen,
    leave: mod.leaveHelpScreen,
  }));
}

// A function, not a constant, because the Home screen and this list import each other.
export function screens(): ScreenDef[] {
  return [
    {
      route: "home",
      labelKey: "rail.home",
      paletteKey: "palette.goHome",
      icon: "home",
      group: "main",
      key: "1",
      built: true,
      render: renderHomeScreen,
    },
    {
      route: "files",
      labelKey: "rail.files",
      paletteKey: "palette.goFiles",
      icon: "folder",
      group: "main",
      key: "2",
      built: true,
      render: renderFilesScreen,
    },
    lazyTool(
      {
        route: "clean",
        labelKey: "rail.clean",
        paletteKey: "palette.goClean",
        homeDescKey: "home.toolCleanDesc",
        keywordsKey: "palette.keywords.clean",
        icon: "clean",
        group: "tool",
        area: "data",
        key: "3",
        built: true,
      },
      loadClean,
    ),
    lazyTool(
      {
        route: "sheets",
        labelKey: "sheets.railLabel",
        paletteKey: "sheets.paletteGo",
        homeDescKey: "sheets.homeDesc",
        keywordsKey: "palette.keywords.sheets",
        icon: "grid2",
        group: "tool",
        area: "data",
        key: "4",
        built: true,
      },
      loadSheets,
    ),
    lazyTool(
      {
        route: "dashboards",
        labelKey: "dashboards.railLabel",
        paletteKey: "dashboards.paletteGo",
        homeDescKey: "dashboards.homeDesc",
        keywordsKey: "palette.keywords.dashboards",
        icon: "chart",
        group: "tool",
        area: "data",
        key: "5",
        built: true,
      },
      loadDashboards,
    ),
    lazyTool(
      {
        route: "annotate",
        labelKey: "annotate.railLabel",
        paletteKey: "annotate.paletteGo",
        homeDescKey: "annotate.homeDesc",
        keywordsKey: "palette.keywords.annotate",
        icon: "tag",
        group: "tool",
        area: "data",
        key: "6",
        built: true,
      },
      loadAnnotate,
    ),
    lazyTool(
      {
        route: "docs",
        labelKey: "docs.railLabel",
        paletteKey: "docs.paletteGo",
        homeDescKey: "docs.homeDesc",
        keywordsKey: "palette.keywords.docs",
        icon: "doc",
        group: "tool",
        area: "documents",
        key: "7",
        built: true,
      },
      loadDocs,
    ),
    lazyTool(
      {
        route: "slides",
        labelKey: "slides.railLabel",
        paletteKey: "slides.paletteGo",
        homeDescKey: "slides.homeDesc",
        keywordsKey: "palette.keywords.slides",
        icon: "slides",
        group: "tool",
        area: "documents",
        key: "8",
        built: true,
      },
      loadSlides,
    ),
    lazyTool(
      {
        route: "posters",
        labelKey: "rail.posters",
        paletteKey: "palette.goPosters",
        homeDescKey: "posters.homeDesc",
        keywordsKey: "palette.keywords.posters",
        icon: "poster",
        group: "tool",
        area: "design",
        key: "9",
        built: false,
      },
      loadPosters,
    ),
    {
      route: "backup",
      labelKey: "rail.backup",
      paletteKey: "palette.goBackup",
      icon: "backup",
      group: "bottom",
      built: true,
      render: renderBackupScreen,
    },
    {
      route: "settings",
      labelKey: "rail.settings",
      paletteKey: "palette.goSettings",
      icon: "settings",
      group: "bottom",
      key: ",",
      built: true,
      render: renderSettingsScreen,
    },
    lazyTool(
      {
        route: "help",
        labelKey: "rail.help",
        paletteKey: "palette.goHelp",
        icon: "search",
        group: "bottom",
        built: true,
      },
      loadHelp,
    ),
  ];
}

export function toolsInArea(area: ToolArea): ToolScreenDef[] {
  return screens().filter(
    (screen): screen is ToolScreenDef => screen.group === "tool" && screen.area === area,
  );
}
