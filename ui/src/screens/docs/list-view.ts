// The first Docs screen: your documents, a new one, and Word files to turn into editable copies.

import { badge, button, el, icon } from "../../dom.js";
import { formatBytes, t } from "../../i18n.js";
import { pickAndOpenProject, renderApp, state } from "../../state.js";
import type { ScreenParts } from "../types.js";
import { createDoc, importWord, openDoc } from "./actions.js";
import { store } from "./store.js";
import type { DocRow, DocTemplate } from "./types.js";
import { windowedList } from "./windowed.js";

const ROW_HEIGHT = 48;
const TEMPLATES: DocTemplate[] = ["blank", "report", "minutes", "letter"];

function drawRow(row: DocRow): HTMLElement {
  const line = el("div", "docs-row");
  const left = el("div", "row-gap-sm min-w-0");
  left.append(icon("doc", "ic-sm"), el("strong", "truncate", row.name), badge(formatBytes(row.sizeBytes), "grey"));
  left.appendChild(badge(row.kind === "word" ? t("docs.typeWord") : t("docs.typeDoc"), row.kind === "word" ? "blue" : "green"));
  if (row.hasRecovery) left.appendChild(badge(t("docs.hasRecovery"), "amber"));
  line.appendChild(left);
  if (row.kind === "markdown") {
    line.appendChild(button(t("docs.open"), "primary", () => void openDoc(row.id)));
  } else {
    const make = button(t("docs.importButton"), "outline", () => void importWord(row.id));
    make.title = t("docs.importHint");
    line.appendChild(make);
  }
  return line;
}

function newDocCard(): HTMLElement {
  const card = el("div", "card");
  card.appendChild(el("h2", "card-title", t("docs.newHeading")));

  const tplLabel = el("div", "field-label", t("docs.templateHeading"));
  const tplRow = el("div", "docs-templates");
  tplRow.setAttribute("role", "group");
  tplRow.setAttribute("aria-label", t("docs.templateHeading"));
  for (const kind of TEMPLATES) {
    const chosen = store.newTemplate === kind;
    const pick = el("button", chosen ? "docs-tpl-btn active" : "docs-tpl-btn");
    pick.type = "button";
    pick.setAttribute("aria-pressed", String(chosen));
    pick.append(
      el("span", "docs-tpl-name", t(`docs.template.${kind}`)),
      el("span", "docs-tpl-desc", t(`docs.template.${kind}Desc`)),
    );
    pick.addEventListener("click", () => {
      store.newTemplate = kind;
      renderApp();
    });
    tplRow.appendChild(pick);
  }

  const label = el("label", "field-label mt-sm", t("docs.newLabel"));
  const input = el("input", "inp inp-md");
  input.type = "text";
  input.maxLength = 120;
  input.value = store.newName;
  input.placeholder = t("docs.newDefaultName");
  input.dataset.fk = "new-name";
  input.id = "docs-new-name";
  label.htmlFor = input.id;
  input.addEventListener("input", () => {
    store.newName = input.value;
  });
  input.addEventListener("keydown", (ev) => {
    if (ev.key === "Enter") void createDoc(store.newName, store.newTemplate);
  });
  const row = el("div", "btn-row mt-sm");
  row.append(
    input,
    button(t("docs.create"), "primary", () => void createDoc(store.newName, store.newTemplate)),
  );
  card.append(tplLabel, tplRow, label, row);
  return card;
}

function importCard(): HTMLElement | null {
  const done = store.importReport;
  if (!done) return null;
  const card = el("div", "card card-soft-green");
  card.setAttribute("role", "status");
  card.appendChild(el("h2", "card-title", t("docs.importDone", { name: done.name })));
  if (done.report.pictures > 0) {
    card.appendChild(el("p", "muted", t("docs.importPictures", undefined, done.report.pictures)));
  }
  card.appendChild(el("h3", "card-title-sm mt-sm", t("docs.importLeftOutHeading")));
  if (done.report.leftOut.length === 0) {
    card.appendChild(el("p", "muted", t("docs.importNothingLeftOut")));
  } else {
    const list = el("ul", "docs-leftout");
    for (const item of done.report.leftOut) {
      list.appendChild(el("li", "", t(`docs.left.${item.kind}`, undefined, item.count)));
    }
    card.appendChild(list);
  }
  const actions = el("div", "btn-row mt-sm");
  actions.appendChild(button(t("docs.openImported"), "primary", () => void openDoc(done.report.file.id)));
  card.appendChild(actions);
  return card;
}

export function renderDocList(): ScreenParts {
  const header = el("div", "topbar");
  const text = el("div", "topbar-text");
  text.append(el("h1", "topbar-title", t("docs.title")), el("div", "topbar-sub", t("docs.subtitleList")));
  header.appendChild(text);

  const body = el("div", "page-body docs-list-body");
  if (!state.activeProject) {
    const card = el("div", "card");
    card.append(el("h2", "card-title", t("docs.pickHeading")), el("p", "muted", t("docs.pickNoProject")));
    const row = el("div", "mt-sm");
    row.appendChild(button(t("home.openFolder"), "primary", () => void pickAndOpenProject(), "folder"));
    card.appendChild(row);
    body.appendChild(card);
    return { header, body };
  }

  body.appendChild(newDocCard());
  const imported = importCard();
  if (imported) body.appendChild(imported);

  const card = el("div", "card docs-files-card");
  card.appendChild(el("h2", "card-title", t("docs.pickHeading")));
  if (store.rows === null) {
    card.appendChild(el("p", "muted", t("docs.pickLoading")));
  } else if (store.rows.length === 0) {
    card.appendChild(el("p", "muted", t("docs.pickEmpty")));
  } else {
    card.appendChild(windowedList("files", store.rows, ROW_HEIGHT, drawRow, "docs-files").host);
  }
  body.appendChild(card);
  return { header, body };
}
