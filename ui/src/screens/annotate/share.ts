// The "second labeller" tab and the export tab.
import { button, el } from "../../dom.js";
import { t } from "../../i18n.js";
import { annotateApi } from "./api.js";
import { A, openPack, runExport, redraw, savedFile } from "./store.js";
import type { SetInfo } from "./types.js";
import { checkField, selectField, textField } from "./widgets.js";

function step(title: string, body: string, action: HTMLElement): HTMLElement {
  const card = el("div", "card");
  card.append(el("h2", "card-title", title), el("p", "muted", body));
  const row = el("div", "mt-sm");
  row.appendChild(action);
  card.appendChild(row);
  return card;
}

export function renderShareTab(set: SetInfo): HTMLElement {
  const wrap = el("div", "stack-md an-narrow");
  wrap.appendChild(el("p", "muted", t("annotate.shareIntro")));
  wrap.appendChild(
    step(
      t("annotate.packMakeTitle"),
      t("annotate.packMakeBody"),
      button(t("annotate.packMake"), "primary", () => void savedFile((s, i) => annotateApi.packMake(s, i)), "save"),
    ),
  );

  const open = el("div", "card stack-sm");
  open.append(el("h2", "card-title", t("annotate.packOpenTitle")), el("p", "muted", t("annotate.packOpenBody")));
  open.appendChild(
    textField("pack-labeller", t("annotate.yourName"), A.packLabeller, (v) => {
      A.packLabeller = v;
    }),
  );
  open.appendChild(button(t("annotate.packOpen"), "outline", () => void openPack(), "restore"));
  wrap.appendChild(open);

  wrap.appendChild(
    step(
      t("annotate.labelsSaveTitle", { name: set.name }),
      t("annotate.labelsSaveBody"),
      button(t("annotate.labelsSave"), "outline", () => void savedFile((s, i) => annotateApi.labelsSave(s, i)), "save"),
    ),
  );
  return wrap;
}

export function renderExportTab(set: SetInfo): HTMLElement {
  const card = el("div", "card stack-md an-narrow");
  card.append(el("h2", "card-title", t("annotate.exportTitle")), el("p", "muted", t("annotate.exportBody")));
  card.appendChild(
    selectField(
      "format",
      t("annotate.format"),
      [
        { value: "csv", text: t("annotate.formatCsv") },
        { value: "jsonl", text: t("annotate.formatJsonl") },
      ],
      A.exportFormat,
      (v) => {
        A.exportFormat = v === "jsonl" ? "jsonl" : "csv";
      },
    ),
  );
  card.appendChild(
    checkField("keep", t("annotate.keepLabeller"), A.keepLabeller, (v) => {
      A.keepLabeller = v;
    }),
  );
  if (A.reviews.length > 0) {
    card.appendChild(
      selectField(
        "export-review",
        t("annotate.exportReview"),
        [
          { value: "", text: t("annotate.exportNoReview") },
          ...A.reviews.map((r) => ({ value: String(r.id), text: r.labeller })),
        ],
        A.exportReview === null ? "" : String(A.exportReview),
        (v) => {
          A.exportReview = v === "" ? null : Number(v);
          if (A.exportReview === null) A.onlyAgreed = false;
          redraw(true);
        },
      ),
    );
    card.appendChild(
      checkField(
        "agreed",
        t("annotate.onlyAgreed"),
        A.onlyAgreed && A.exportReview !== null,
        (v) => {
          A.onlyAgreed = v;
        },
        A.exportReview === null,
      ),
    );
  }
  card.appendChild(el("p", "muted", t("annotate.exportSafe", { name: set.name })));
  card.appendChild(button(t("annotate.exportGo"), "primary", () => void runExport(), "save"));
  return card;
}
