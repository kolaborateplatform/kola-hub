// The labelling tab: one record at a time, labels by number key.
import { badge, button, el, progressBar } from "../../dom.js";
import { formatNumber, t } from "../../i18n.js";
import { A, COLOURS, queueActions } from "./store.js";
import type { LabelDef, QueueView, SetInfo } from "./types.js";
import { labelNames } from "./widgets.js";

type Tone = "green" | "amber" | "grey" | "blue" | "red" | "teal";

export function toneOf(label: LabelDef | undefined): Tone {
  const found = COLOURS.find((c) => c === label?.colour);
  return found ?? "grey";
}

function keycap(text: string): HTMLElement {
  return el("kbd", "an-key", text);
}

function actionButton(label: string, key: string, run: () => void, disabled = false): HTMLButtonElement {
  const btn = el("button", "btn btn-outline an-action");
  btn.type = "button";
  btn.disabled = disabled;
  btn.append(el("span", "", label), keycap(key));
  btn.addEventListener("click", () => {
    btn.blur();
    run();
  });
  return btn;
}

function labelButtons(set: SetInfo, current: number[]): HTMLElement {
  const row = el("div", "an-labels");
  row.setAttribute("role", "group");
  row.setAttribute("aria-label", t("annotate.labelsGroup"));
  for (const label of [...set.labels].sort((a, b) => a.key - b.key)) {
    const on = current.includes(label.key);
    const btn = el("button", on ? "an-label is-on" : "an-label");
    btn.type = "button";
    btn.setAttribute("aria-pressed", String(on));
    const top = el("span", "an-label-top");
    top.append(keycap(String(label.key)), badge(label.name, toneOf(label)));
    btn.appendChild(top);
    if (label.description) btn.appendChild(el("span", "an-label-desc", label.description));
    btn.addEventListener("click", () => {
      btn.blur();
      queueActions.label(label.key);
    });
    row.appendChild(btn);
  }
  return row;
}

function progressBlock(queue: QueueView): HTMLElement {
  const p = queue.progress;
  const block = el("div", "an-progress");
  const percent = p.total === 0 ? 0 : ((p.labelled + p.skipped) / p.total) * 100;
  block.appendChild(progressBar(percent));
  block.appendChild(
    el(
      "div",
      "muted",
      t("annotate.progressLine", {
        labelled: formatNumber(p.labelled),
        total: formatNumber(p.total),
        skipped: formatNumber(p.skipped),
        flagged: formatNumber(p.flagged),
      }),
    ),
  );
  return block;
}

function jumpRow(queue: QueueView): HTMLElement {
  const row = el("div", "row-gap-sm");
  const input = el("input", "inp inp-xs");
  input.type = "number";
  input.min = "1";
  input.max = String(queue.progress.total);
  input.value = A.jumpTo;
  input.dataset.fid = "jump";
  input.setAttribute("aria-label", t("annotate.jumpLabel"));
  input.addEventListener("input", () => {
    A.jumpTo = input.value;
    A.focus = { id: "jump", start: null, end: null };
  });
  input.addEventListener("focus", () => {
    A.focus = { id: "jump", start: null, end: null };
  });
  const go = (): void => {
    const n = Number.parseInt(A.jumpTo, 10);
    if (!Number.isFinite(n)) return;
    A.jumpTo = "";
    queueActions.to(Math.max(1, Math.min(n, queue.progress.total)) - 1);
  };
  input.addEventListener("keydown", (ev) => {
    if (ev.key === "Enter") {
      ev.preventDefault();
      go();
    }
  });
  row.append(el("span", "muted", t("annotate.jumpLabel")), input, button(t("annotate.jumpGo"), "outline", go));
  return row;
}

function recentList(set: SetInfo, queue: QueueView): HTMLElement {
  const card = el("div", "card an-recent");
  card.appendChild(el("h2", "card-title-sm", t("annotate.recentTitle")));
  if (queue.recent.length === 0) {
    card.appendChild(el("p", "muted mt-sm", t("annotate.recentEmpty")));
    return card;
  }
  const list = el("ul", "an-recent-list");
  for (const item of queue.recent) {
    const li = el("li");
    const btn = el("button", "an-recent-item");
    btn.type = "button";
    btn.append(
      el("span", "an-recent-num", String(item.index + 1)),
      el("span", "an-recent-text truncate", item.snippet),
      el(
        "span",
        "an-recent-labels",
        item.skipped ? t("annotate.skippedTag") : labelNames(item.labels, set.labels),
      ),
    );
    btn.addEventListener("click", () => queueActions.to(item.index));
    li.appendChild(btn);
    list.appendChild(li);
  }
  card.appendChild(list);
  return card;
}

function doneCard(onTab: (tab: "share" | "compare" | "export") => void): HTMLElement {
  const card = el("div", "card card-soft-green");
  card.append(
    el("h2", "card-title", t("annotate.doneTitle")),
    el("p", "muted", t("annotate.doneBody")),
  );
  const row = el("div", "btn-row mt-sm");
  row.append(
    button(t("annotate.goExport"), "primary", () => onTab("export")),
    button(t("annotate.goShare"), "outline", () => onTab("share")),
    button(t("annotate.goCompare"), "outline", () => onTab("compare")),
  );
  card.appendChild(row);
  return card;
}

export function renderLabelTab(
  set: SetInfo,
  queue: QueueView,
  onTab: (tab: "share" | "compare" | "export") => void,
): HTMLElement {
  const root = el("div", "an-label-view");
  const main = el("div", "stack-sm min-w-0");
  main.appendChild(progressBlock(queue));
  if (queue.progress.done) main.appendChild(doneCard(onTab));

  const rec = queue.current;
  if (!rec) {
    main.appendChild(el("p", "muted", t("annotate.noRecords")));
    root.appendChild(main);
    return root;
  }

  const card = el("div", "card an-record");
  const meta = el("div", "row-gap-sm");
  meta.appendChild(
    el(
      "span",
      "muted",
      t("annotate.recordOf", {
        n: formatNumber(rec.index + 1),
        total: formatNumber(queue.progress.total),
      }),
    ),
  );
  if (rec.flagged) meta.appendChild(badge(t("annotate.flaggedTag"), "amber"));
  if (rec.skipped) meta.appendChild(badge(t("annotate.skippedTag"), "grey"));
  const text = el("div", "an-text", rec.text);
  text.setAttribute("aria-live", "polite");
  card.append(meta, text, labelButtons(set, rec.labels));
  if (set.multi) card.appendChild(el("p", "muted", t("annotate.multiHint")));
  main.appendChild(card);

  const controls = el("div", "btn-row");
  controls.append(
    actionButton(t("annotate.back"), "←", () => queueActions.by(-1), rec.index === 0),
    actionButton(t("annotate.next"), "→", () => queueActions.by(1), rec.index >= queue.progress.total - 1),
    actionButton(t("annotate.skip"), t("annotate.keySpace"), () => queueActions.skip()),
    actionButton(t("annotate.undo"), "Z", () => queueActions.undo(), !queue.canUndo),
    actionButton(t("annotate.redo"), "Y", () => queueActions.redo(), !queue.canRedo),
    actionButton(rec.flagged ? t("annotate.unflag") : t("annotate.flag"), "F", () => queueActions.flag()),
  );
  main.append(controls, jumpRow(queue));
  main.appendChild(el("p", "muted", t(set.multi ? "annotate.keysHintMulti" : "annotate.keysHint")));

  const side = el("div", "stack-sm min-w-0");
  if (set.notes.trim() !== "") {
    const notes = el("div", "card card-soft-green");
    notes.append(el("h2", "card-title-sm", t("annotate.notesTitle")), el("p", "body-sm an-notes-text", set.notes));
    side.appendChild(notes);
  }
  side.appendChild(recentList(set, queue));
  root.append(main, side);
  return root;
}
