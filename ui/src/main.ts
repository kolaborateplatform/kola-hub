import { api, hasMockBackend, isTauriRuntime } from "./api.js";
import { startCloseListener } from "./close.js";
import { button, clear, el, icon } from "./dom.js";
import { initStrings, t } from "./i18n.js";
import { closePalette, isPaletteOpen, openPalette, type PaletteCommand } from "./palette.js";
import { shortcutHint } from "./shortcuts.js";
import {
  AREA_LABEL_KEYS,
  screens,
  TOOL_AREAS,
  toolsInArea,
  type ScreenDef,
} from "./screens/registry.js";
import {
  applyComfort,
  getHelpOrigin,
  helpQuestionIcon,
  rememberHelpOrigin,
} from "./screens/help/comfort.js";
import type { ScreenParts } from "./screens/types.js";
import { scheduleUpdateCheck } from "./update.js";
import {
  clearNotice,
  navigate,
  openProjectView,
  pickAndOpenProject,
  renderApp,
  setRenderer,
  showError,
  state,
} from "./state.js";

function navButton(screen: ScreenDef): HTMLButtonElement {
  const active = state.route === screen.route;
  const btn = el("button", active ? "rail-nav active" : "rail-nav");
  btn.type = "button";
  btn.setAttribute("aria-current", active ? "page" : "false");
  const navIcon =
    screen.route === "help" ? helpQuestionIcon("ic-md") : icon(screen.icon, "ic-md");
  btn.append(navIcon, el("span", "rail-find-label", t(screen.labelKey)));
  if (screen.route === "help") {
    btn.appendChild(el("span", "rail-find-key", t("help.railKey")));
  } else if (!screen.built) {
    btn.appendChild(el("span", "rail-badge", t("rail.notBuiltTag")));
  }
  btn.addEventListener("click", () => navigate(screen.route));
  return btn;
}

function navButtons(group: ScreenDef["group"]): HTMLButtonElement[] {
  return screens()
    .filter((screen) => screen.group === group)
    .map(navButton);
}

function renderRail(): HTMLElement {
  const rail = el("nav", "rail");
  rail.setAttribute("aria-label", t("app.name"));

  const brand = el("div", "rail-brand");
  const logo = el("div", "rail-logo");
  logo.appendChild(icon("grid", ""));
  const brandText = el("div");
  brandText.append(
    el("div", "rail-app-name", t("app.name")),
    el("div", "rail-tagline", t("app.tagline")),
  );
  brand.append(logo, brandText);

  const projBtn = el("button", "rail-project-btn");
  projBtn.type = "button";
  projBtn.setAttribute("aria-label", t("rail.switchProject"));
  const projText = el("span", "rail-project-text");
  projText.append(
    el("span", "rail-project-label", t("rail.projectLabel")),
    el("span", "rail-project-name", state.activeProject?.name ?? t("rail.noProject")),
  );
  projBtn.append(projText, icon("swap", "ic-sm"));
  projBtn.addEventListener("click", () => void pickAndOpenProject());

  const findBtn = el("button", "rail-find-btn");
  findBtn.type = "button";
  findBtn.append(
    icon("search", "ic-sm"),
    el("span", "rail-find-label", t("rail.findTool")),
    el("span", "rail-find-key", shortcutHint("K")),
  );
  findBtn.addEventListener("click", () => openPalette(buildPaletteCommands(), findBtn));

  const bottom = el("div", "rail-bottom");
  bottom.append(...navButtons("bottom"));

  const offline = el("div", "rail-offline");
  const offText = el("div");
  offText.append(
    el("span", "", t("status.offline")),
    el("span", "rail-offline-sub", t("status.offlineSub")),
  );
  offline.append(icon("offline", "ic-sm"), offText);
  bottom.appendChild(offline);

  const nav = el("div", "rail-scroll");
  nav.append(...navButtons("main"));
  for (const area of TOOL_AREAS) {
    const headingId = `rail-area-${area.id}`;
    const group = el("div", "rail-group");
    group.setAttribute("role", "group");
    group.setAttribute("aria-labelledby", headingId);
    const heading = el("div", "rail-section", t(area.labelKey));
    heading.id = headingId;
    group.append(heading, ...toolsInArea(area.id).map(navButton));
    nav.appendChild(group);
  }
  rail.append(brand, projBtn, findBtn, nav, bottom);
  return rail;
}

function renderNoticeBanner(): HTMLElement | null {
  if (!state.notice) return null;
  const bar = el("div", `notice-bar notice-${state.notice.tone}`);
  bar.setAttribute("role", state.notice.tone === "red" ? "alert" : "status");
  bar.append(
    el("span", "", state.notice.text),
    button(t("common.dismiss"), "ghost", () => clearNotice()),
  );
  return bar;
}

function renderUnavailableScreen(root: HTMLElement): void {
  clear(root);
  const wrap = el("main", "unavailable-wrap");
  const card = el("div", "card unavailable-card");
  card.setAttribute("role", "alert");
  card.append(
    el("h1", "hero-title", "Kola Hub needs the desktop app"),
    el(
      "p",
      "muted mt-sm",
      "This screen cannot run on its own in a web browser. Open Kola Hub from your computer instead.",
    ),
  );
  wrap.appendChild(card);
  root.appendChild(wrap);
}

function currentScreen(): ScreenDef {
  const all = screens();
  return all.find((screen) => screen.route === state.route) ?? all[0];
}

function renderCurrentScreen(): ScreenParts {
  for (const screen of screens()) {
    if (screen.route !== state.route) screen.leave?.();
  }
  return currentScreen().render();
}

function buildPaletteCommands(): PaletteCommand[] {
  const goTo = screens().map((screen) => ({
    id: screen.route,
    label: t(screen.paletteKey),
    area: screen.group === "tool" ? t(AREA_LABEL_KEYS[screen.area]) : undefined,
    keywords: screen.group === "tool" ? t(screen.keywordsKey) : undefined,
    shortcut:
      screen.route === "help"
        ? t("help.railKey")
        : screen.key
          ? shortcutHint(screen.key)
          : undefined,
    run: () => navigate(screen.route),
  }));
  return [
    ...goTo,
    { id: "open", label: t("palette.openFolder"), run: () => void pickAndOpenProject() },
    ...screens().flatMap((screen) => screen.commands?.() ?? []),
  ];
}

function isEditableTarget(target: EventTarget | null): boolean {
  if (!(target instanceof HTMLElement)) return false;
  const tag = target.tagName;
  return tag === "INPUT" || tag === "TEXTAREA" || tag === "SELECT" || target.isContentEditable;
}

function installShortcuts(): void {
  window.addEventListener("keydown", (ev) => {
    if (ev.key === "F1" && !ev.ctrlKey && !ev.metaKey && !ev.altKey && !ev.shiftKey) {
      ev.preventDefault();
      closePalette();
      if (state.route === "help") navigate(getHelpOrigin());
      else navigate("help");
      return;
    }

    if (
      ev.key === "Escape" &&
      state.route === "help" &&
      !isPaletteOpen() &&
      !isEditableTarget(ev.target)
    ) {
      ev.preventDefault();
      navigate(getHelpOrigin());
      return;
    }

    const mod = ev.ctrlKey || ev.metaKey;
    if (!mod) return;
    const key = ev.key.toLowerCase();

    if (key === "k") {
      ev.preventDefault();
      if (isPaletteOpen()) closePalette();
      else openPalette(buildPaletteCommands());
      return;
    }

    const target = screens().find((screen) => screen.key === key);
    if (target) {
      ev.preventDefault();
      closePalette();
      navigate(target.route);
      return;
    }

    if (isEditableTarget(ev.target)) return;
    const screen = currentScreen();
    const action = key === "z" ? screen.undo : key === "y" ? screen.redo : undefined;
    if (action) {
      ev.preventDefault();
      action();
    }
  });
}

async function bootstrap(): Promise<void> {
  const root = document.getElementById("app") as HTMLElement;

  if (!isTauriRuntime() && !(await hasMockBackend())) {
    renderUnavailableScreen(root);
    return;
  }

  if (isTauriRuntime()) {
    try {
      const meta = await api.getMeta();
      if (meta.benchMode) {
        const { runBenchMode } = await import("./bench.js");
        await runBenchMode(root, meta);
        return;
      }
    } catch {
      // Proceed to normal app shell when get_meta is unavailable or not in bench mode.
    }
  }

  try {
    const [catalogue, info, settings, recent] = await Promise.all([
      api.strings(),
      api.appInfo(),
      api.settingsGet(),
      api.projectsRecent(),
    ]);
    initStrings(catalogue);
    state.version = info.version;
    state.settings = settings;
    applyComfort(settings);
    state.recentProjects = recent;
    document.title = t("app.title");
    // Print styles add page margins on macOS only, where the print window gives none.
    document.documentElement.classList.toggle("os-mac", navigator.userAgent.includes("Mac"));

    const firstAvailable = recent.find((p) => p.available);
    if (firstAvailable) {
      await openProjectView(await api.projectOpen(firstAvailable.id));
    }
  } catch (err) {
    showError(err);
  }

  setRenderer(() => {
    rememberHelpOrigin(state.route);
    clear(root);
    const shell = el("div", "app-shell");
    const main = el("main", "main-col");
    const { header, body } = renderCurrentScreen();
    main.appendChild(header);
    const notice = renderNoticeBanner();
    if (notice) main.appendChild(notice);
    main.appendChild(body);
    shell.append(renderRail(), main);
    root.appendChild(shell);
  });

  installShortcuts();
  startCloseListener();
  renderApp();
  scheduleUpdateCheck();
}

void bootstrap();
