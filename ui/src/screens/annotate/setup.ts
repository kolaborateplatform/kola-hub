// Setting up a label set: choose the file and column, name the labels, write notes.
import { state } from "../../state.js";
import { badge, button, el, icon } from "../../dom.js";
import { formatBytes, formatNumber, t } from "../../i18n.js";
import { pickAndOpenProject } from "../../state.js";
import {
  A,
  COLOURS,
  MAX_LABELS,
  cancelCreate,
  chooseFile,
  copySpec,
  deleteCurrentSet,
  nextFreeKey,
  redraw,
  saveNewSet,
  saveSetEdits,
  startCreate,
} from "./store.js";
import { toneOf } from "./label.js";
import type { LabelDef, SetInfo, SetSpec } from "./types.js";
import { checkField, selectField, textField } from "./widgets.js";

function labelRow(spec: SetSpec, label: LabelDef, index: number, locked: boolean): HTMLElement {
  const row = el("div", "an-label-row");
  const keySel = el("select", "inp an-key-sel");
  keySel.dataset.fid = `key-${index}`;
  keySel.setAttribute("aria-label", t("annotate.labelKey"));
  keySel.disabled = locked;
  for (let k = 1; k <= MAX_LABELS; k++) {
    if (k !== label.key && spec.labels.some((l) => l.key === k)) continue;
    const opt = el("option", "", String(k));
    opt.value = String(k);
    keySel.appendChild(opt);
  }
  keySel.value = String(label.key);
  keySel.addEventListener("change", () => {
    label.key = Number(keySel.value);
    A.focus = { id: `key-${index}`, start: null, end: null };
    redraw(true);
  });

  const look = badge(label.name.trim() || "?", toneOf(label));
  const name = textField(`name-${index}`, t("annotate.labelName"), label.name, (v) => {
    label.name = v;
    look.textContent = v.trim() || "?";
  });
  const desc = textField(`desc-${index}`, t("annotate.labelDesc"), label.description, (v) => {
    label.description = v;
  });
  const colour = selectField(
    `colour-${index}`,
    t("annotate.labelColour"),
    COLOURS.map((c) => ({ value: c, text: t(`annotate.colour.${c}`) })),
    COLOURS.find((c) => c === label.colour) ?? "grey",
    (v) => {
      label.colour = v;
      redraw(true);
    },
  );
  const keyWrap = el("div", "an-field");
  const keyLab = el("span", "field-label", t("annotate.labelKey"));
  keyWrap.append(keyLab, keySel);
  const preview = el("div", "an-field an-preview");
  preview.append(el("span", "field-label", t("annotate.labelLook")), look);

  const remove = button(t("annotate.removeLabel"), "ghost", () => {
    spec.labels.splice(index, 1);
    A.focus = null;
    redraw(true);
  }, "trash");
  remove.disabled = locked;
  row.append(keyWrap, name, desc, colour, preview, remove);
  return row;
}

function specForm(spec: SetSpec, lockedKeys: Set<number>, showLabeller = true): HTMLElement {
  const form = el("div", "stack-md");
  form.appendChild(
    textField("set-name", t("annotate.setName"), spec.name, (v) => {
      spec.name = v;
    }),
  );
  if (showLabeller) {
    form.appendChild(
      textField(
        "labeller",
        t("annotate.labellerName"),
        spec.labeller,
        (v) => {
          spec.labeller = v;
        },
        { hint: t("annotate.labellerHint") },
      ),
    );
  }
  form.appendChild(
    checkField("multi", t("annotate.multi"), spec.multi, (v) => {
      spec.multi = v;
      redraw(true);
    }),
  );
  form.appendChild(el("p", "muted", t(spec.multi ? "annotate.multiOn" : "annotate.multiOff")));
  form.appendChild(
    textField(
      "notes",
      t("annotate.notes"),
      spec.notes,
      (v) => {
        spec.notes = v;
      },
      { multiline: true, hint: t("annotate.notesHint") },
    ),
  );

  const labels = el("div", "stack-sm");
  labels.appendChild(el("h3", "card-title-sm", t("annotate.labelsTitle")));
  labels.appendChild(el("p", "muted", t("annotate.labelsHint")));
  spec.labels.forEach((label, i) => labels.appendChild(labelRow(spec, label, i, lockedKeys.has(label.key))));
  const add = button(t("annotate.addLabel"), "outline", () => {
    const key = nextFreeKey(spec.labels);
    if (key === null) return;
    spec.labels.push({ key, name: "", description: "", colour: COLOURS[spec.labels.length % COLOURS.length] });
    A.focus = { id: `name-${spec.labels.length - 1}`, start: 0, end: 0 };
    redraw(true);
  });
  add.disabled = spec.labels.length >= MAX_LABELS;
  labels.appendChild(add);
  if (spec.labels.length >= MAX_LABELS) labels.appendChild(el("p", "muted", t("annotate.labelsFull")));
  form.appendChild(labels);
  return form;
}

function fileChooser(): HTMLElement {
  const card = el("div", "card");
  card.appendChild(el("h2", "card-title", t("annotate.pickFileTitle")));
  if (!state.activeProject) {
    card.appendChild(el("p", "muted", t("annotate.noProject")));
    const row = el("div", "mt-sm");
    row.appendChild(button(t("home.openFolder"), "primary", () => void pickAndOpenProject(), "folder"));
    card.appendChild(row);
    return card;
  }
  const tables = state.files.filter((f) => f.kind === "csv" || f.kind === "xlsx");
  card.appendChild(el("p", "muted", t("annotate.pickFileHint")));
  if (tables.length === 0) {
    card.appendChild(el("p", "muted mt-sm", t("annotate.noCsv")));
    return card;
  }
  for (const file of tables) {
    const row = el("div", "lv row-between");
    const left = el("div", "row-gap-sm min-w-0");
    left.append(
      icon("tag", "ic-sm"),
      el("strong", "truncate", file.name),
      badge(
        t(file.kind === "xlsx" ? "annotate.tableKindXlsx" : "annotate.tableKindCsv"),
        file.kind === "xlsx" ? "blue" : "grey",
      ),
      badge(formatBytes(file.sizeBytes), "grey"),
    );
    const chosen = A.newFileId === file.id;
    const btn = button(chosen ? t("annotate.fileChosen") : t("annotate.useFile"), chosen ? "outline" : "primary", () => {
      void chooseFile(file.id);
    });
    row.append(left, btn);
    card.appendChild(row);
  }
  return card;
}

export function renderCreate(hasSets: boolean): HTMLElement {
  const wrap = el("div", "stack-md an-setup");
  wrap.appendChild(fileChooser());
  if (A.newColumns && A.draft) {
    const cols = A.newColumns;
    const card = el("div", "card stack-md");
    card.appendChild(el("h2", "card-title", t("annotate.newSetTitle")));
    if (cols.sheets.length > 1 && A.newFileId) {
      const fileId = A.newFileId;
      card.appendChild(
        selectField(
          "sheet",
          t("annotate.sheet"),
          cols.sheets.map((s) => ({ value: s, text: s })),
          cols.sheet ?? cols.sheets[0],
          (v) => {
            void chooseFile(fileId, v);
          },
        ),
      );
    }
    card.appendChild(
      selectField(
        "column",
        t("annotate.textColumn"),
        cols.columns.map((c, i) => ({ value: String(i), text: c })),
        String(A.newColumn),
        (v) => {
          A.newColumn = Number(v);
        },
      ),
    );
    card.appendChild(
      el("p", "muted", t("annotate.recordsFound", { count: formatNumber(cols.rowCount) }, cols.rowCount)),
    );
    card.appendChild(specForm(A.draft, new Set()));
    const row = el("div", "btn-row");
    row.appendChild(button(t("annotate.createSet"), "primary", () => void saveNewSet(), "check"));
    if (hasSets) row.appendChild(button(t("annotate.cancel"), "ghost", cancelCreate));
    card.appendChild(row);
    wrap.appendChild(card);
  } else if (hasSets) {
    wrap.appendChild(button(t("annotate.cancel"), "ghost", cancelCreate));
  }
  return wrap;
}

export function renderLabelsTab(set: SetInfo, anyLabelled: boolean): HTMLElement {
  if (!A.draft || A.draftFor !== set.id) {
    A.draft = copySpec(set);
    A.draftFor = set.id;
  }
  const spec = A.draft;
  const locked = anyLabelled ? new Set(set.labels.map((l) => l.key)) : new Set<number>();
  const wrap = el("div", "stack-md an-setup");
  const card = el("div", "card stack-md");
  card.appendChild(el("h2", "card-title", t("annotate.editTitle")));
  if (anyLabelled) card.appendChild(el("div", "note note-amber", t("annotate.lockedNote")));
  card.appendChild(specForm(spec, locked));
  const row = el("div", "btn-row");
  row.append(
    button(t("annotate.saveChanges"), "primary", () => void saveSetEdits(), "check"),
    button(t("annotate.discardChanges"), "ghost", () => {
      A.draft = null;
      A.draftFor = null;
      redraw();
    }),
  );
  card.appendChild(row);
  wrap.appendChild(card);

  const danger = el("div", "card stack-sm");
  danger.appendChild(el("h2", "card-title-sm", t("annotate.deleteSetTitle")));
  danger.appendChild(el("p", "muted", t("annotate.deleteSetHint")));
  if (A.confirmDeleteSet === set.id) {
    const ask = el("div", "note note-amber stack-sm");
    ask.appendChild(el("strong", "", t("annotate.deleteSetConfirmTitle", { name: set.name })));
    ask.appendChild(
      el(
        "p",
        "",
        t("annotate.deleteSetConfirmBody", {
          records: formatNumber(set.recordCount),
          labelled: formatNumber(A.queue?.progress.labelled ?? 0),
        }),
      ),
    );
    const confirmRow = el("div", "btn-row");
    confirmRow.append(
      button(t("annotate.deleteSetConfirmYes"), "outline", () => void deleteCurrentSet(), "trash"),
      button(t("annotate.deleteSetConfirmNo"), "ghost", () => {
        A.confirmDeleteSet = null;
        redraw();
      }),
    );
    ask.appendChild(confirmRow);
    danger.appendChild(ask);
  } else {
    const delRow = el("div", "btn-row");
    delRow.appendChild(
      button(
        t("annotate.deleteSetBtn"),
        "outline",
        () => {
          A.confirmDeleteSet = set.id;
          redraw();
        },
        "trash",
      ),
    );
    danger.appendChild(delRow);
  }
  wrap.appendChild(danger);
  return wrap;
}

export function newSetButton(): HTMLButtonElement {
  return button(t("annotate.newSet"), "outline", startCreate, "tag");
}
