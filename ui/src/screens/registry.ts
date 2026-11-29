import type { IconName } from "../dom.js";
import type { PaletteCommand } from "../palette.js";
import { t } from "../i18n.js";
import { state } from "../state.js";
import type { Route } from "../types.js";
import {
  annotateCommands,
  annotateRedo,
  annotateUndo,
  leaveAnnotate,
  renderAnnotateScreen,
} from "./annotate/index.js";
import { renderBackupScreen } from "./backup.js";
import {
  destroyActiveCleanGrid,
  renderCleanScreen,
  runCleanRedo,
  runCleanSave,
  runCleanUndo,
} from "./clean.js";
import {
  dashboardsCommands,
  leaveDashboardsScreen,
  renderDashboardsScreen,
  runDashRedo,
  runDashUndo,
} from "./dashboards/index.js";
import {
  docsCommands,
  docsRedo,
  docsUndo,
  leaveDocsScreen,
  renderDocsScreen,
} from "./docs/index.js";
import { renderFilesScreen } from "./files.js";
import { renderHomeScreen } from "./home.js";
import { renderSettingsScreen } from "./settings.js";
import {
  leaveSheetsScreen,
  renderSheetsScreen,
  sheetsCommands,
  sheetsRedo,
  sheetsUndo,
} from "./sheets/index.js";
import {
  leaveSlides,
  renderSlidesScreen,
  slidesCommands,
  slidesRedo,
  slidesUndo,
} from "./slides/index.js";
import type { ScreenParts } from "./types.js";

export interface ScreenDef {
  route: Route;
  labelKey: string;
  paletteKey: string;
  icon: IconName;
  group: "main" | "tool" | "bottom";
  /** The key pressed with Ctrl, if the screen has one. */
  key?: string;
  /** False shows the "Soon" tag. */
  built: boolean;
  /** Short description for the Home tile. Tools only. */
  homeDescKey?: string;
  render: () => ScreenParts;
  /** Called whenever another screen is drawn. */
  leave?: () => void;
  undo?: () => void;
  redo?: () => void;
  commands?: () => PaletteCommand[];
}

function cleanCommands(): PaletteCommand[] {
  if (!state.cleanSession) return [];
  return [
    { id: "undo", label: t("palette.cleanUndo"), shortcut: "Ctrl+Z", run: () => void runCleanUndo() },
    { id: "redo", label: t("palette.cleanRedo"), shortcut: "Ctrl+Y", run: () => void runCleanRedo() },
    { id: "save", label: t("palette.cleanSave"), run: () => void runCleanSave() },
  ];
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
    {
      route: "clean",
      labelKey: "rail.clean",
      paletteKey: "palette.goClean",
      homeDescKey: "home.toolCleanDesc",
      icon: "clean",
      group: "tool",
      key: "3",
      built: true,
      render: renderCleanScreen,
      leave: destroyActiveCleanGrid,
      undo: () => {
        if (state.cleanSession) void runCleanUndo();
      },
      redo: () => {
        if (state.cleanSession) void runCleanRedo();
      },
      commands: cleanCommands,
    },
    {
      route: "sheets",
      labelKey: "sheets.railLabel",
      paletteKey: "sheets.paletteGo",
      homeDescKey: "sheets.homeDesc",
      icon: "grid2",
      group: "tool",
      key: "4",
      built: true,
      render: renderSheetsScreen,
      leave: leaveSheetsScreen,
      undo: sheetsUndo,
      redo: sheetsRedo,
      commands: sheetsCommands,
    },
    {
      route: "docs",
      labelKey: "docs.railLabel",
      paletteKey: "docs.paletteGo",
      homeDescKey: "docs.homeDesc",
      icon: "doc",
      group: "tool",
      key: "5",
      built: true,
      render: renderDocsScreen,
      leave: leaveDocsScreen,
      undo: docsUndo,
      redo: docsRedo,
      commands: docsCommands,
    },
    {
      route: "slides",
      labelKey: "slides.railLabel",
      paletteKey: "slides.paletteGo",
      homeDescKey: "slides.homeDesc",
      icon: "slides",
      group: "tool",
      key: "6",
      built: true,
      render: renderSlidesScreen,
      leave: leaveSlides,
      undo: slidesUndo,
      redo: slidesRedo,
      commands: slidesCommands,
    },
    {
      route: "dashboards",
      labelKey: "dashboards.railLabel",
      paletteKey: "dashboards.paletteGo",
      homeDescKey: "dashboards.homeDesc",
      icon: "chart",
      group: "tool",
      key: "7",
      built: true,
      render: renderDashboardsScreen,
      leave: leaveDashboardsScreen,
      undo: () => void runDashUndo(),
      redo: () => void runDashRedo(),
      commands: dashboardsCommands,
    },
    {
      route: "annotate",
      labelKey: "annotate.railLabel",
      paletteKey: "annotate.paletteGo",
      homeDescKey: "annotate.homeDesc",
      icon: "tag",
      group: "tool",
      key: "8",
      built: true,
      render: renderAnnotateScreen,
      leave: leaveAnnotate,
      undo: annotateUndo,
      redo: annotateRedo,
      commands: annotateCommands,
    },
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
  ];
}
