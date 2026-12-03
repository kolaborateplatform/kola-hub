// Layers list panel: select, multi-select, rename, reorder, hide, lock, and inspect groups.
import { button, el } from "../../dom.js";
import { t } from "../../i18n.js";
import { mark } from "./panel.js";
import { itemAccessibleLabel } from "./render.js";
import {
  groupSelected,
  orderItemById,
  redraw,
  removeSelected,
  selectItem,
  setItemProps,
  toggleSelectItem,
  ungroupSelected,
  selectedItems,
  ui,
  type OpenDesign,
} from "./store.js";
import type { Item } from "./types.js";

const NAME_LIMIT = 120;

let renamingId: number | null = null;
let renameDraft = "";
const collapsedGroups = new Set<number>();

function layerTitle(item: Item): string {
  const custom = item.name?.trim();
  if (custom) return custom;
  return itemAccessibleLabel(item);
}

function commitRename(id: number): void {
  const next = renameDraft.trim();
  renamingId = null;
  renameDraft = "";
  void setItemProps([id], { name: next }, t("posters.live.renamed"));
}

function renderLayerRow(
  open: OpenDesign,
  item: Item,
  depth: number,
  isFront: boolean,
  isBack: boolean,
): HTMLElement {
  const selected = open.selectedIds.includes(item.id);
  const cls = [
    "ps-layer-row",
    selected ? "ps-layer-on" : "",
    item.hidden ? "ps-layer-hidden" : "",
    item.locked ? "ps-layer-locked" : "",
  ]
    .filter(Boolean)
    .join(" ");

  const row = el("div", cls);
  row.setAttribute("role", "listitem");
  if (depth > 0) row.style.paddingLeft = `${8 + depth * 14}px`;

  if (item.kind === "group") {
    const collapsed = collapsedGroups.has(item.id);
    const fold = el("button", "ps-layer-act ps-layer-fold", collapsed ? "+" : "-");
    fold.type = "button";
    fold.setAttribute("aria-expanded", String(!collapsed));
    fold.setAttribute("aria-label", collapsed ? t("posters.layerExpand") : t("posters.layerCollapse"));
    mark(fold, `ly-fold-${item.id}`);
    fold.addEventListener("click", () => {
      if (collapsed) collapsedGroups.delete(item.id);
      else collapsedGroups.add(item.id);
      redraw();
    });
    row.appendChild(fold);
  }

  if (renamingId === item.id) {
    const inp = el("input", "inp inp-sm ps-layer-inp");
    inp.type = "text";
    inp.maxLength = NAME_LIMIT;
    inp.value = renameDraft;
    inp.setAttribute("aria-label", t("posters.layerRename"));
    mark(inp, `ly-inp-${item.id}`);
    inp.addEventListener("input", () => {
      renameDraft = inp.value;
    });
    inp.addEventListener("keydown", (ev) => {
      if (ev.key === "Enter") {
        ev.preventDefault();
        commitRename(item.id);
      } else if (ev.key === "Escape") {
        ev.preventDefault();
        renamingId = null;
        renameDraft = "";
        redraw();
      }
    });
    inp.addEventListener("blur", () => {
      if (renamingId === item.id) commitRename(item.id);
    });
    row.appendChild(inp);
  } else {
    const nameBtn = el("button", "ps-layer-name truncate", layerTitle(item));
    nameBtn.type = "button";
    nameBtn.setAttribute("aria-pressed", String(selected));
    nameBtn.title = layerTitle(item);
    mark(nameBtn, `ly-sel-${item.id}`);
    nameBtn.addEventListener("click", (ev) => {
      if (ev.shiftKey) toggleSelectItem(item.id);
      else selectItem(item.id, layerTitle(item));
    });
    nameBtn.addEventListener("dblclick", () => {
      renamingId = item.id;
      renameDraft = item.name ?? "";
      ui.focusKey = `ly-inp-${item.id}`;
      redraw();
    });
    row.appendChild(nameBtn);
  }

  const actions = el("div", "ps-layer-acts");

  const renBtn = el("button", "ps-layer-act", t("posters.layerRenameShort"));
  renBtn.type = "button";
  renBtn.setAttribute("aria-label", t("posters.layerRename"));
  renBtn.title = t("posters.layerRename");
  mark(renBtn, `ly-ren-${item.id}`);
  renBtn.addEventListener("click", () => {
    renamingId = item.id;
    renameDraft = item.name ?? "";
    ui.focusKey = `ly-inp-${item.id}`;
    redraw();
  });

  const upBtn = el("button", "ps-layer-act", "↑");
  upBtn.type = "button";
  upBtn.disabled = Boolean(item.locked) || isFront;
  upBtn.setAttribute("aria-label", t("posters.layerUp"));
  upBtn.title = t("posters.layerUp");
  mark(upBtn, `ly-up-${item.id}`);
  upBtn.addEventListener("click", () => void orderItemById(item.id, "forward"));

  const downBtn = el("button", "ps-layer-act", "↓");
  downBtn.type = "button";
  downBtn.disabled = Boolean(item.locked) || isBack;
  downBtn.setAttribute("aria-label", t("posters.layerDown"));
  downBtn.title = t("posters.layerDown");
  mark(downBtn, `ly-dn-${item.id}`);
  downBtn.addEventListener("click", () => void orderItemById(item.id, "backward"));

  const hideBtn = el(
    "button",
    item.hidden ? "ps-layer-act ps-layer-act-on" : "ps-layer-act",
    item.hidden ? t("posters.layerShowShort") : t("posters.layerHideShort"),
  );
  hideBtn.type = "button";
  hideBtn.setAttribute("aria-pressed", String(Boolean(item.hidden)));
  hideBtn.setAttribute("aria-label", item.hidden ? t("posters.layerShow") : t("posters.layerHide"));
  hideBtn.title = item.hidden ? t("posters.layerShow") : t("posters.layerHide");
  mark(hideBtn, `ly-vis-${item.id}`);
  hideBtn.addEventListener("click", () => {
    void setItemProps(
      [item.id],
      { hidden: !item.hidden },
      item.hidden ? t("posters.live.shown") : t("posters.live.hidden"),
    );
  });

  const lockBtn = el(
    "button",
    item.locked ? "ps-layer-act ps-layer-act-on" : "ps-layer-act",
    item.locked ? t("posters.layerUnlockShort") : t("posters.layerLockShort"),
  );
  lockBtn.type = "button";
  lockBtn.setAttribute("aria-pressed", String(Boolean(item.locked)));
  lockBtn.setAttribute("aria-label", item.locked ? t("posters.layerUnlock") : t("posters.layerLock"));
  lockBtn.title = item.locked ? t("posters.layerUnlock") : t("posters.layerLock");
  mark(lockBtn, `ly-lck-${item.id}`);
  lockBtn.addEventListener("click", () => {
    void setItemProps(
      [item.id],
      { locked: !item.locked },
      item.locked ? t("posters.live.unlocked") : t("posters.live.locked"),
    );
  });

  actions.append(renBtn, upBtn, downBtn, hideBtn, lockBtn);
  row.appendChild(actions);
  return row;
}

function appendLayerTree(open: OpenDesign, items: Item[], depth: number, list: HTMLElement): void {
  // Front-to-back order: last item in array is drawn on top.
  for (let i = items.length - 1; i >= 0; i--) {
    const item = items[i];
    const isFront = i === items.length - 1;
    const isBack = i === 0;
    list.appendChild(renderLayerRow(open, item, depth, isFront, isBack));
    if (item.kind === "group" && !collapsedGroups.has(item.id)) {
      appendLayerTree(open, item.children, depth + 1, list);
    }
  }
}

export function renderLayersPanel(open: OpenDesign): HTMLElement {
  const wrap = el("div", "ps-layers");
  const topItems = open.state.items.map((v) => v.item);

  if (topItems.length === 0) {
    wrap.appendChild(el("p", "muted ps-hint", t("posters.layersEmpty")));
    return wrap;
  }

  const list = el("div", "ps-layer-list");
  list.setAttribute("role", "list");
  list.setAttribute("aria-label", t("posters.layersHeading"));
  appendLayerTree(open, topItems, 0, list);
  wrap.appendChild(list);

  const chosen = selectedItems(open);
  if (chosen.length > 0) {
    const bar = el("div", "btn-row ps-actions-block");
    if (chosen.length >= 2) {
      bar.appendChild(mark(button(t("posters.group"), "outline", () => void groupSelected()), "ly-group"));
    }
    if (chosen.some((i) => i.kind === "group")) {
      bar.appendChild(mark(button(t("posters.ungroup"), "outline", () => void ungroupSelected()), "ly-ungroup"));
    }
    bar.appendChild(mark(button(t("posters.delete"), "outline", () => void removeSelected(), "trash"), "ly-del"));
    wrap.appendChild(bar);
  }

  return wrap;
}
