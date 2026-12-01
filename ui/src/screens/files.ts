import { api } from "../api.js";
import { badge, button, el, icon, type IconName } from "../dom.js";
import { formatBytes, t } from "../i18n.js";
import {
  navigate,
  openCleanFile,
  openExampleProject,
  openProjectFolder,
  pickAndOpenProject,
  refreshProjectData,
  renderApp,
  setNotice,
  showError,
  state,
} from "../state.js";
import type { FileRow } from "../types.js";

type Tool = "clean" | "docs" | "dashboards" | "slides" | "posters";

interface KindInfo {
  typeKey: string;
  tool: Tool | null;
  /** Docs makes a new Markdown copy of a Word file instead of opening it. */
  imports?: boolean;
}

const KINDS: Record<FileRow["kind"], KindInfo> = {
  csv: { typeKey: "files.typeCsv", tool: "clean" },
  xlsx: { typeKey: "files.typeExcel", tool: "clean" },
  markdown: { typeKey: "files.typeMarkdown", tool: "docs" },
  word: { typeKey: "files.typeWord", tool: "docs", imports: true },
  dashboard: { typeKey: "files.typeDashboard", tool: "dashboards" },
  slides: { typeKey: "files.typeSlides", tool: "slides" },
  design: { typeKey: "files.typeDesign", tool: "posters" },
  other: { typeKey: "files.typeOther", tool: null },
};

const TOOL_ICON: Record<Tool, IconName> = {
  clean: "clean",
  docs: "doc",
  dashboards: "chart",
  slides: "slides",
  posters: "poster",
};

function toolOf(file: FileRow): Tool | null {
  return KINDS[file.kind].tool;
}

function typeLabel(file: FileRow): string {
  return t(KINDS[file.kind].typeKey);
}

function fileIcon(file: FileRow): IconName {
  const tool = toolOf(file);
  return tool ? TOOL_ICON[tool] : "folder";
}

/** Takes the person to the tool that opens the file, and opens it there. */
function openInTool(file: FileRow): void {
  const info = KINDS[file.kind];
  switch (info.tool) {
    case "clean":
      void openCleanFile(file.id);
      break;
    case "docs":
      navigate("docs");
      void import("./docs/actions.js")
        .then(({ openDoc, importWord }) => (info.imports ? importWord(file.id) : openDoc(file.id)))
        .catch(showError);
      break;
    case "dashboards":
      navigate("dashboards");
      void import("./dashboards/store.js")
        .then(({ openDashSaved }) => openDashSaved(file.id))
        .catch(showError);
      break;
    case "slides":
      navigate("slides");
      void import("./slides/store.js")
        .then(({ openDeck }) => openDeck(file.id))
        .catch(showError);
      break;
    case "posters":
      navigate("posters");
      void import("./posters/store.js")
        .then(({ openDesign }) => openDesign(file.id))
        .catch(showError);
      break;
    default:
      break;
  }
}

function isExcelFile(name: string): boolean {
  const lower = name.toLowerCase();
  return lower.endsWith(".xlsx") || lower.endsWith(".xls");
}

async function importReceivedFile(): Promise<void> {
  if (!state.activeProject) return;
  try {
    const imported = await api.fileImport(state.activeProject.id);
    if (!imported) return;
    await refreshProjectData();
    state.selectedFileId = imported.id;
    setNotice("green", t("files.importedNotice", { name: imported.name }));
  } catch (err) {
    showError(err);
  }
}

function renderFileList(): HTMLElement {
  const tableWrap = el("div", "data-table");
  tableWrap.setAttribute("role", "table");
  tableWrap.setAttribute("aria-label", t("files.title"));
  const head = el("div", "dt-row dt-head files-cols");
  head.setAttribute("role", "row");
  for (const key of ["files.colName", "files.colType", "files.colSize", "files.colOpensIn"]) {
    const colHead = el("div", "dt-cell", t(key));
    colHead.setAttribute("role", "columnheader");
    head.appendChild(colHead);
  }
  tableWrap.appendChild(head);

  if (state.files.length === 0) {
    const empty = el("div", "dt-empty stack-sm");
    empty.appendChild(el("div", "", t("files.empty")));
    const row = el("div", "btn-row");
    row.appendChild(
      button(t("files.importFile"), "primary", () => {
        void importReceivedFile();
      }, "plus"),
    );
    empty.appendChild(row);
    tableWrap.appendChild(empty);
    return tableWrap;
  }

  for (const file of state.files) {
    const selected = state.selectedFileId === file.id;
    const row = el("button", selected ? "dt-row dt-row-btn files-cols selected" : "dt-row dt-row-btn files-cols");
    row.type = "button";
    row.setAttribute("role", "row");
    row.setAttribute("aria-pressed", String(selected));

    const nameCell = el("div", "dt-cell file-name-cell");
    nameCell.setAttribute("role", "cell");
    nameCell.append(icon(fileIcon(file), "ic-sm"), el("span", "truncate", file.name));

    const typeCell = el("div", "dt-cell");
    typeCell.setAttribute("role", "cell");
    typeCell.appendChild(
      badge(typeLabel(file), toolOf(file) ? "green" : "grey"),
    );

    const sizeCell = el("div", "dt-cell", formatBytes(file.sizeBytes));
    sizeCell.setAttribute("role", "cell");
    const opensCell = el(
      "div",
      "dt-cell",
      toolOf(file) ? t(`files.opensIn.${toolOf(file)}`) : t("files.opensInUnsupported"),
    );
    opensCell.setAttribute("role", "cell");

    row.append(nameCell, typeCell, sizeCell, opensCell);
    row.addEventListener("click", () => {
      state.selectedFileId = file.id;
      renderApp();
    });
    tableWrap.appendChild(row);
  }

  return tableWrap;
}

function renderInspector(selected: FileRow | undefined): HTMLElement {
  const card = el("div", "card inspector-card");
  if (!selected) {
    card.appendChild(el("p", "muted", t("files.inspectorEmpty")));
    return card;
  }

  const head = el("div", "row-gap");
  head.append(
    icon(fileIcon(selected), "ic-md"),
    el("div", "card-title-sm break-word", selected.name),
  );
  card.appendChild(head);

  const metaSize = el("div", "lv");
  metaSize.append(el("span", "lv-label", t("files.inspectorSize")), el("span", "", formatBytes(selected.sizeBytes)));
  const metaType = el("div", "lv");
  metaType.append(
    el("span", "lv-label", t("files.inspectorType")),
    el("span", "", typeLabel(selected)),
  );
  card.append(metaSize, metaType);

  const actions = el("div", "stack-sm mt-sm");
  const tool = toolOf(selected);
  if (tool) {
    const key = KINDS[selected.kind].imports ? "files.importInDocs" : `files.openIn.${tool}`;
    actions.appendChild(button(t(key), "primary", () => openInTool(selected), TOOL_ICON[tool]));
  } else {
    const noteKey = isExcelFile(selected.name) ? "files.excelNotSupported" : "files.otherNotSupported";
    actions.appendChild(el("div", "note note-amber", t(noteKey)));
  }

  actions.appendChild(
    button(t("files.moveToTrash"), "outline", async () => {
      if (!state.activeProject) return;
      try {
        await api.fileTrash(state.activeProject.id, selected.id);
        await refreshProjectData();
        setNotice("green", t("files.movedToTrash", { name: selected.name }));
      } catch (err) {
        showError(err);
      }
    }, "trash"),
  );
  card.appendChild(actions);

  const trashRow = el("div", "lv mt-sm");
  const trashBtn = button(t("files.trashLink"), "ghost", () => navigate("backup"), "trash");
  trashRow.append(trashBtn, badge(String(state.trash.length), "grey"));
  card.appendChild(trashRow);

  return card;
}

export function renderFilesScreen(): { header: HTMLElement; body: HTMLElement } {
  const totalBytes = state.files.reduce((sum, f) => sum + f.sizeBytes, 0);
  const sub = state.activeProject
    ? t("files.subtitle", {
        project: state.activeProject.name,
        count: t("files.count", undefined, state.files.length),
        size: formatBytes(totalBytes),
      })
    : t("files.subtitleEmpty");

  const header = el("div", "topbar");
  const headText = el("div", "topbar-text");
  headText.append(el("h1", "topbar-title", t("files.title")), el("div", "topbar-sub", sub));
  const headActions = el("div", "topbar-actions");
  if (state.activeProject) {
    const projectId = state.activeProject.id;
    headActions.append(
      button(t("files.importFile"), "primary", () => {
        void importReceivedFile();
      }, "plus"),
      button(t("files.showFolder"), "outline", () => {
        void openProjectFolder(projectId);
      }, "folder"),
      button(t("common.refresh"), "outline", async () => {
        try {
          await refreshProjectData();
          renderApp();
        } catch (err) {
          showError(err);
        }
      }, "refresh"),
    );
  }
  headActions.appendChild(
    button(t("files.openFolder"), "outline", () => {
      void pickAndOpenProject();
    }, "folder"),
  );
  header.append(headText, headActions);

  const body = el("div", "page-body");
  if (!state.activeProject) {
    const empty = el("div", "card");
    empty.appendChild(el("p", "muted", t("files.noProject")));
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
    empty.appendChild(row);
    body.appendChild(empty);
    return { header, body };
  }

  body.appendChild(el("div", "note note-green", t("files.note")));
  const split = el("div", "files-split");
  const selected = state.files.find((f) => f.id === state.selectedFileId) ?? state.files[0];
  if (selected && !state.selectedFileId) {
    state.selectedFileId = selected.id;
  }
  split.append(renderFileList(), renderInspector(selected));
  body.appendChild(split);

  return { header, body };
}
