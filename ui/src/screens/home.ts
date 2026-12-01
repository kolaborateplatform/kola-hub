import { api } from "../api.js";
import { badge, button, el, icon, progressBar, type IconName } from "../dom.js";
import { formatBytes, formatRelativeTime, hasString, t } from "../i18n.js";
import {
  createAndOpenProject,
  navigate,
  openExampleProject,
  openProjectFolder,
  openProjectView,
  pickAndOpenProject,
  renderApp,
  setNotice,
  showError,
  state,
} from "../state.js";
import type { RecentProject } from "../types.js";
import { TOOL_AREAS, toolsInArea, type ToolScreenDef } from "./registry.js";
import { updateNotice } from "../update.js";

let showNewProjectForm = false;
let newProjectDraft = "";
let creatingProject = false;

function hasRecovery(): boolean {
  const rec = state.activeProject?.recovered;
  if (!rec) return false;
  return rec.finishedMoves > 0 || rec.rolledBack > 0 || rec.recovered > 0 || rec.dropped > 0;
}

function openNewProjectForm(): void {
  showNewProjectForm = true;
  newProjectDraft = t("home.newProjectDefault");
  renderApp();
}

function closeNewProjectForm(): void {
  showNewProjectForm = false;
  newProjectDraft = "";
  renderApp();
}

function renderNewProjectForm(): HTMLElement {
  const form = el("form", "card card-soft-green stack-sm");
  const label = el("label", "field-label", t("home.newProjectLabel"));
  label.htmlFor = "kh-new-project-name";

  const input = el("input", "inp");
  input.id = "kh-new-project-name";
  input.type = "text";
  input.value = newProjectDraft || t("home.newProjectDefault");
  input.maxLength = 100;
  input.disabled = creatingProject;
  input.addEventListener("input", () => {
    newProjectDraft = input.value;
  });

  const submitBtn = el("button", "btn btn-primary");
  submitBtn.type = "submit";
  submitBtn.disabled = creatingProject;
  submitBtn.append(icon("plus", "ic-sm"), el("span", "", t("home.newProjectCreate")));

  const cancelBtn = button(t("common.cancel"), "outline", () => {
    closeNewProjectForm();
  });
  cancelBtn.disabled = creatingProject;

  const actions = el("div", "btn-row");
  actions.append(submitBtn, cancelBtn);

  form.addEventListener("keydown", (ev) => {
    if (ev.key === "Escape") {
      ev.preventDefault();
      closeNewProjectForm();
    }
  });

  form.addEventListener("submit", (ev) => {
    ev.preventDefault();
    if (creatingProject) return;
    const chosen = input.value;
    creatingProject = true;
    renderApp();
    void createAndOpenProject(chosen).then((view) => {
      creatingProject = false;
      if (view) {
        showNewProjectForm = false;
        newProjectDraft = "";
        setNotice("green", t("home.newProjectCreated", { name: view.name }));
      } else {
        renderApp();
      }
    });
  });

  form.append(label, input, actions);
  queueMicrotask(() => {
    if (document.activeElement !== input) {
      input.focus();
      input.select();
    }
  });
  return form;
}

function wrapped(child: HTMLElement): HTMLElement {
  const box = el("div");
  box.appendChild(child);
  return box;
}

function renderBigAction(
  title: string,
  desc: string,
  iconName: IconName,
  primary: boolean,
  onClick: () => void,
): HTMLButtonElement {
  const tile = el("button", primary ? "tool-tile card-soft-green" : "tool-tile");
  tile.type = "button";
  tile.appendChild(icon(iconName, "ic-md"));
  const info = el("div", "tile-body");
  info.append(el("div", "card-title-sm", title), el("div", "muted", desc));
  tile.appendChild(info);
  tile.addEventListener("click", onClick);
  return tile;
}

function renderRecentCard(proj: RecentProject): HTMLElement {
  const isActive = state.activeProject?.id === proj.id;
  const card = el("div", isActive ? "card card-active project-card" : "card project-card");

  const top = el("div", "row-between");
  top.appendChild(icon("folder", "ic-md"));
  if (isActive) {
    top.appendChild(badge(t("home.projectActive"), "green"));
  } else if (proj.available) {
    top.appendChild(badge(t("home.projectAvailable"), "grey"));
  } else {
    top.appendChild(badge(t("home.projectMissing"), "amber"));
  }

  const name = el("div", "card-title-sm", proj.name);
  const when = el("div", "muted", t("home.lastOpened", { when: formatRelativeTime(proj.lastOpened) }));

  const actions = el("div", "btn-row");
  if (!isActive && proj.available) {
    actions.appendChild(
      button(t("home.projectOpen"), "primary", async () => {
        try {
          await openProjectView(await api.projectOpen(proj.id));
        } catch (err) {
          showError(err);
        }
      }),
    );
  }
  if (proj.available) {
    actions.appendChild(
      button(t("home.projectShowFolder"), "outline", () => {
        void openProjectFolder(proj.id);
      }, "folder"),
    );
  }
  actions.appendChild(
    button(t("home.projectForget"), "ghost", async () => {
      try {
        await api.projectForget(proj.id);
        if (state.activeProject?.id === proj.id) {
          state.activeProject = null;
          state.files = [];
          state.trash = [];
        }
        state.recentProjects = await api.projectsRecent();
        renderApp();
      } catch (err) {
        showError(err);
      }
    }),
  );

  card.append(top, name, when, actions);
  return card;
}

function renderToolTile(tool: ToolScreenDef): HTMLElement {
  const tile = el("button", tool.built ? "tool-tile" : "tool-tile tool-tile-dashed");
  tile.type = "button";
  tile.appendChild(icon(tool.icon, "ic-md"));
  const info = el("div", "tile-body");
  const taskKey = `home.task.${tool.route}`;
  if (hasString(taskKey)) {
    info.appendChild(el("div", "card-title-sm", t(taskKey)));
    info.appendChild(el("div", "muted", t(tool.labelKey)));
  } else {
    info.appendChild(el("div", "card-title-sm", t(tool.labelKey)));
    if (tool.homeDescKey) info.appendChild(el("div", "muted", t(tool.homeDescKey)));
  }
  tile.appendChild(info);
  if (!tool.built) tile.appendChild(badge(t("rail.notBuiltTag"), "grey"));
  tile.addEventListener("click", () => navigate(tool.route));
  return tile;
}

function renderToolsSection(): HTMLElement {
  const section = el("section", "section");
  section.appendChild(el("h2", "section-title", t("home.toolsHeading")));
  for (const area of TOOL_AREAS) {
    const group = el("div", "home-area-group");
    const headingId = `home-area-${area.id}`;
    group.setAttribute("role", "group");
    group.setAttribute("aria-labelledby", headingId);
    const heading = el("h3", "home-area-title", t(area.labelKey));
    heading.id = headingId;
    const grid = el("div", "grid-2");
    grid.append(...toolsInArea(area.id).map(renderToolTile));
    group.append(heading, grid);
    section.appendChild(group);
  }
  return section;
}

function renderBottomCards(): HTMLElement {
  const grid = el("div", "grid-2");

  const diskCard = el("div", "card");
  diskCard.appendChild(el("h2", "card-title", t("home.diskHeading")));
  if (state.activeProject) {
    const { usedBytes, limitBytes, status } = state.activeProject.budget;
    const pct = limitBytes > 0 ? Math.round((usedBytes / limitBytes) * 100) : 0;
    diskCard.appendChild(
      el("p", "muted", t("home.diskUsage", { used: formatBytes(usedBytes), limit: formatBytes(limitBytes) })),
    );
    diskCard.appendChild(progressBar(pct));
    if (status === "warn") {
      diskCard.appendChild(el("div", "note note-amber mt-sm", t("home.diskWarn")));
    } else if (status === "over") {
      diskCard.appendChild(el("div", "note note-amber mt-sm", t("home.diskOver")));
    }
  } else {
    diskCard.appendChild(el("p", "muted", t("home.diskNoProject")));
  }

  const trashCard = el("div", "card");
  trashCard.appendChild(el("h2", "card-title", t("home.trashHeading")));
  if (state.trash.length > 0) {
    const itemsText = t("items.count", undefined, state.trash.length);
    const daysText = t("days.count", undefined, state.settings.trashRetentionDays);
    trashCard.appendChild(el("p", "muted", t("home.trashSummary", { items: itemsText, days: daysText })));
  } else {
    trashCard.appendChild(el("p", "muted", t("home.trashEmpty")));
  }
  const trashActions = el("div", "mt-sm");
  trashActions.appendChild(button(t("home.trashOpen"), "outline", () => navigate("backup"), "trash"));
  trashCard.appendChild(trashActions);

  grid.append(diskCard, trashCard);
  return grid;
}

function renderFirstRunScreen(): { header: HTMLElement; body: HTMLElement } {
  const header = el("div", "topbar");
  const headText = el("div", "topbar-text");
  headText.append(
    el("h1", "topbar-title", t("home.title")),
    el("div", "topbar-sub", t("home.subtitle", { version: state.version })),
  );
  header.appendChild(headText);

  const body = el("div", "page-body");
  const update = updateNotice();
  if (update) body.appendChild(update);

  const card = el("div", "card first-run-card stack-md");
  const intro = el("div", "stack-xs");
  intro.append(
    // The wrapper keeps the tag its own width inside the column.
    wrapped(badge(t("home.firstRunTag"), "grey")),
    el("h2", "hero-title", t("home.firstRunTitle")),
    el("p", "hero-sub", t("home.firstRunBody")),
  );

  const actions = el("div", "stack-sm");
  actions.appendChild(
    renderBigAction(t("home.tryExample"), t("home.tryExampleDesc"), "doc", true, () => {
      void openExampleProject().then((opened) => {
        if (opened) setNotice("green", t("home.exampleOpened"));
      });
    }),
  );
  actions.appendChild(
    renderBigAction(t("home.startNew"), t("home.startNewDesc"), "plus", false, () => {
      if (showNewProjectForm) {
        closeNewProjectForm();
      } else {
        openNewProjectForm();
      }
    }),
  );
  if (showNewProjectForm) {
    actions.appendChild(renderNewProjectForm());
  }
  actions.appendChild(
    renderBigAction(t("home.openExisting"), t("home.openExistingDesc"), "folder", false, () => {
      void pickAndOpenProject();
    }),
  );

  const offlineRow = el("div", "lv");
  const offlineText = el("div");
  offlineText.append(
    el("div", "bold", t("home.firstRunOfflineHeading")),
    el("div", "muted", t("home.firstRunOfflineBody")),
  );
  offlineRow.append(icon("offline", "ic-md"), offlineText);

  card.append(intro, actions, offlineRow);
  body.appendChild(card);
  return { header, body };
}

export function renderHomeScreen(): { header: HTMLElement; body: HTMLElement } {
  if (state.recentProjects.length === 0 && !state.activeProject) {
    return renderFirstRunScreen();
  }

  const header = el("div", "topbar");
  const headText = el("div", "topbar-text");
  headText.append(
    el("h1", "topbar-title", t("home.title")),
    el("div", "topbar-sub", t("home.subtitle", { version: state.version })),
  );
  const headActions = el("div", "topbar-actions");
  headActions.append(
    button(t("home.startNew"), "primary", () => {
      if (showNewProjectForm) {
        closeNewProjectForm();
      } else {
        openNewProjectForm();
      }
    }, "plus"),
    button(t("home.openExisting"), "outline", () => {
      void pickAndOpenProject();
    }, "folder"),
  );
  header.append(headText, headActions);

  const body = el("div", "page-body");
  const update = updateNotice();
  if (update) body.appendChild(update);
  if (hasRecovery()) {
    body.appendChild(el("div", "note note-green", t("home.recoveredNotice")));
  }
  if (showNewProjectForm) {
    body.appendChild(renderNewProjectForm());
  }

  const hero = el("div", "hero");
  const summaryText =
    state.recentProjects.length === 0
      ? t("home.summaryEmpty")
      : t("home.summaryProjects", undefined, state.recentProjects.length);
  hero.append(el("div", "hero-title", t("home.greeting")), el("div", "hero-sub", summaryText));
  body.appendChild(hero);

  const recentSec = el("section", "section");
  recentSec.appendChild(el("h2", "section-title", t("home.recentHeading")));
  if (state.recentProjects.length === 0) {
    const emptyCard = el("div", "card");
    emptyCard.appendChild(el("p", "muted", t("home.recentEmpty")));
    const row = el("div", "btn-row mt-sm");
    row.append(
      button(t("home.tryExample"), "primary", () => {
        void openExampleProject().then((opened) => {
          if (opened) setNotice("green", t("home.exampleOpened"));
        });
      }, "doc"),
      button(t("home.openExisting"), "outline", () => {
        void pickAndOpenProject();
      }, "folder"),
    );
    emptyCard.appendChild(row);
    recentSec.appendChild(emptyCard);
  } else {
    const grid = el("div", "grid-3");
    for (const proj of state.recentProjects) {
      grid.appendChild(renderRecentCard(proj));
    }
    recentSec.appendChild(grid);
  }
  body.appendChild(recentSec);
  body.appendChild(renderToolsSection());
  body.appendChild(renderBottomCards());

  return { header, body };
}
