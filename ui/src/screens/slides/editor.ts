// The editing panel for the chosen slide: preview, layout, text fields, table, picture and notes.
import { badge, button, el } from "../../dom.js";
import { t } from "../../i18n.js";
import {
  commitDraft,
  currentSlide,
  layoutList,
  keepSlidePictures,
  loadSlidePictures,
  openPicker,
  pictureName,
  redraw,
  savePicture,
  slideLook,
  setLayout,
  structuredCopy,
  ui,
  type OpenDeck,
} from "./store.js";
import { chartSection } from "./chartpicker.js";
import { scaledSlide } from "./slideview.js";
import { windowedList } from "./windowed.js";
import type { Slide, SlideLayout } from "./types.js";

const PREVIEW_SCALE = 0.4;
const PICK_ROW = 34;
// These match the limits in `kh-slides`; a test in `kh-service` compares them.
const MAX_CELL_CHARS = 100;
const MAX_TABLE_ROWS = 15;
const MAX_TABLE_COLS = 6;
const MAX_TITLE_CHARS = 120;
const MAX_LINES = 20;
const MAX_LINE_CHARS = 300;
const MAX_ALT_CHARS = 300;
const MAX_NOTES_CHARS = 5000;

export function mark<T extends HTMLElement>(node: T, key: string): T {
  node.dataset.fk = key;
  return node;
}

function edit(mutate: (slide: Slide) => void): void {
  const open = ui.open;
  if (!open) return;
  const draft = open.draft ?? structuredCopy(open.state.slides[open.selected].slide);
  mutate(draft);
  open.draft = draft;
}

function field(label: string, control: HTMLElement, id: string): HTMLElement {
  const wrap = el("div", "sl-field");
  const lab = el("label", "field-label", label);
  lab.htmlFor = id;
  control.id = id;
  wrap.append(lab, control);
  return wrap;
}

function clampSlideLines(raw: string): { value: string; lines: string[]; trimmed: boolean; atLimit: boolean } {
  const parts = raw.replace(/\r\n?/g, "\n").split("\n");
  let trimmed = parts.length > MAX_LINES;
  let lineAtLimit = false;
  const kept = parts.slice(0, MAX_LINES).map((line) => {
    const chars = Array.from(line);
    if (chars.length > MAX_LINE_CHARS) {
      trimmed = true;
      lineAtLimit = true;
      return chars.slice(0, MAX_LINE_CHARS).join("");
    }
    if (chars.length === MAX_LINE_CHARS) lineAtLimit = true;
    return line;
  });
  return {
    value: kept.join("\n"),
    lines: kept,
    trimmed,
    atLimit: trimmed || kept.length >= MAX_LINES || lineAtLimit,
  };
}

function lineLimitHintText(used: number, reached: boolean): string {
  if (reached) {
    return t("slides.lineLimitReached", { max: MAX_LINES, chars: MAX_LINE_CHARS });
  }
  return t("slides.lineLimitHint", { used, max: MAX_LINES, chars: MAX_LINE_CHARS });
}

function columnField(
  label: string,
  key: string,
  value: string,
  rows: number,
  id: string,
  onInput: (next: string[]) => void,
): HTMLElement {
  const initial = clampSlideLines(value);
  const area = el("textarea", "inp sl-area");
  area.rows = rows;
  area.value = initial.value;
  mark(area, key);

  const hint = el("div", "muted", lineLimitHintText(initial.lines.length, initial.atLimit));
  hint.id = `${id}-hint`;
  hint.setAttribute("aria-live", "polite");
  area.setAttribute("aria-describedby", hint.id);

  area.addEventListener("input", () => {
    const sel = area.selectionStart ?? area.value.length;
    const clamped = clampSlideLines(area.value);
    if (clamped.trimmed) {
      area.value = clamped.value;
      const pos = Math.min(sel, clamped.value.length);
      area.setSelectionRange(pos, pos);
    }
    hint.textContent = lineLimitHintText(clamped.lines.length, clamped.atLimit);
    onInput(clamped.lines);
    drawPreview();
  });
  area.addEventListener("change", () => void commitDraft());

  const wrap = field(label, area, id);
  wrap.appendChild(hint);
  return wrap;
}

function textInput(key: string, value: string, onInput: (v: string) => void): HTMLInputElement {
  const input = el("input", "inp");
  input.type = "text";
  input.value = value;
  if (key === "title") input.maxLength = MAX_TITLE_CHARS;
  if (key === "alt") input.maxLength = MAX_ALT_CHARS;
  mark(input, key);
  input.addEventListener("input", () => {
    onInput(input.value);
    drawPreview();
  });
  input.addEventListener("change", () => void commitDraft());
  return input;
}

function textArea(
  key: string,
  value: string,
  rows: number,
  onInput: (v: string) => void,
): HTMLTextAreaElement {
  const area = el("textarea", "inp sl-area");
  area.rows = rows;
  area.value = value;
  if (key === "notes") area.maxLength = MAX_NOTES_CHARS;
  mark(area, key);
  area.addEventListener("input", () => {
    onInput(area.value);
    drawPreview();
  });
  area.addEventListener("change", () => void commitDraft());
  return area;
}

let previewHost: HTMLElement | null = null;

function drawPreview(): void {
  const open = ui.open;
  if (!previewHost || !open) return;
  const view = open.state.slides[open.selected];
  const slide = currentSlide(open);
  previewHost.textContent = "";
  // Until the engine answers, the text sizes of the last answer are used.
  previewHost.appendChild(
    scaledSlide(
      { ...slide, body: slide.body.filter((l) => l !== ""), right: slide.right.filter((l) => l !== "") },
      view.fit,
      slideLook({ ...view, slide }),
      PREVIEW_SCALE,
    ),
  );
  keepSlidePictures([{ ...view, slide }]);
  void loadSlidePictures([{ ...view, slide }]).then((arrived) => {
    if (arrived > 0 && ui.open === open) redraw();
  });
}

function layoutSelect(open: OpenDeck): HTMLElement {
  const select = el("select", "inp");
  mark(select, "layout");
  const current = currentSlide(open).layout;
  for (const layout of layoutList()) {
    const option = el("option", "", t(`slides.layout.${layout}`));
    option.value = layout;
    option.selected = layout === current;
    select.appendChild(option);
  }
  select.addEventListener("change", () => {
    const next = select.value as SlideLayout;
    if (next === "picture" && !currentSlide(open).picture) {
      // A picture slide needs a picture, so the choice of one comes first.
      select.value = current;
      void openPicker();
      return;
    }
    void setLayout(next);
  });
  return field(t("slides.layoutLabel"), select, "sl-layout");
}

function tableEditor(slide: Slide): HTMLElement {
  const wrap = el("div", "sl-field");
  wrap.appendChild(el("div", "field-label", t("slides.table")));
  if (slide.table.length === 0) {
    wrap.appendChild(
      mark(
        button(t("slides.tableMake"), "outline", () => {
          edit((s) => {
            s.table = [["", ""], ["", ""]];
          });
          void commitDraft();
        }),
        "table-make",
      ),
    );
    return wrap;
  }
  const columns = Math.max(...slide.table.map((r) => r.length));
  const grid = el("div", "sl-grid");
  grid.style.gridTemplateColumns = `repeat(${columns}, minmax(80px, 1fr))`;
  slide.table.forEach((row, r) => {
    for (let c = 0; c < columns; c += 1) {
      const input = el("input", "inp inp-cell");
      input.type = "text";
      input.maxLength = MAX_CELL_CHARS;
      input.value = row[c] ?? "";
      input.setAttribute("aria-label", t("slides.tableCell", { row: r + 1, column: c + 1 }));
      mark(input, `cell-${r}-${c}`);
      input.addEventListener("input", () => {
        edit((s) => {
          s.table[r][c] = input.value;
        });
        drawPreview();
      });
      input.addEventListener("change", () => void commitDraft());
      grid.appendChild(input);
    }
  });
  wrap.appendChild(grid);
  const tools = el("div", "btn-row-tight mt-sm");
  const resize = (label: string, key: string, change: (table: string[][], cols: number) => void) =>
    mark(
      button(label, "ghost", () => {
        edit((s) => {
          s.table = s.table.map((row) => Array.from({ length: columns }, (_, c) => row[c] ?? ""));
          change(s.table, columns);
        });
        void commitDraft();
      }),
      key,
    );
  const addRow = resize(t("slides.tableAddRow"), "table-add-row", (tb, cols) => {
    tb.push(Array.from({ length: cols }, () => ""));
  });
  const addCol = resize(t("slides.tableAddColumn"), "table-add-col", (tb) => {
    for (const row of tb) row.push("");
  });
  const removeRow = resize(t("slides.tableRemoveRow"), "table-del-row", (tb) => {
    tb.pop();
  });
  removeRow.disabled = slide.table.length <= 1;
  addRow.disabled = slide.table.length >= MAX_TABLE_ROWS;
  addCol.disabled = columns >= MAX_TABLE_COLS;
  const removeCol = resize(t("slides.tableRemoveColumn"), "table-del-col", (tb) => {
    for (const row of tb) row.pop();
  });
  removeCol.disabled = columns <= 1;
  tools.append(addRow, addCol, removeRow, removeCol);
  wrap.appendChild(tools);
  return wrap;
}

function pickerPanel(): HTMLElement {
  const picker = ui.picker;
  const card = el("div", "sl-picker");
  card.appendChild(el("h3", "card-title-sm", t("slides.pickerHeading")));
  if (!picker) return card;
  if (ui.pictures.length === 0) {
    card.appendChild(el("p", "muted", t("slides.pickerEmpty")));
  } else {
    const selected = ui.pictures.findIndex((p) => p.id === picker.pictureId);
    const pickAt = (index: number): void => {
      const next = Math.max(0, Math.min(index, ui.pictures.length - 1));
      picker.pictureId = ui.pictures[next].id;
      picker.error = null;
      ui.focusKey = "pick-opt";
      redraw();
    };
    const list = windowedList({
      count: ui.pictures.length,
      rowHeight: PICK_ROW,
      role: "listbox",
      label: t("slides.pickerList"),
      className: "sl-pick-list",
      ensure: selected >= 0 ? selected : null,
      scrollTop: ui.scroll.pick,
      onScroll: (top) => {
        ui.scroll.pick = top;
      },
      row: (i) => {
        const pic = ui.pictures[i];
        const isSel = i === selected;
        const row = el("div", isSel ? "sl-opt sl-opt-on" : "sl-opt", pic.name);
        row.setAttribute("role", "option");
        row.setAttribute("aria-selected", String(isSel));
        row.tabIndex = isSel || (selected < 0 && i === 0) ? 0 : -1;
        if (row.tabIndex === 0) mark(row, "pick-opt");
        row.addEventListener("click", () => pickAt(i));
        row.addEventListener("keydown", (ev) => {
          const keys: Record<string, number> = {
            ArrowDown: i + 1,
            ArrowUp: i - 1,
            Home: 0,
            End: ui.pictures.length - 1,
          };
          if (ev.key in keys) {
            ev.preventDefault();
            pickAt(keys[ev.key]);
          }
        });
        return row;
      },
    });
    card.appendChild(list);
  }
  const alt = textInput("alt", picker.alt, (v) => {
    picker.alt = v;
  });
  alt.addEventListener("keydown", (ev) => {
    if (ev.key === "Enter") {
      ev.preventDefault();
      submitPicture();
    }
  });
  card.appendChild(field(t("slides.altPrompt"), alt, "sl-alt"));
  if (picker.error) {
    const err = el("div", "note note-amber mt-sm", picker.error);
    err.setAttribute("role", "alert");
    card.appendChild(err);
  }
  const row = el("div", "btn-row mt-sm");
  row.append(
    mark(button(t("slides.pickerUse"), "primary", submitPicture), "pick-use"),
    mark(
      button(t("slides.pickerCancel"), "outline", () => {
        ui.picker = null;
        ui.focusKey = "add-picture";
        redraw();
      }),
      "pick-cancel",
    ),
  );
  card.appendChild(row);
  return card;
}

function submitPicture(): void {
  const picker = ui.picker;
  if (!picker) return;
  if (picker.pictureId === null) {
    picker.error = t("slides.pickNeeded");
    ui.focusKey = "pick-opt";
    redraw();
    return;
  }
  if (picker.alt.trim() === "") {
    picker.error = t("slides.altNeeded");
    ui.focusKey = "alt";
    redraw();
    return;
  }
  const { pictureId, alt } = picker;
  void savePicture(pictureId, alt.trim()).then(() => {
    if (!ui.picker) ui.focusKey = "add-picture";
  });
}

function pictureSection(open: OpenDeck, slide: Slide): HTMLElement {
  const wrap = el("div", "sl-field");
  const view = open.state.slides[open.selected];
  if (slide.picture) {
    const name = pictureName(slide.picture.id) ?? t("slides.pictureUnknown");
    wrap.append(
      el("div", "", t("slides.pictureNamed", { name })),
      el("div", "muted", t("slides.pictureAlt", { alt: slide.picture.alt })),
    );
    if (view.pictureMissing) wrap.appendChild(el("div", "note note-amber mt-sm", t("slides.pictureMissing")));
  } else {
    wrap.appendChild(el("p", "muted", t("slides.pictureNone")));
  }
  const label = slide.picture ? t("slides.changePicture") : t("slides.addPicture");
  const add = mark(button(label, "outline", () => void openPicker()), "add-picture");
  add.classList.add("mt-sm");
  wrap.appendChild(add);
  return wrap;
}

export function renderEditor(open: OpenDeck): HTMLElement {
  const slide = currentSlide(open);
  const view = open.state.slides[open.selected];
  const panel = el("div", "sl-editor");
  panel.dataset.scroll = "editor";
  panel.addEventListener("scroll", () => {
    ui.scroll.editor = panel.scrollTop;
  });

  const fields = el("div", "sl-fields");
  fields.appendChild(layoutSelect(open));
  fields.appendChild(chartSection(open));
  if (ui.picker) fields.appendChild(pickerPanel());
  fields.appendChild(
    field(
      t("slides.fieldTitle"),
      textInput("title", slide.title, (v) => edit((s) => {
        s.title = v;
      })),
      "sl-title-in",
    ),
  );
  if (slide.layout === "title" || slide.layout === "bullets" || slide.layout === "twoColumns") {
    const label =
      slide.layout === "title"
        ? t("slides.fieldSubtitle")
        : slide.layout === "bullets"
          ? t("slides.fieldPoints")
          : t("slides.fieldLeft");
    fields.appendChild(
      columnField(label, "body", slide.body.join("\n"), slide.layout === "title" ? 2 : 6, "sl-body-in", (next) =>
        edit((s) => {
          s.body = next;
        }),
      ),
    );
  }
  if (slide.layout === "twoColumns") {
    fields.appendChild(
      columnField(t("slides.fieldRight"), "right", slide.right.join("\n"), 6, "sl-right-in", (next) =>
        edit((s) => {
          s.right = next;
        }),
      ),
    );
  }
  if (slide.layout === "table") fields.appendChild(tableEditor(slide));
  if (slide.layout === "picture" && !ui.picker) fields.appendChild(pictureSection(open, slide));
  fields.appendChild(
    field(
      t("slides.fieldNotes"),
      textArea("notes", slide.notes, 4, (v) => edit((s) => {
        s.notes = v;
      })),
      "sl-notes-in",
    ),
  );

  const side = el("div", "sl-side");
  const host = el("div", "sl-preview");
  host.setAttribute("role", "img");
  host.setAttribute("aria-label", t("slides.previewLabel"));
  previewHost = host;
  drawPreview();
  side.appendChild(host);
  if (view.fit.overflow) side.appendChild(el("div", "note note-amber mt-sm", t("slides.overflow")));
  const flags = el("div", "row-gap-sm mt-sm");
  if (view.pictureMissing) flags.appendChild(badge(t("slides.flagPicture"), "amber"));
  if (flags.childElementCount > 0) side.appendChild(flags);

  panel.append(fields, side);
  return panel;
}
