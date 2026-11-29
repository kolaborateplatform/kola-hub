// The compare tab: load another labeller's file, see agreement, settle disagreements.
import { badge, button, el, progressBar } from "../../dom.js";
import { formatNumber, t } from "../../i18n.js";
import { toneOf } from "./label.js";
import {
  A,
  PAGE_SIZE,
  chooseReview,
  clearDecision,
  decide,
  loadTheirLabels,
  pageDisagreements,
  redraw,
  removeReview,
} from "./store.js";
import type { Agreement, Disagreement, LabelDef, RejectReason, SetInfo } from "./types.js";
import { selectField, textField } from "./widgets.js";

const REJECT_KEYS: Record<RejectReason, string> = {
  outOfRange: "annotate.reject.outOfRange",
  hashMismatch: "annotate.reject.hashMismatch",
  unknownLabel: "annotate.reject.unknownLabel",
  badLabels: "annotate.reject.badLabels",
  duplicate: "annotate.reject.duplicate",
};
const MAX_REJECTED_SHOWN = 20;

function labelBadges(keys: number[], labels: LabelDef[]): HTMLElement {
  const row = el("span", "an-badges");
  if (keys.length === 0) row.appendChild(el("span", "muted", t("annotate.noLabel")));
  for (const k of keys) {
    const l = labels.find((x) => x.key === k);
    row.appendChild(badge(l?.name ?? String(k), toneOf(l)));
  }
  return row;
}

function stat(label: string, value: string): HTMLElement {
  const box = el("div", "an-stat");
  box.append(el("div", "an-stat-value", value), el("div", "muted", label));
  return box;
}

function agreementBlock(ag: Agreement, a: string, b: string, multi: boolean): HTMLElement {
  const card = el("div", "card stack-sm");
  card.appendChild(el("h2", "card-title", t("annotate.agreementTitle", { a, b })));
  if (ag.percent !== null) card.appendChild(progressBar(ag.percent));
  const grid = el("div", "an-stats");
  grid.append(
    stat(t("annotate.statAgree"), ag.percent === null ? t("annotate.notAvailable") : `${ag.percent.toFixed(1)}%`),
    stat(t("annotate.statKappa"), ag.kappa === null ? t("annotate.notAvailable") : ag.kappa.toFixed(2)),
    stat(t("annotate.statCompared"), formatNumber(ag.compared)),
    stat(t("annotate.statDisagree"), formatNumber(ag.disagreements)),
    stat(t("annotate.statOnlyA", { name: a }), formatNumber(ag.onlyA)),
    stat(t("annotate.statOnlyB", { name: b }), formatNumber(ag.onlyB)),
    stat(t("annotate.statDecided"), `${formatNumber(ag.decided)} / ${formatNumber(ag.disagreements)}`),
  );
  card.appendChild(grid);
  if (ag.kappa === null) {
    card.appendChild(el("p", "muted", t(multi ? "annotate.kappaMulti" : "annotate.kappaNone")));
  } else {
    card.appendChild(el("p", "muted", t("annotate.kappaHelp")));
  }
  return card;
}

function otherPicker(item: Disagreement, set: SetInfo): HTMLElement {
  const box = el("div", "an-other");
  box.appendChild(el("span", "field-label", t("annotate.otherPick")));
  for (const label of [...set.labels].sort((x, y) => x.key - y.key)) {
    const row = el("label", "check-row");
    const input = el("input");
    input.type = "checkbox";
    input.checked = A.otherLabels.includes(label.key);
    input.addEventListener("change", () => {
      if (set.multi) {
        A.otherLabels = input.checked
          ? [...A.otherLabels, label.key]
          : A.otherLabels.filter((k) => k !== label.key);
      } else {
        A.otherLabels = input.checked ? [label.key] : [];
      }
      redraw();
    });
    row.append(input, el("span", "", `${label.key}  ${label.name}`));
    box.appendChild(row);
  }
  const apply = button(t("annotate.otherApply"), "primary", () => void decide(item.index, "other", A.otherLabels));
  apply.disabled = A.otherLabels.length === 0;
  box.append(apply, button(t("annotate.cancel"), "ghost", () => {
    A.otherFor = null;
    redraw();
  }));
  return box;
}

function disagreementRow(item: Disagreement, set: SetInfo, a: string, b: string): HTMLElement {
  const card = el("div", item.decision ? "card an-dis is-done" : "card an-dis");
  card.append(
    el("div", "muted", t("annotate.recordNumber", { n: formatNumber(item.index + 1) })),
    el("div", "an-dis-text", item.text),
  );
  const pair = el("div", "an-pair");
  const left = el("div", "row-gap-sm");
  left.append(el("strong", "", a), labelBadges(item.labelsA, set.labels));
  const right = el("div", "row-gap-sm");
  right.append(el("strong", "", b), labelBadges(item.labelsB, set.labels));
  pair.append(left, right);
  card.appendChild(pair);

  if (item.decision) {
    const who = item.decision.decidedBy;
    const row = el("div", "row-gap-sm mt-sm");
    row.append(
      el("strong", "text-green-dark", t("annotate.decidedLine", { by: who })),
      labelBadges(item.decision.labels, set.labels),
      button(t("annotate.changeDecision"), "ghost", () => void clearDecision(item.index)),
    );
    card.appendChild(row);
    return card;
  }
  const row = el("div", "btn-row mt-sm");
  row.append(
    button(t("annotate.pickA", { name: a }), "outline", () => void decide(item.index, "labellerA", [])),
    button(t("annotate.pickB", { name: b }), "outline", () => void decide(item.index, "labellerB", [])),
    button(t("annotate.pickOther"), "outline", () => {
      A.otherFor = item.index;
      A.otherLabels = [];
      redraw();
    }),
  );
  card.appendChild(row);
  if (A.otherFor === item.index) card.appendChild(otherPicker(item, set));
  return card;
}

function disagreementList(set: SetInfo, a: string, b: string): HTMLElement {
  const wrap = el("div", "stack-sm");
  const page = A.disagreements;
  if (!page) return wrap;
  wrap.appendChild(el("h2", "card-title", t("annotate.disagreeTitle", { count: formatNumber(page.total) }, page.total)));
  if (page.total === 0) {
    wrap.appendChild(el("p", "muted", t("annotate.disagreeNone")));
    return wrap;
  }
  wrap.appendChild(
    textField("decided-by", t("annotate.decidedBy"), A.decidedBy, (v) => {
      A.decidedBy = v;
    }),
  );
  for (const item of page.items) wrap.appendChild(disagreementRow(item, set, a, b));
  const last = Math.min(A.disOffset + PAGE_SIZE, page.total);
  const nav = el("div", "row-gap");
  const prev = button(t("annotate.pagePrev"), "outline", () => void pageDisagreements(A.disOffset - PAGE_SIZE));
  prev.disabled = A.disOffset === 0;
  const next = button(t("annotate.pageNext"), "outline", () => void pageDisagreements(A.disOffset + PAGE_SIZE));
  next.disabled = last >= page.total;
  nav.append(
    prev,
    el("span", "muted", t("annotate.pageRange", { from: A.disOffset + 1, to: last, total: formatNumber(page.total) })),
    next,
  );
  wrap.appendChild(nav);
  return wrap;
}

function reportBlock(): HTMLElement | null {
  const r = A.report;
  if (!r) return null;
  const tone = r.rejectedCount > 0 ? "note note-amber" : "note note-green";
  const box = el("div", tone);
  box.appendChild(
    el("div", "bold", t("annotate.reportLine", { name: r.labeller, accepted: formatNumber(r.accepted) }, r.accepted)),
  );
  if (r.rejectedCount > 0) {
    box.appendChild(el("div", "", t("annotate.reportRejected", { count: formatNumber(r.rejectedCount) }, r.rejectedCount)));
    const list = el("ul", "an-reject-list");
    for (const item of r.rejected.slice(0, MAX_REJECTED_SHOWN)) {
      list.appendChild(
        el("li", "", t("annotate.rejectLine", { n: formatNumber(item.index + 1), why: t(REJECT_KEYS[item.reason]) })),
      );
    }
    box.appendChild(list);
    if (r.rejectedCount > MAX_REJECTED_SHOWN) {
      box.appendChild(el("div", "muted", t("annotate.rejectMore", { count: formatNumber(r.rejectedCount - MAX_REJECTED_SHOWN) })));
    }
  }
  return box;
}

export function renderCompareTab(set: SetInfo): HTMLElement {
  const wrap = el("div", "stack-md");
  const top = el("div", "row-gap");
  top.appendChild(button(t("annotate.loadTheirs"), "primary", () => void loadTheirLabels(), "restore"));
  wrap.append(el("p", "muted", t("annotate.compareIntro")), top);

  const report = reportBlock();
  if (report) wrap.appendChild(report);

  const review = A.reviews.find((r) => r.id === A.reviewId);
  if (!review) {
    wrap.appendChild(el("p", "muted", t("annotate.noReviews")));
    return wrap;
  }
  if (A.reviews.length > 1) {
    wrap.appendChild(
      selectField(
        "review",
        t("annotate.whichFile"),
        A.reviews.map((r) => ({ value: String(r.id), text: r.labeller })),
        String(review.id),
        (v) => void chooseReview(Number(v)),
      ),
    );
  }
  const remove = button(t("annotate.removeReview", { name: review.labeller }), "ghost", () => void removeReview(), "trash");
  top.appendChild(remove);

  const a = set.labeller.trim() || t("annotate.labellerA");
  const b = review.labeller.trim() || t("annotate.labellerB");
  if (A.agreement) wrap.appendChild(agreementBlock(A.agreement, a, b, set.multi));
  wrap.appendChild(disagreementList(set, a, b));
  return wrap;
}
