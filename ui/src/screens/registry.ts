import type { IconName } from "../dom.js";
import type { PaletteCommand } from "../palette.js";
import { t } from "../i18n.js";
import { state } from "../state.js";
import type { Route } from "../types.js";
import { renderAnnotateScreen } from "./annotate/index.js";
import { renderBackupScreen } from "./backup.js";
import {
  destroyActiveCleanGrid,
  renderCleanScreen,
  runCleanRedo,
  runCleanSave,
  runCleanUndo,
} from "./clean.js";
import { renderDashboardsScreen } from "./dashboards/index.js";
import { renderDocsScreen } from "./docs/index.js";
import { renderFilesScreen } from "./files.js";
import { renderHomeScreen } from "./home.js";
import { renderSettingsScreen } from "./settings.js";
import { renderSheetsScreen } from "./sheets/index.js";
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

function unbuiltTool(
  route: Route,
  key: string,
  icon: IconName,
  render: () => ScreenParts,
): ScreenDef {
  return {
    route,
    labelKey: `${route}.railLabel`,
    paletteKey: `${route}.paletteGo`,
    homeDescKey: `${route}.homeDesc`,
    icon,
    group: "tool",
    key,
    built: false,
    render,
  };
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
    unbuiltTool("sheets", "4", "grid2", renderSheetsScreen),
    unbuiltTool("docs", "5", "doc", renderDocsScreen),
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
    unbuiltTool("dashboards", "7", "chart", renderDashboardsScreen),
    unbuiltTool("annotate", "8", "tag", renderAnnotateScreen),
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
