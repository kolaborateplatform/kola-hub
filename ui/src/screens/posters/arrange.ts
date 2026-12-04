// Side panel controls for rotation, grouping, aligning, and spreading items evenly.
import { button, el } from "../../dom.js";
import { t } from "../../i18n.js";
import { mark } from "./panel.js";
import {
  alignSelected,
  combineSelected,
  connectSelected,
  distributeSelected,
  groupSelected,
  redraw,
  rotateSelected,
  setItemProps,
  ungroupSelected,
} from "./store.js";
import type { AlignEdge, AlignTo, Item } from "./types.js";

let alignTarget: AlignTo | null = null;

function effectiveAlignTo(count: number): AlignTo {
  if (count <= 1) return "page";
  return alignTarget ?? "selection";
}

function renderRotationSection(items: Item[]): HTMLElement {
  const wrap = el("div", "ps-field ps-actions-block");
  wrap.appendChild(el("div", "field-label", t("posters.rotation")));

  const row = el("div", "ps-rot-row");
  const deg = items.length === 1 ? Math.round(((items[0].rotation ?? 0) / 10) * 10) / 10 : 0;
  const inp = el("input", "inp inp-sm ps-rot-inp");
  inp.type = "number";
  inp.min = "0";
  inp.max = "359";
  inp.step = "1";
  inp.value = String(Math.round(deg));
  inp.setAttribute("aria-label", t("posters.rotationDegrees"));
  mark(inp, "item-rot");
  inp.addEventListener("change", () => {
    const raw = Number(inp.value);
    if (!Number.isFinite(raw)) return;
    const norm = ((Math.round(raw * 10) % 3600) + 3600) % 3600;
    inp.value = String(Math.round(norm / 10));
    void setItemProps(
      items.map((i) => i.id),
      { rotation: norm },
      t("posters.live.rotated"),
    );
  });

  const ccw = mark(button("-15°", "outline", () => void rotateSelected(-150)), "item-rot-ccw");
  ccw.setAttribute("aria-label", t("posters.rotateLeft"));
  const cw = mark(button("+15°", "outline", () => void rotateSelected(150)), "item-rot-cw");
  cw.setAttribute("aria-label", t("posters.rotateRight"));
  const reset = mark(
    button("0°", "ghost", () =>
      void setItemProps(
        items.map((i) => i.id),
        { rotation: 0 },
        t("posters.live.rotated"),
      ),
    ),
    "item-rot-zero",
  );
  reset.setAttribute("aria-label", t("posters.rotateReset"));

  row.append(inp, ccw, cw, reset);
  wrap.appendChild(row);
  return wrap;
}

function renderGroupSection(items: Item[]): HTMLElement | null {
  const canGroup = items.length >= 2;
  const canUngroup = items.some((i) => i.kind === "group");
  if (!canGroup && !canUngroup) return null;

  const wrap = el("div", "ps-field ps-actions-block");
  wrap.appendChild(el("div", "field-label", t("posters.groupHeading")));
  const row = el("div", "btn-row");
  if (canGroup) {
    row.appendChild(mark(button(t("posters.group"), "outline", () => void groupSelected()), "item-group"));
  }
  if (canUngroup) {
    row.appendChild(mark(button(t("posters.ungroup"), "outline", () => void ungroupSelected()), "item-ungroup"));
  }
  wrap.appendChild(row);
  return wrap;
}

function renderConnectSection(items: Item[]): HTMLElement | null {
  if (items.length !== 2 || items.some((i) => i.kind === "line")) return null;
  const wrap = el("div", "ps-field ps-actions-block");
  wrap.appendChild(el("div", "field-label", t("posters.connectHeading")));
  const row = el("div", "btn-row");
  const btn = mark(button(t("posters.connect"), "outline", () => void connectSelected()), "item-connect");
  btn.title = t("posters.connectHint");
  btn.setAttribute("aria-keyshortcuts", "C");
  row.appendChild(btn);
  wrap.appendChild(row);
  return wrap;
}

function renderCombineSection(items: Item[]): HTMLElement | null {
  if (items.length < 2) return null;
  const wrap = el("div", "ps-field ps-actions-block");
  wrap.appendChild(el("div", "field-label", t("posters.combineHeading")));
  const row = el("div", "btn-row");
  const choices = [
    { mode: "join", key: "item-join", label: "posters.combineJoin", hint: "posters.combineJoinHint", short: "j" },
    { mode: "cutOut", key: "item-cut-out", label: "posters.combineCutOut", hint: "posters.combineCutOutHint", short: "x" },
    {
      mode: "keepOverlap",
      key: "item-keep-overlap",
      label: "posters.combineKeepOverlap",
      hint: "posters.combineKeepOverlapHint",
      short: "o",
    },
  ] as const;
  for (const c of choices) {
    const b = mark(button(t(c.label), "outline", () => void combineSelected(c.mode)), c.key);
    b.title = t(c.hint);
    b.setAttribute("aria-keyshortcuts", c.short.toUpperCase());
    row.appendChild(b);
  }
  wrap.append(row, el("p", "muted", t("posters.combineNote")));
  return wrap;
}

const ALIGN_H: readonly { edge: AlignEdge; key: string }[] = [
  { edge: "left", key: "posters.alignEdge.left" },
  { edge: "centerX", key: "posters.alignEdge.centerX" },
  { edge: "right", key: "posters.alignEdge.right" },
];

const ALIGN_V: readonly { edge: AlignEdge; key: string }[] = [
  { edge: "top", key: "posters.alignEdge.top" },
  { edge: "centerY", key: "posters.alignEdge.centerY" },
  { edge: "bottom", key: "posters.alignEdge.bottom" },
];

function renderAlignSection(items: Item[]): HTMLElement {
  const wrap = el("div", "ps-field ps-actions-block");
  const head = el("div", "row-between");
  head.appendChild(el("div", "field-label", t("posters.alignHeading")));
  const to = effectiveAlignTo(items.length);

  if (items.length >= 2) {
    const toggle = mark(
      button(
        to === "selection" ? t("posters.alignToSelection") : t("posters.alignToPage"),
        "ghost",
        () => {
          alignTarget = to === "selection" ? "page" : "selection";
          redraw();
        },
      ),
      "item-align-to",
    );
    toggle.classList.add("ps-mini-btn");
    head.appendChild(toggle);
  }
  wrap.appendChild(head);

  const rowH = el("div", "ps-align-grid");
  for (const a of ALIGN_H) {
    rowH.appendChild(
      mark(button(t(a.key), "outline", () => void alignSelected(a.edge, to)), `item-al-${a.edge}`),
    );
  }
  const rowV = el("div", "ps-align-grid");
  for (const a of ALIGN_V) {
    rowV.appendChild(
      mark(button(t(a.key), "outline", () => void alignSelected(a.edge, to)), `item-al-${a.edge}`),
    );
  }
  wrap.append(rowH, rowV);

  if (items.length >= 3) {
    const distLabel = el("div", "field-label mt-sm", t("posters.distributeHeading"));
    const distRow = el("div", "btn-row");
    distRow.append(
      mark(button(t("posters.distributeH"), "outline", () => void distributeSelected("horizontal")), "item-dist-h"),
      mark(button(t("posters.distributeV"), "outline", () => void distributeSelected("vertical")), "item-dist-v"),
    );
    wrap.append(distLabel, distRow);
  }
  return wrap;
}

/** Returns rotation, grouping, alignment and distribution controls for the chosen items. */
export function renderArrangeControls(items: Item[]): HTMLElement[] {
  if (items.length === 0) return [];
  const out: HTMLElement[] = [];
  const grp = renderGroupSection(items);
  if (grp) out.push(grp);
  const conn = renderConnectSection(items);
  if (conn) out.push(conn);
  const combine = renderCombineSection(items);
  if (combine) out.push(combine);
  out.push(renderRotationSection(items));
  out.push(renderAlignSection(items));
  return out;
}
