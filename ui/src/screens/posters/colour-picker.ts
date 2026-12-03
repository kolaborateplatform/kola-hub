// Colour and gradient picker for Posters: brand colours first, custom hex with see-through, and linear/radial blends.
import { button, el } from "../../dom.js";
import { t } from "../../i18n.js";
import { COLOURS, isBrandName, resolveColour } from "./colours.js";
import { mark } from "./panel.js";
import type { BrandName, Colour, Gradient, Paint, Stop } from "./types.js";

const MAX_STOPS = 16;

function parseHex6(raw: string): string {
  const m = raw.trim().toLowerCase().match(/^#([0-9a-f]{6})/);
  return m ? `#${m[1]}` : "#35b544";
}

function colourParts(colour: Colour): { hex6: string; alphaPct: number } {
  const resolved = resolveColour(colour).trim().toLowerCase();
  if (/^#[0-9a-f]{8}$/.test(resolved)) {
    const a = Number.parseInt(resolved.slice(7, 9), 16);
    return { hex6: resolved.slice(0, 7), alphaPct: Math.round((a / 255) * 100) };
  }
  return { hex6: parseHex6(resolved), alphaPct: 100 };
}

function buildColour(hex6: string, alphaPct: number): Colour {
  const clean = parseHex6(hex6);
  const clamped = Math.max(0, Math.min(100, Math.round(alphaPct)));
  if (clamped >= 100) return clean as Colour;
  const aa = Math.round((clamped / 100) * 255)
    .toString(16)
    .padStart(2, "0");
  return `${clean}${aa}` as Colour;
}

function normalizeStops(stops: Stop[]): Stop[] {
  const copy = stops.map((s) => ({
    offset: Math.max(0, Math.min(1000, Math.round(s.offset))),
    color: s.color,
  }));
  copy.sort((a, b) => a.offset - b.offset);
  return copy;
}

function brandSwatches(
  current: Colour | null,
  onPick: (colour: Colour) => void,
  fkPrefix: string,
): HTMLElement {
  const grid = el("div", "ps-swatches");
  grid.setAttribute("role", "group");
  grid.setAttribute("aria-label", t("posters.brandColours"));

  for (const name of COLOURS) {
    const selected = current === name;
    const btn = el("button", selected ? "ps-swatch ps-swatch-on" : "ps-swatch");
    btn.type = "button";
    btn.style.backgroundColor = resolveColour(name);
    const colourLabel = t(`posters.colour.${name}`);
    btn.setAttribute("aria-label", colourLabel);
    btn.setAttribute("aria-pressed", String(selected));
    btn.title = colourLabel;
    mark(btn, `${fkPrefix}-${name}`);
    btn.addEventListener("click", () => onPick(name));
    grid.appendChild(btn);
  }
  return grid;
}

function customColourControls(
  current: Colour,
  onPick: (colour: Colour) => void,
  fkPrefix: string,
): HTMLElement {
  const { hex6, alphaPct } = colourParts(current);
  const box = el("div", "ps-custom-col");

  const row = el("div", "ps-col-row");
  const colorInp = el("input", "ps-col-native");
  colorInp.type = "color";
  colorInp.value = hex6;
  colorInp.setAttribute("aria-label", t("posters.customColour"));
  mark(colorInp, `${fkPrefix}-native`);
  colorInp.addEventListener("change", () => {
    onPick(buildColour(colorInp.value, alphaPct));
  });

  const hexInp = el("input", "inp inp-sm ps-col-hex");
  hexInp.type = "text";
  hexInp.maxLength = 9;
  hexInp.value = isBrandName(current) ? hex6 : current;
  hexInp.setAttribute("aria-label", t("posters.colourCode"));
  mark(hexInp, `${fkPrefix}-hex`);
  hexInp.addEventListener("change", () => {
    const v = hexInp.value.trim().toLowerCase();
    if (/^#[0-9a-f]{6}([0-9a-f]{2})?$/.test(v)) {
      onPick(v as Colour);
    } else {
      hexInp.value = isBrandName(current) ? hex6 : current;
    }
  });
  row.append(colorInp, hexInp);

  const opRow = el("div", "ps-op-row");
  const opLbl = el("label", "muted ps-op-lbl", t("posters.opacity", { percent: alphaPct }));
  const opId = `ps-op-${fkPrefix}`;
  opLbl.htmlFor = opId;
  const slider = el("input", "ps-op-slider");
  slider.id = opId;
  slider.type = "range";
  slider.min = "0";
  slider.max = "100";
  slider.step = "1";
  slider.value = String(alphaPct);
  mark(slider, `${fkPrefix}-alpha`);
  slider.addEventListener("input", () => {
    opLbl.textContent = t("posters.opacity", { percent: Number(slider.value) });
  });
  slider.addEventListener("change", () => {
    onPick(buildColour(hex6, Number(slider.value)));
  });
  opRow.append(opLbl, slider);

  box.append(row, opRow);
  return box;
}

/** Solid colour picker (brand colours first, plus custom colour and see-through). */
export function renderColourPicker(
  label: string,
  current: Colour,
  onPick: (colour: Colour) => void,
  fkPrefix: string,
): HTMLElement {
  const wrap = el("div", "ps-field");
  wrap.appendChild(el("div", "field-label", label));
  wrap.appendChild(brandSwatches(current, onPick, fkPrefix));
  wrap.appendChild(customColourControls(current, onPick, fkPrefix));
  return wrap;
}

function renderGradientEditor(
  grad: Gradient,
  onChange: (next: Gradient) => void,
  fkPrefix: string,
): HTMLElement {
  const box = el("div", "ps-grad-box");

  if (grad.kind === "linear") {
    const row = el("div", "ps-grad-param");
    const lbl = el("label", "muted", t("posters.gradAngle"));
    const id = `ps-ga-${fkPrefix}`;
    lbl.htmlFor = id;
    const inp = el("input", "inp inp-sm ps-rot-inp");
    inp.id = id;
    inp.type = "number";
    inp.min = "0";
    inp.max = "359";
    inp.step = "5";
    inp.value = String(Math.round(grad.angle / 10));
    mark(inp, `${fkPrefix}-angle`);
    inp.addEventListener("change", () => {
      const deg = Number(inp.value);
      if (!Number.isFinite(deg)) return;
      const angle = ((Math.round(deg * 10) % 3600) + 3600) % 3600;
      onChange({ ...grad, angle });
    });
    row.append(lbl, inp);
    box.appendChild(row);
  } else {
    const grid = el("div", "ps-grad-radial");
    const makeNum = (lblText: string, valPct: number, min: number, max: number, key: "cx" | "cy" | "radius"): HTMLElement => {
      const cell = el("div", "ps-field");
      const id = `ps-gr-${fkPrefix}-${key}`;
      const lbl = el("label", "muted", lblText);
      lbl.htmlFor = id;
      const inp = el("input", "inp inp-sm");
      inp.id = id;
      inp.type = "number";
      inp.min = String(min);
      inp.max = String(max);
      inp.step = "5";
      inp.value = String(valPct);
      mark(inp, `${fkPrefix}-${key}`);
      inp.addEventListener("change", () => {
        const v = Number(inp.value);
        if (!Number.isFinite(v)) return;
        const clamped = Math.max(min, Math.min(max, Math.round(v))) * 10;
        onChange({ ...grad, [key]: Math.max(key === "radius" ? 1 : -1000, Math.min(2000, clamped)) });
      });
      cell.append(lbl, inp);
      return cell;
    };
    grid.append(
      makeNum(t("posters.gradCx"), Math.round(grad.cx / 10), -100, 200, "cx"),
      makeNum(t("posters.gradCy"), Math.round(grad.cy / 10), -100, 200, "cy"),
      makeNum(t("posters.gradRadius"), Math.round(grad.radius / 10), 1, 200, "radius"),
    );
    box.appendChild(grid);
  }

  const stopsHead = el("div", "muted", t("posters.gradStops"));
  box.appendChild(stopsHead);

  grad.stops.forEach((stop, idx) => {
    const row = el("div", "ps-stop-row");
    const { hex6, alphaPct } = colourParts(stop.color);

    const colInp = el("input", "ps-col-native");
    colInp.type = "color";
    colInp.value = hex6;
    colInp.setAttribute("aria-label", t("posters.gradStopColour", { index: idx + 1 }));
    mark(colInp, `${fkPrefix}-sc-${idx}`);
    colInp.addEventListener("change", () => {
      const stops = grad.stops.map((s, i) => (i === idx ? { ...s, color: buildColour(colInp.value, alphaPct) } : s));
      onChange({ ...grad, stops: normalizeStops(stops) });
    });

    const brandSel = el("select", "inp inp-sm ps-stop-brand");
    brandSel.setAttribute("aria-label", t("posters.brandColours"));
    mark(brandSel, `${fkPrefix}-sb-${idx}`);
    const customOpt = el("option", "", t("posters.customShort"));
    customOpt.value = "";
    customOpt.selected = !isBrandName(stop.color);
    brandSel.appendChild(customOpt);
    for (const b of COLOURS) {
      const opt = el("option", "", t(`posters.colour.${b}`));
      opt.value = b;
      opt.selected = stop.color === b;
      brandSel.appendChild(opt);
    }
    brandSel.addEventListener("change", () => {
      if (!brandSel.value) return;
      const stops = grad.stops.map((s, i) => (i === idx ? { ...s, color: brandSel.value as BrandName } : s));
      onChange({ ...grad, stops: normalizeStops(stops) });
    });

    const posInp = el("input", "inp inp-sm ps-stop-num");
    posInp.type = "number";
    posInp.min = "0";
    posInp.max = "100";
    posInp.step = "5";
    posInp.value = String(Math.round(stop.offset / 10));
    posInp.setAttribute("aria-label", t("posters.gradStopPos", { index: idx + 1 }));
    mark(posInp, `${fkPrefix}-sp-${idx}`);
    posInp.addEventListener("change", () => {
      const v = Number(posInp.value);
      if (!Number.isFinite(v)) return;
      const off = Math.max(0, Math.min(100, Math.round(v))) * 10;
      const stops = grad.stops.map((s, i) => (i === idx ? { ...s, offset: off } : s));
      onChange({ ...grad, stops: normalizeStops(stops) });
    });

    const opInp = el("input", "inp inp-sm ps-stop-num");
    opInp.type = "number";
    opInp.min = "0";
    opInp.max = "100";
    opInp.step = "5";
    opInp.value = String(alphaPct);
    opInp.setAttribute("aria-label", t("posters.gradStopAlpha", { index: idx + 1 }));
    mark(opInp, `${fkPrefix}-sa-${idx}`);
    opInp.addEventListener("change", () => {
      const v = Number(opInp.value);
      if (!Number.isFinite(v)) return;
      const stops = grad.stops.map((s, i) => (i === idx ? { ...s, color: buildColour(hex6, v) } : s));
      onChange({ ...grad, stops: normalizeStops(stops) });
    });

    const rmBtn = el("button", "ps-layer-act", "×");
    rmBtn.type = "button";
    rmBtn.disabled = grad.stops.length <= 2;
    rmBtn.setAttribute("aria-label", t("posters.gradRemoveStop"));
    mark(rmBtn, `${fkPrefix}-sr-${idx}`);
    rmBtn.addEventListener("click", () => {
      if (grad.stops.length <= 2) return;
      onChange({ ...grad, stops: grad.stops.filter((_, i) => i !== idx) });
    });

    row.append(colInp, brandSel, posInp, opInp, rmBtn);
    box.appendChild(row);
  });

  if (grad.stops.length < MAX_STOPS) {
    const addBtn = mark(
      button(t("posters.gradAddStop"), "outline", () => {
        const stops = normalizeStops([...grad.stops, { offset: 500, color: "yellow" }]);
        onChange({ ...grad, stops });
      }),
      `${fkPrefix}-sadd`,
    );
    addBtn.classList.add("ps-mini-btn");
    box.appendChild(addBtn);
  }

  return box;
}

/** Paint picker supporting None, Solid (brand + custom + see-through), Linear and Radial blends. */
export function renderPaintPicker(
  label: string,
  current: Paint | null,
  allowNone: boolean,
  onPick: (paint: Paint | null) => void,
  fkPrefix: string,
): HTMLElement {
  const wrap = el("div", "ps-field");
  wrap.appendChild(el("div", "field-label", label));

  const mode =
    current === null ? "none" : typeof current === "string" ? "solid" : current.kind;

  const modeRow = el("div", "ps-paint-modes");
  modeRow.setAttribute("role", "group");
  modeRow.setAttribute("aria-label", label);

  const firstColour = (): Colour =>
    typeof current === "string"
      ? current
      : current && current.stops.length > 0
        ? current.stops[0].color
        : "green";

  const modes: { id: "none" | "solid" | "linear" | "radial"; text: string; run: () => void }[] = [];
  if (allowNone) {
    modes.push({ id: "none", text: t("posters.colourNone"), run: () => onPick(null) });
  }
  modes.push(
    {
      id: "solid",
      text: t("posters.paintSolid"),
      run: () => onPick(firstColour()),
    },
    {
      id: "linear",
      text: t("posters.paintLinear"),
      run: () =>
        onPick({
          kind: "linear",
          angle: 900,
          stops:
            current && typeof current !== "string"
              ? current.stops
              : [
                  { offset: 0, color: firstColour() },
                  { offset: 1000, color: "greenLight" },
                ],
        }),
    },
    {
      id: "radial",
      text: t("posters.paintRadial"),
      run: () =>
        onPick({
          kind: "radial",
          cx: 500,
          cy: 500,
          radius: 500,
          stops:
            current && typeof current !== "string"
              ? current.stops
              : [
                  { offset: 0, color: firstColour() },
                  { offset: 1000, color: "greenLight" },
                ],
        }),
    },
  );

  for (const m of modes) {
    const active = mode === m.id;
    const btn = mark(button(m.text, active ? "primary" : "outline", m.run), `${fkPrefix}-m-${m.id}`);
    btn.setAttribute("aria-pressed", String(active));
    btn.classList.add("ps-mini-btn");
    modeRow.appendChild(btn);
  }
  wrap.appendChild(modeRow);

  if (typeof current === "string") {
    wrap.appendChild(brandSwatches(current, (col) => onPick(col), fkPrefix));
    wrap.appendChild(customColourControls(current, (col) => onPick(col), fkPrefix));
  } else if (current !== null) {
    wrap.appendChild(renderGradientEditor(current, (g) => onPick(g), fkPrefix));
  }

  return wrap;
}
