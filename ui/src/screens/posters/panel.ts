// Side panel for the chosen item or page settings, plus the project picture picker.
import { button, el } from "../../dom.js";
import { formatBytes, t } from "../../i18n.js";
import { renderArrangeControls } from "./arrange.js";
import { renderColourPicker, renderPaintPicker } from "./colour-picker.js";
import { renderLayersPanel } from "./layers.js";
import { renderPathPointControls } from "./pen.js";
import { itemAccessibleLabel } from "./render.js";
import {
  adjustOf,
  flipPicture,
  isPlain,
  MAX_TONE,
  resetPicture,
  setCropSide,
  setTone,
  toggleMono,
  turnPicture,
  type CropSide,
  type PictureItem,
} from "./picture-adjust.js";
import {
  addChosenDrawing,
  addChosenPicture,
  centerSelected,
  commitDraft,
  copySelected,
  copyValue,
  currentItem,
  orderSelected,
  outlineSelected,
  redraw,
  removeSelected,
  selectedItems,
  selectedView,
  changeItem,
  setCropping,
  setPage,
  traceChosenPicture,
  ui,
  type OpenDesign,
} from "./store.js";
import type { Align, Item, PageSize, PictureFit, TraceMode } from "./types.js";

const TEXT_LIMIT = 2000;
const ALT_LIMIT = 300;
const PAGE_SIZES: readonly PageSize[] = ["a5", "a4", "a3", "square"];
const ALIGNS: readonly Align[] = ["left", "center", "right"];
const FITS: readonly PictureFit[] = ["cover", "contain"];

export function mark<T extends HTMLElement>(node: T, key: string): T {
  node.dataset.fk = key;
  return node;
}

function numberField(
  label: string,
  value: number,
  min: number,
  max: number,
  step: number,
  fk: string,
  onChange: (next: number) => void,
): HTMLElement {
  const wrap = el("div", "ps-field");
  const id = `ps-f-${fk}`;
  const lbl = el("label", "field-label", label);
  lbl.htmlFor = id;
  const input = el("input", "inp inp-sm");
  input.id = id;
  input.type = "number";
  input.min = String(min);
  input.max = String(max);
  input.step = String(step);
  input.value = String(value);
  mark(input, fk);
  input.addEventListener("change", () => {
    const parsed = Math.round(Number(input.value));
    if (!Number.isFinite(parsed)) return;
    const clamped = Math.max(min, Math.min(max, parsed));
    input.value = String(clamped);
    onChange(clamped);
  });
  wrap.append(lbl, input);
  return wrap;
}

function renderPagePanel(open: OpenDesign): HTMLElement {
  const panel = el("div", "ps-panel card");
  panel.appendChild(el("h2", "card-title", t("posters.panelPage")));

  const sizeField = el("div", "ps-field");
  const sizeLbl = el("label", "field-label", t("posters.pageSize"));
  sizeLbl.htmlFor = "ps-page-size";
  const select = el("select", "inp inp-sm");
  select.id = "ps-page-size";
  mark(select, "page-size");
  for (const sz of PAGE_SIZES) {
    const opt = el("option", "", t(`posters.size.${sz}`));
    opt.value = sz;
    opt.selected = open.state.size === sz;
    select.appendChild(opt);
  }
  select.addEventListener("change", () => {
    const nextSize = select.value as PageSize;
    void setPage(nextSize, nextSize === "square" ? false : open.state.landscape, open.state.background);
  });
  sizeField.append(sizeLbl, select);
  panel.appendChild(sizeField);

  if (open.state.size !== "square") {
    const orientField = el("div", "ps-field");
    orientField.appendChild(el("div", "field-label", t("posters.orientation")));
    const row = el("div", "btn-row");
    const upright = mark(
      button(t("posters.upright"), open.state.landscape ? "outline" : "primary", () => {
        if (open.state.landscape) void setPage(open.state.size, false, open.state.background);
      }),
      "page-upright",
    );
    const sideways = mark(
      button(t("posters.sideways"), open.state.landscape ? "primary" : "outline", () => {
        if (!open.state.landscape) void setPage(open.state.size, true, open.state.background);
      }),
      "page-sideways",
    );
    row.append(upright, sideways);
    orientField.appendChild(row);
    panel.appendChild(orientField);
  }

  panel.appendChild(
    renderColourPicker(
      t("posters.background"),
      open.state.background,
      (col) => {
        void setPage(open.state.size, open.state.landscape, col);
      },
      "page-bg",
    ),
  );

  panel.appendChild(el("p", "muted ps-hint", t("posters.canvasHint")));
  return panel;
}

function renderTextControls(
  open: OpenDesign,
  item: Extract<Item, { kind: "text" }>,
  overflows: boolean,
): HTMLElement[] {
  const nodes: HTMLElement[] = [];

  if (overflows) {
    const warn = el("div", "note note-amber", t("posters.textOverflow"));
    warn.setAttribute("role", "status");
    nodes.push(warn);
  }

  const wordsWrap = el("div", "ps-field");
  const lbl = el("label", "field-label", t("posters.words"));
  lbl.htmlFor = "ps-item-words";
  const area = el("textarea", "inp ps-textarea");
  area.id = "ps-item-words";
  area.rows = 4;
  area.maxLength = TEXT_LIMIT;
  area.value = item.text;
  mark(area, "item-words");
  area.addEventListener("input", () => {
    open.itemDraft = { ...copyValue(currentItem(open) ?? item), text: area.value } as Item;
  });
  area.addEventListener("change", () => void commitDraft());
  area.addEventListener("blur", () => {
    if (open.itemDraft) void commitDraft();
  });
  wordsWrap.append(lbl, area);
  nodes.push(wordsWrap);

  const sizeRow = el("div", "ps-row-2");
  sizeRow.appendChild(
    numberField(t("posters.textSize"), item.size, 20, 2000, 10, "item-size", (size) => {
      void changeItem(item.id, (now) => ({ ...now, size }) as Item);
    }),
  );
  const boldWrap = el("div", "ps-field");
  boldWrap.appendChild(el("div", "field-label", t("posters.bold")));
  const boldBtn = mark(
    button(t("posters.bold"), item.bold ? "primary" : "outline", () => {
      void changeItem(item.id, (now) => (now.kind === "text" ? { ...now, bold: !now.bold } : now));
    }),
    "item-bold",
  );
  boldBtn.setAttribute("aria-pressed", String(item.bold));
  boldWrap.appendChild(boldBtn);
  sizeRow.appendChild(boldWrap);
  nodes.push(sizeRow);

  const alignWrap = el("div", "ps-field");
  alignWrap.appendChild(el("div", "field-label", t("posters.align")));
  const alignRow = el("div", "btn-row");
  for (const align of ALIGNS) {
    const btn = mark(
      button(t(`posters.align.${align}`), item.align === align ? "primary" : "outline", () => {
        if (item.align !== align) void changeItem(item.id, (now) => ({ ...now, align }) as Item);
      }),
      `item-align-${align}`,
    );
    btn.setAttribute("aria-pressed", String(item.align === align));
    alignRow.appendChild(btn);
  }
  alignWrap.appendChild(alignRow);
  nodes.push(alignWrap);

  nodes.push(
    renderColourPicker(
      t("posters.colour"),
      item.color,
      (col) => {
        void changeItem(item.id, (now) => ({ ...now, color: col }) as Item);
      },
      "item-color",
    ),
  );
  return nodes;
}

function renderShapeControls(item: Extract<Item, { kind: "rect" | "ellipse" | "path" }>): HTMLElement[] {
  return [
    renderPaintPicker(
      t("posters.fillColour"),
      item.fill,
      true,
      (fill) => void changeItem(item.id, (now) => ({ ...now, fill }) as Item),
      "item-fill",
    ),
    renderPaintPicker(
      t("posters.strokeColour"),
      item.stroke,
      true,
      (stroke) => void changeItem(item.id, (now) => ({ ...now, stroke }) as Item),
      "item-stroke",
    ),
    numberField(t("posters.strokeWidth"), item.strokeWidth, 0, 200, 2, "item-sw", (strokeWidth) => {
      void changeItem(item.id, (now) => ({ ...now, strokeWidth }) as Item);
    }),
  ];
}

function collectAttachableItems(items: Item[], excludeId: number, out: Item[]): void {
  for (const item of items) {
    if (item.id !== excludeId && item.kind !== "line") {
      out.push(item);
    }
    if (item.kind === "group") {
      collectAttachableItems(item.children, excludeId, out);
    }
  }
}

function renderLineControls(open: OpenDesign, item: Extract<Item, { kind: "line" }>): HTMLElement[] {
  const locked = Boolean(item.locked);
  const attached = item.from !== undefined || item.to !== undefined;

  const arrowWrap = el("div", "ps-field");
  arrowWrap.appendChild(el("div", "field-label", t("posters.lineArrows")));
  const arrowRow = el("div", "btn-row");
  arrowRow.append(
    toggleButton(
      t("posters.lineStartArrow"),
      Boolean(item.startArrow),
      "item-line-start-arrow",
      () =>
        void changeItem(
          item.id,
          (now) => (now.kind === "line" ? { ...now, startArrow: !now.startArrow } : now),
          t("posters.live.arrowToggled"),
        ),
      locked,
    ),
    toggleButton(
      t("posters.lineEndArrow"),
      Boolean(item.endArrow),
      "item-line-end-arrow",
      () =>
        void changeItem(
          item.id,
          (now) => (now.kind === "line" ? { ...now, endArrow: !now.endArrow } : now),
          t("posters.live.arrowToggled"),
        ),
      locked,
    ),
  );
  arrowWrap.appendChild(arrowRow);

  const candidates: Item[] = [];
  collectAttachableItems(
    open.state.items.map((v) => v.item),
    item.id,
    candidates,
  );
  const attachSelect = (end: "from" | "to", labelKey: string, fk: string): HTMLElement => {
    const wrap = el("div", "ps-field");
    const id = `ps-f-${fk}`;
    const lbl = el("label", "field-label", t(labelKey));
    lbl.htmlFor = id;
    const select = el("select", "inp inp-sm");
    select.id = id;
    if (locked) select.disabled = true;
    mark(select, fk);
    const noneOpt = el("option", "", t("posters.lineNotAttached"));
    noneOpt.value = "";
    const cur = end === "from" ? item.from : item.to;
    const other = end === "from" ? item.to : item.from;
    noneOpt.selected = cur === undefined;
    select.appendChild(noneOpt);
    for (const target of candidates) {
      if (target.id === other) continue;
      const opt = el("option", "", target.name || itemAccessibleLabel(target));
      opt.value = String(target.id);
      opt.selected = cur === target.id;
      select.appendChild(opt);
    }
    select.addEventListener("change", () => {
      const nextTarget = select.value === "" ? undefined : Number(select.value);
      void changeItem(
        item.id,
        (now) => {
          if (now.kind !== "line") return now;
          const updated = { ...now };
          if (end === "from") updated.from = nextTarget;
          else updated.to = nextTarget;
          return updated;
        },
        t("posters.live.attached"),
      );
    });
    wrap.append(lbl, select);
    return wrap;
  };

  const out: HTMLElement[] = [
    renderColourPicker(
      t("posters.colour"),
      item.color,
      (col) => {
        void changeItem(item.id, (now) => ({ ...now, color: col }) as Item);
      },
      "item-line-color",
    ),
    numberField(t("posters.lineThickness"), item.strokeWidth, 1, 200, 2, "item-line-sw", (strokeWidth) => {
      void changeItem(item.id, (now) => ({ ...now, strokeWidth }) as Item);
    }),
    arrowWrap,
    attachSelect("from", "posters.lineFrom", "item-line-from"),
    attachSelect("to", "posters.lineTo", "item-line-to"),
  ];

  if (!attached) {
    const flipWrap = el("div", "ps-field");
    const flipBtn = mark(
      button(t("posters.lineFlip"), item.flip ? "primary" : "outline", () => {
        void changeItem(item.id, (now) => (now.kind === "line" ? { ...now, flip: !now.flip } : now));
      }),
      "item-flip",
    );
    flipBtn.setAttribute("aria-pressed", String(item.flip));
    flipWrap.appendChild(flipBtn);
    out.push(flipWrap);
  }
  out.push(renderOutlineButton(locked));
  return out;
}

function renderOutlineButton(locked: boolean): HTMLElement {
  const wrap = el("div", "ps-field");
  const btn = actionButton(t("posters.outlineLine"), "item-outline", () => void outlineSelected(), locked);
  btn.title = t("posters.outlineLineHint");
  btn.setAttribute("aria-keyshortcuts", "O");
  wrap.appendChild(btn);
  return wrap;
}

function renderPictureControls(
  open: OpenDesign,
  item: PictureItem,
  missing: boolean,
): HTMLElement[] {
  const nodes: HTMLElement[] = [];
  if (missing) {
    const warn = el("div", "note note-amber", t("posters.pictureMissing"));
    warn.setAttribute("role", "alert");
    nodes.push(warn);
  }

  const fitWrap = el("div", "ps-field");
  fitWrap.appendChild(el("div", "field-label", t("posters.pictureFit")));
  const fitRow = el("div", "btn-row");
  for (const fit of FITS) {
    const btn = mark(
      button(t(`posters.fit.${fit}`), item.fit === fit ? "primary" : "outline", () => {
        if (item.fit !== fit) void changeItem(item.id, (now) => ({ ...now, fit }) as Item);
      }),
      `item-fit-${fit}`,
    );
    btn.setAttribute("aria-pressed", String(item.fit === fit));
    fitRow.appendChild(btn);
  }
  fitWrap.appendChild(fitRow);
  nodes.push(fitWrap);

  const altWrap = el("div", "ps-field");
  const lbl = el("label", "field-label", t("posters.pictureAlt"));
  lbl.htmlFor = "ps-item-alt";
  const input = el("input", "inp inp-sm");
  input.id = "ps-item-alt";
  input.type = "text";
  input.maxLength = ALT_LIMIT;
  input.value = item.alt;
  mark(input, "item-alt");
  input.addEventListener("input", () => {
    open.itemDraft = { ...copyValue(currentItem(open) ?? item), alt: input.value } as Item;
  });
  input.addEventListener("change", () => void commitDraft());
  input.addEventListener("blur", () => {
    if (open.itemDraft) void commitDraft();
  });
  altWrap.append(lbl, input);
  nodes.push(altWrap);

  if (!missing) nodes.push(...renderAdjustControls(open, item));
  return nodes;
}

const CROP_FIELDS: readonly { side: CropSide; label: string }[] = [
  { side: "cropLeft", label: "posters.cropLeft" },
  { side: "cropTop", label: "posters.cropTop" },
  { side: "cropRight", label: "posters.cropRight" },
  { side: "cropBottom", label: "posters.cropBottom" },
];
const THOUSANDTHS_PER_PERCENT = 10;
const MAX_CROP_PERCENT = 95;

function toggleButton(label: string, on: boolean, fk: string, onClick: () => void, off = false): HTMLElement {
  const btn = mark(button(label, on ? "primary" : "outline", onClick), fk);
  btn.setAttribute("aria-pressed", String(on));
  if (off) btn.setAttribute("disabled", "");
  return btn;
}

function actionButton(label: string, fk: string, onClick: () => void, off: boolean): HTMLElement {
  const btn = mark(button(label, "outline", onClick), fk);
  if (off) btn.setAttribute("disabled", "");
  return btn;
}

/** Crop, turn, flip and tone of one picture. Every control is one undo step and works from the keyboard. */
function renderAdjustControls(open: OpenDesign, item: PictureItem): HTMLElement[] {
  const adjust = adjustOf(item);
  const locked = Boolean(item.locked);
  const change = (edit: (now: PictureItem) => PictureItem, live: string): void => {
    void changeItem(item.id, (now) => (now.kind === "picture" ? edit(now) : now), t(live));
  };
  const group = el("div", "ps-field ps-adjust");
  group.appendChild(el("div", "field-label", t("posters.pictureAdjust")));

  const cropping = open.croppingId === item.id;
  const cropRow = el("div", "btn-row");
  cropRow.appendChild(
    toggleButton(
      t(cropping ? "posters.cropDone" : "posters.cropStart"),
      cropping,
      "pic-crop",
      () => setCropping(!cropping),
      locked,
    ),
  );
  group.appendChild(cropRow);

  const cropGrid = el("div", "ps-row-2");
  for (const field of CROP_FIELDS) {
    cropGrid.appendChild(
      numberField(
        t(field.label),
        Math.round(adjust[field.side] / THOUSANDTHS_PER_PERCENT),
        0,
        MAX_CROP_PERCENT,
        1,
        `pic-${field.side}`,
        (percent) => change((now) => setCropSide(now, field.side, percent * THOUSANDTHS_PER_PERCENT), "posters.live.cropped"),
      ),
    );
  }
  group.appendChild(cropGrid);

  const turnRow = el("div", "btn-row");
  turnRow.append(
    actionButton(t("posters.turnLeft"), "pic-turn-left", () => change((now) => turnPicture(now, -1), "posters.live.turned"), locked),
    actionButton(t("posters.turnRight"), "pic-turn-right", () => change((now) => turnPicture(now, 1), "posters.live.turned"), locked),
  );
  const flipRow = el("div", "btn-row");
  flipRow.append(
    actionButton(t("posters.flipAcross"), "pic-flip-across", () => change((now) => flipPicture(now, "across"), "posters.live.flipped"), locked),
    actionButton(t("posters.flipDown"), "pic-flip-down", () => change((now) => flipPicture(now, "down"), "posters.live.flipped"), locked),
  );
  group.append(turnRow, flipRow);

  const toneRow = el("div", "ps-row-2");
  toneRow.append(
    numberField(t("posters.brightness"), adjust.brightness, -MAX_TONE, MAX_TONE, 5, "pic-brightness", (value) =>
      change((now) => setTone(now, "brightness", value), "posters.live.toned"),
    ),
    numberField(t("posters.contrast"), adjust.contrast, -MAX_TONE, MAX_TONE, 5, "pic-contrast", (value) =>
      change((now) => setTone(now, "contrast", value), "posters.live.toned"),
    ),
  );
  group.appendChild(toneRow);

  const finishRow = el("div", "btn-row");
  finishRow.append(
    toggleButton(t("posters.blackWhite"), adjust.mono, "pic-mono", () => change(toggleMono, "posters.live.toned"), locked),
    actionButton(t("posters.resetPicture"), "pic-reset", () => change(resetPicture, "posters.live.pictureReset"), locked || isPlain(adjust)),
  );
  group.appendChild(finishRow);
  return [group];
}

function renderCommonActions(single: boolean): HTMLElement {
  const wrap = el("div", "ps-field ps-actions-block");
  wrap.appendChild(el("div", "field-label", t("posters.arrange")));
  const orderRow = el("div", "btn-row");
  orderRow.append(
    mark(button(t("posters.forward"), "outline", () => void orderSelected("forward")), "item-fwd"),
    mark(button(t("posters.back"), "outline", () => void orderSelected("backward")), "item-back"),
  );
  wrap.appendChild(orderRow);
  const placeRow = el("div", "btn-row");
  if (single) {
    placeRow.appendChild(mark(button(t("posters.centerOnPage"), "outline", () => void centerSelected()), "item-center"));
  }
  placeRow.appendChild(mark(button(t("posters.copy"), "outline", () => void copySelected()), "item-copy"));
  wrap.appendChild(placeRow);
  const delRow = el("div", "btn-row");
  delRow.appendChild(
    mark(button(t("posters.delete"), "outline", () => void removeSelected(), "trash"), "item-delete"),
  );
  wrap.appendChild(delRow);
  return wrap;
}

function renderPanelTabs(open: OpenDesign): HTMLElement {
  const tabs = el("div", "ps-panel-tabs");
  tabs.setAttribute("role", "tablist");
  tabs.setAttribute("aria-label", t("posters.panelTabs"));

  const editBtn = mark(
    button(t("posters.tabEdit"), open.panelTab === "edit" ? "primary" : "outline", () => {
      open.panelTab = "edit";
      redraw();
    }),
    "tab-edit",
  );
  editBtn.setAttribute("role", "tab");
  editBtn.setAttribute("aria-selected", String(open.panelTab === "edit"));

  const layersBtn = mark(
    button(t("posters.tabLayers"), open.panelTab === "layers" ? "primary" : "outline", () => {
      open.panelTab = "layers";
      redraw();
    }),
    "tab-layers",
  );
  layersBtn.setAttribute("role", "tab");
  layersBtn.setAttribute("aria-selected", String(open.panelTab === "layers"));

  tabs.append(editBtn, layersBtn);
  return tabs;
}

export function renderSidePanel(open: OpenDesign, overflowingIds: number[]): HTMLElement {
  const panel = el("div", "ps-panel card");
  panel.appendChild(renderPanelTabs(open));

  if (open.panelTab === "layers") {
    panel.appendChild(renderLayersPanel(open));
    return panel;
  }

  const chosen = selectedItems(open);
  if (chosen.length === 0) {
    const pageBody = renderPagePanel(open);
    while (pageBody.firstChild) panel.appendChild(pageBody.firstChild);
    return panel;
  }
  if (chosen.length > 1) {
    panel.appendChild(el("h2", "card-title", t("posters.panelMulti", undefined, chosen.length)));
    for (const node of renderArrangeControls(chosen)) panel.appendChild(node);
    panel.appendChild(renderCommonActions(false));
    return panel;
  }

  const item = currentItem(open);
  const view = selectedView(open);
  if (!item || !view) {
    const pageBody = renderPagePanel(open);
    while (pageBody.firstChild) panel.appendChild(pageBody.firstChild);
    return panel;
  }

  panel.appendChild(el("h2", "card-title", t("posters.panelItem")));

  let controls: HTMLElement[] = [];
  if (item.kind === "text") {
    controls = renderTextControls(open, item, overflowingIds.includes(item.id));
  } else if (item.kind === "rect" || item.kind === "ellipse") {
    controls = renderShapeControls(item);
  } else if (item.kind === "path") {
    controls = [...renderShapeControls(item), renderPathPointControls(open, item)];
    if (item.stroke !== null && item.strokeWidth > 0) {
      controls.push(renderOutlineButton(Boolean(item.locked)));
    }
  } else if (item.kind === "line") {
    controls = renderLineControls(open, item);
  } else if (item.kind === "picture") {
    controls = renderPictureControls(open, item, view.pictureMissing);
  }

  for (const node of controls) panel.appendChild(node);
  for (const node of renderArrangeControls([item])) panel.appendChild(node);
  panel.appendChild(renderCommonActions(true));
  return panel;
}

export function renderPicturePicker(): HTMLElement | null {
  const picker = ui.picker;
  if (!picker) return null;

  const drawing = picker.kind === "drawing";
  const trace = picker.kind === "trace";
  const busy = Boolean(picker.busy);
  const choices = drawing ? ui.drawings : ui.pictures;
  const titleKey = drawing
    ? "posters.drawingPickerTitle"
    : trace
      ? "posters.tracePickerTitle"
      : "posters.pickerTitle";
  const title = t(titleKey);
  const box = el("div", "card ps-picker");
  box.setAttribute("role", "dialog");
  box.setAttribute("aria-label", title);
  box.appendChild(el("h2", "card-title", title));
  if (drawing) box.appendChild(el("p", "muted", t("posters.drawingPickerHint")));
  if (trace) box.appendChild(el("p", "muted", t("posters.tracePickerHint")));

  if (choices.length === 0) {
    box.appendChild(el("p", "muted", t(drawing ? "posters.drawingPickerEmpty" : "posters.pickerEmpty")));
    const row = el("div", "btn-row mt-sm");
    row.appendChild(
      button(t("posters.cancel"), "outline", () => {
        ui.picker = null;
        redraw();
      }),
    );
    box.appendChild(row);
    return box;
  }

  const list = el("div", "ps-pick-list");
  list.setAttribute("role", "listbox");
  list.setAttribute("aria-label", title);
  for (const [index, pic] of choices.entries()) {
    const selected = picker.pictureId === pic.id;
    const btn = el("button", selected ? "ps-pick-opt ps-pick-opt-on" : "ps-pick-opt");
    btn.type = "button";
    btn.disabled = busy;
    btn.setAttribute("role", "option");
    btn.setAttribute("aria-selected", String(selected));
    btn.append(el("span", "truncate", pic.name), el("span", "muted", formatBytes(pic.sizeBytes)));
    if ((drawing || trace) && index === 0) mark(btn, "ps-pick-first");
    btn.addEventListener("click", () => {
      picker.pictureId = pic.id;
      picker.error = null;
      redraw();
    });
    list.appendChild(btn);
  }
  box.appendChild(list);

  if (trace) {
    const modeField = el("div", "ps-field mt-sm");
    modeField.appendChild(el("div", "field-label", t("posters.traceModeLabel")));
    const modeRow = el("div", "btn-row");
    modeRow.setAttribute("role", "radiogroup");
    modeRow.setAttribute("aria-label", t("posters.traceModeLabel"));
    const current: TraceMode = picker.mode ?? "logo";
    for (const mode of ["logo", "lineArt"] as const) {
      const active = current === mode;
      const modeBtn = mark(
        button(t(`posters.traceMode.${mode}`), active ? "primary" : "outline", () => {
          picker.mode = mode;
          picker.error = null;
          redraw();
        }),
        `ps-trace-${mode}`,
      );
      modeBtn.disabled = busy;
      modeBtn.setAttribute("role", "radio");
      modeBtn.setAttribute("aria-checked", String(active));
      modeRow.appendChild(modeBtn);
    }
    modeField.appendChild(modeRow);
    box.appendChild(modeField);
  } else if (!drawing) {
    const altLbl = el("label", "field-label", t("posters.pickerAltPrompt"));
    altLbl.htmlFor = "ps-pick-alt";
    const altInp = el("input", "inp inp-md");
    altInp.id = "ps-pick-alt";
    altInp.type = "text";
    altInp.maxLength = ALT_LIMIT;
    altInp.value = picker.alt;
    mark(altInp, "ps-pick-alt");
    altInp.addEventListener("input", () => {
      picker.alt = altInp.value;
    });
    box.append(altLbl, altInp);
  }

  if (picker.error) {
    const err = el("div", "note note-amber mt-sm", picker.error);
    err.setAttribute("role", "alert");
    box.appendChild(err);
  }

  const actions = el("div", "btn-row mt-sm");
  const addLabel = drawing
    ? t("posters.drawingPickerAdd")
    : trace
      ? t(busy ? "posters.traceBusy" : "posters.tracePickerAdd")
      : t("posters.pickerAdd");
  const addBtn = button(addLabel, "primary", () => {
    if (!picker.pictureId) {
      picker.error = t(drawing ? "posters.drawingNeedChoice" : "posters.pickerNeedChoice");
      redraw();
      return;
    }
    if (drawing) void addChosenDrawing(picker.pictureId);
    else if (trace) void traceChosenPicture(picker.pictureId, picker.mode ?? "logo");
    else void addChosenPicture(picker.pictureId, picker.alt.trim());
  });
  addBtn.disabled = busy;
  const cancelBtn = button(t("posters.cancel"), "outline", () => {
    ui.picker = null;
    redraw();
  });
  cancelBtn.disabled = busy;
  actions.append(addBtn, cancelBtn);
  box.appendChild(actions);
  return box;
}
