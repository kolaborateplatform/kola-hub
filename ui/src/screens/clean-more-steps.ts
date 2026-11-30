import { el } from "../dom.js";
import { t } from "../i18n.js";
import type { CaseStyle, RowTest, Step } from "../types.js";

/** The steps made here, apart from the older ones in clean-fix.ts. */
export type MoreKind = Extract<
  Step["type"],
  | "splitColumn"
  | "joinColumns"
  | "findReplace"
  | "fillEmpty"
  | "changeCase"
  | "removeColumn"
  | "moveColumn"
  | "keepRows"
  | "flagOutsideRange"
>;

export const MORE_OPTIONS: [MoreKind, string][] = [
  ["splitColumn", "clean.stepSplit"],
  ["joinColumns", "clean.stepJoin"],
  ["findReplace", "clean.stepFindReplace"],
  ["fillEmpty", "clean.stepFillEmpty"],
  ["changeCase", "clean.stepChangeCase"],
  ["removeColumn", "clean.stepRemoveColumn"],
  ["moveColumn", "clean.stepMoveColumn"],
  ["keepRows", "clean.stepKeepRows"],
  ["flagOutsideRange", "clean.stepFlagRange"],
];

// The same limits the engine enforces, so the form never offers more than a step may do.
const MAX_PARTS = 10;
const MAX_TEXT = 200;
const MAX_REPLACEMENT = 1000;
const NAME_SHOWN = 30;

type TestKind = RowTest["kind"];

const draft = {
  separator: ",",
  parts: 2,
  joinColumns: [] as string[],
  joinSeparator: " ",
  joinName: "",
  find: "",
  replace: "",
  matchCase: false,
  fillValue: "",
  caseStyle: "title" as CaseStyle,
  before: "",
  testKind: "equals" as TestKind,
  testText: "",
  min: "",
  max: "",
};

export function isMoreKind(kind: string): kind is MoreKind {
  return MORE_OPTIONS.some(([k]) => k === kind);
}

/** True when the form picks one column with the shared column menu. */
export function usesColumnMenu(kind: string): boolean {
  return isMoreKind(kind) && kind !== "joinColumns";
}

function short(text: string): string {
  return text.length > NAME_SHOWN ? `${text.slice(0, NAME_SHOWN)}...` : text;
}

function rangeText(min: string, max: string): string {
  if (min !== "" && max !== "") return t("clean.rangeBetween", { min, max });
  return min !== "" ? t("clean.rangeFrom", { min }) : t("clean.rangeUpTo", { max });
}

function caseName(style: CaseStyle): string {
  return t(`clean.caseName${style[0].toUpperCase()}${style.slice(1)}`);
}

function testName(test: RowTest): string {
  switch (test.kind) {
    case "equals":
      return t("clean.testNameEquals", { text: short(test.text) });
    case "contains":
      return t("clean.testNameContains", { text: short(test.text) });
    case "isEmpty":
      return t("clean.testNameIsEmpty");
    case "numberRange":
      return t("clean.testNameRange", { range: rangeText(test.min, test.max) });
  }
}

/** The plain name shown in the step list, or null when the step is not one of these. */
export function moreStepName(step: Step): string | null {
  switch (step.type) {
    case "splitColumn":
      return t("clean.stepNameSplit", { column: step.column, separator: short(step.separator), parts: step.parts });
    case "joinColumns":
      return t("clean.stepNameJoin", { columns: step.columns.join(", "), name: step.name });
    case "findReplace":
      return t("clean.stepNameFindReplace", { column: step.column, find: short(step.find), replace: short(step.replace) });
    case "fillEmpty":
      return t("clean.stepNameFillEmpty", { column: step.column, value: short(step.value) });
    case "changeCase":
      return t("clean.stepNameChangeCase", { column: step.column, style: caseName(step.style) });
    case "removeColumn":
      return t("clean.stepNameRemoveColumn", { column: step.column });
    case "moveColumn":
      return step.before === null
        ? t("clean.stepNameMoveColumnEnd", { column: step.column })
        : t("clean.stepNameMoveColumn", { column: step.column, before: step.before });
    case "keepRows":
      return t("clean.stepNameKeepRows", { column: step.column, test: testName(step.test) });
    case "flagOutsideRange":
      return t("clean.stepNameFlagRange", { column: step.column, range: rangeText(step.min, step.max) });
    default:
      return null;
  }
}

/** Steps with the same signature count as already done when the next useful step is picked. */
export function moreStepSignature(step: Step): string | null {
  return isMoreKind(step.type) ? `${step.type}:${JSON.stringify(step)}` : null;
}

/** Fills the form from a step, so a step picked from the list can be looked at again. */
export function seedMoreDraft(step: Step): void {
  switch (step.type) {
    case "splitColumn":
      draft.separator = step.separator;
      draft.parts = step.parts;
      break;
    case "joinColumns":
      draft.joinColumns = [...step.columns];
      draft.joinSeparator = step.separator;
      draft.joinName = step.name;
      break;
    case "findReplace":
      draft.find = step.find;
      draft.replace = step.replace;
      draft.matchCase = step.matchCase;
      break;
    case "fillEmpty":
      draft.fillValue = step.value;
      break;
    case "changeCase":
      draft.caseStyle = step.style;
      break;
    case "moveColumn":
      draft.before = step.before ?? "";
      break;
    case "keepRows":
      draft.testKind = step.test.kind;
      if (step.test.kind === "equals" || step.test.kind === "contains") {
        draft.testText = step.test.text;
        draft.matchCase = step.test.matchCase;
      } else if (step.test.kind === "numberRange") {
        draft.min = step.test.min;
        draft.max = step.test.max;
      }
      break;
    case "flagOutsideRange":
      draft.min = step.min;
      draft.max = step.max;
      break;
    default:
      break;
  }
}

function numberOrEmpty(text: string): boolean {
  return text.trim() === "" || /^[-+]?\d[\d,]*(\.\d+)?$/.test(text.trim());
}

function rangeOk(min: string, max: string): boolean {
  if (min.trim() === "" && max.trim() === "") return false;
  if (!numberOrEmpty(min) || !numberOrEmpty(max)) return false;
  const [low, high] = [min, max].map((v) => Number(v.replace(/,/g, "")));
  return min.trim() === "" || max.trim() === "" || low <= high;
}

function buildTest(): RowTest | null {
  switch (draft.testKind) {
    case "equals":
      return draft.testText.length <= MAX_TEXT ? { kind: "equals", text: draft.testText, matchCase: draft.matchCase } : null;
    case "contains":
      return draft.testText !== "" && draft.testText.length <= MAX_TEXT
        ? { kind: "contains", text: draft.testText, matchCase: draft.matchCase }
        : null;
    case "isEmpty":
      return { kind: "isEmpty" };
    case "numberRange":
      return rangeOk(draft.min, draft.max) ? { kind: "numberRange", min: draft.min.trim(), max: draft.max.trim() } : null;
  }
}

/** The step the form describes, or null while it is not complete. */
export function buildMoreStep(kind: MoreKind, column: string): Step | null {
  const needsColumn = kind !== "joinColumns";
  if (needsColumn && column === "") return null;
  switch (kind) {
    case "splitColumn":
      return draft.separator !== "" && draft.separator.length <= MAX_TEXT && draft.parts >= 2 && draft.parts <= MAX_PARTS
        ? { type: "splitColumn", column, separator: draft.separator, parts: draft.parts }
        : null;
    case "joinColumns":
      return draft.joinColumns.length >= 2 && draft.joinName.trim() !== "" && draft.joinName.length <= MAX_TEXT && draft.joinSeparator.length <= MAX_TEXT
        ? { type: "joinColumns", columns: draft.joinColumns, separator: draft.joinSeparator, name: draft.joinName.trim() }
        : null;
    case "findReplace":
      return draft.find !== "" && draft.find.length <= MAX_TEXT && draft.replace.length <= MAX_REPLACEMENT
        ? { type: "findReplace", column, find: draft.find, replace: draft.replace, matchCase: draft.matchCase }
        : null;
    case "fillEmpty":
      return { type: "fillEmpty", column, value: draft.fillValue };
    case "changeCase":
      return { type: "changeCase", column, style: draft.caseStyle };
    case "removeColumn":
      return { type: "removeColumn", column };
    case "moveColumn":
      return draft.before === column ? null : { type: "moveColumn", column, before: draft.before === "" ? null : draft.before };
    case "keepRows": {
      const test = buildTest();
      return test ? { type: "keepRows", column, test } : null;
    }
    case "flagOutsideRange":
      return rangeOk(draft.min, draft.max) ? { type: "flagOutsideRange", column, min: draft.min.trim(), max: draft.max.trim() } : null;
  }
}

function labelled(id: string, key: string, input: HTMLElement): HTMLElement {
  const wrap = el("div", "mt-sm");
  const label = el("label", "field-label", t(key));
  label.htmlFor = id;
  input.id = id;
  wrap.append(label, input);
  return wrap;
}

function textBox(value: string, maxLength: number, onInput: (value: string) => void): HTMLInputElement {
  const inp = el("input", "inp");
  inp.type = "text";
  inp.maxLength = maxLength;
  inp.value = value;
  inp.addEventListener("input", () => onInput(inp.value));
  return inp;
}

function checkRow(key: string, checked: boolean, onChange: (checked: boolean) => void): HTMLElement {
  const row = el("label", "check-row mt-sm");
  const box = el("input");
  box.type = "checkbox";
  box.checked = checked;
  box.addEventListener("change", () => onChange(box.checked));
  row.append(box, el("span", "", t(key)));
  return row;
}

function select(options: [string, string][], value: string, onChange: (value: string) => void): HTMLSelectElement {
  const sel = el("select", "inp");
  for (const [val, text] of options) {
    const opt = el("option", "", text);
    opt.value = val;
    sel.appendChild(opt);
  }
  sel.value = value;
  sel.addEventListener("change", () => onChange(sel.value));
  return sel;
}

function note(key: string): HTMLElement {
  return el("div", "muted mt-sm", t(key));
}

function renderTestFields(onRedraw: () => void): HTMLElement {
  const wrap = el("div");
  const tests: [string, string][] = [
    ["equals", t("clean.testEquals")],
    ["contains", t("clean.testContains")],
    ["isEmpty", t("clean.testIsEmpty")],
    ["numberRange", t("clean.testRange")],
  ];
  wrap.appendChild(
    labelled(
      "clean-keep-test",
      "clean.keepTestLabel",
      select(tests, draft.testKind, (v) => {
        draft.testKind = v as TestKind;
        onRedraw();
      }),
    ),
  );
  if (draft.testKind === "equals" || draft.testKind === "contains") {
    wrap.appendChild(labelled("clean-keep-text", "clean.testTextLabel", textBox(draft.testText, MAX_TEXT, (v) => (draft.testText = v))));
    wrap.appendChild(
      checkRow("clean.matchCaseLabel", draft.matchCase, (v) => {
        draft.matchCase = v;
        onRedraw();
      }),
    );
  }
  if (draft.testKind === "numberRange") wrap.appendChild(renderRangeFields("clean-keep"));
  return wrap;
}

function renderRangeFields(prefix: string): HTMLElement {
  const wrap = el("div");
  wrap.append(
    labelled(`${prefix}-min`, "clean.minLabel", textBox(draft.min, MAX_TEXT, (v) => (draft.min = v))),
    labelled(`${prefix}-max`, "clean.maxLabel", textBox(draft.max, MAX_TEXT, (v) => (draft.max = v))),
    note("clean.rangeNote"),
  );
  return wrap;
}

/** The fields below the column menu for one of these steps. `onRedraw` is called when the form changes shape. */
export function renderMoreFields(kind: MoreKind, columns: string[], column: string, onRedraw: () => void): HTMLElement | null {
  switch (kind) {
    case "splitColumn": {
      const wrap = el("div");
      const parts = select(
        Array.from({ length: MAX_PARTS - 1 }, (_, i) => [String(i + 2), String(i + 2)] as [string, string]),
        String(draft.parts),
        (v) => {
          draft.parts = Number(v);
          onRedraw();
        },
      );
      wrap.append(
        labelled("clean-split-sep", "clean.splitSeparatorLabel", textBox(draft.separator, MAX_TEXT, (v) => (draft.separator = v))),
        labelled("clean-split-parts", "clean.splitPartsLabel", parts),
        note("clean.splitNote"),
      );
      return wrap;
    }
    case "joinColumns": {
      const wrap = el("div", "mt-sm");
      wrap.appendChild(el("div", "field-label", t("clean.joinPickLabel")));
      draft.joinColumns = draft.joinColumns.filter((c) => columns.includes(c));
      for (const name of columns) {
        const row = el("label", "check-row");
        const box = el("input");
        box.type = "checkbox";
        box.checked = draft.joinColumns.includes(name);
        box.addEventListener("change", () => {
          draft.joinColumns = box.checked ? [...draft.joinColumns, name] : draft.joinColumns.filter((c) => c !== name);
          onRedraw();
        });
        row.append(box, el("span", "", name));
        wrap.appendChild(row);
      }
      wrap.append(
        labelled("clean-join-sep", "clean.joinSeparatorLabel", textBox(draft.joinSeparator, MAX_TEXT, (v) => (draft.joinSeparator = v))),
        labelled("clean-join-name", "clean.joinNameLabel", textBox(draft.joinName, MAX_TEXT, (v) => (draft.joinName = v))),
        note("clean.joinNote"),
      );
      return wrap;
    }
    case "findReplace": {
      const wrap = el("div");
      wrap.append(
        labelled("clean-find", "clean.findLabel", textBox(draft.find, MAX_TEXT, (v) => (draft.find = v))),
        labelled("clean-replace", "clean.replaceLabel", textBox(draft.replace, MAX_REPLACEMENT, (v) => (draft.replace = v))),
        checkRow("clean.matchCaseLabel", draft.matchCase, (v) => {
          draft.matchCase = v;
          onRedraw();
        }),
        note("clean.findNote"),
      );
      return wrap;
    }
    case "fillEmpty":
      return labelled("clean-fill", "clean.fillValueLabel", textBox(draft.fillValue, MAX_REPLACEMENT, (v) => (draft.fillValue = v)));
    case "changeCase": {
      const styles: [string, string][] = [
        ["title", t("clean.caseTitle")],
        ["upper", t("clean.caseUpper")],
        ["lower", t("clean.caseLower")],
      ];
      return labelled(
        "clean-case",
        "clean.caseStyleLabel",
        select(styles, draft.caseStyle, (v) => {
          draft.caseStyle = v as CaseStyle;
          onRedraw();
        }),
      );
    }
    case "removeColumn":
      return note("clean.removeColumnNote");
    case "moveColumn": {
      const others: [string, string][] = [["", t("clean.moveToEnd")], ...columns.filter((c) => c !== column).map((c) => [c, c] as [string, string])];
      if (!others.some(([v]) => v === draft.before)) draft.before = "";
      return labelled(
        "clean-move-before",
        "clean.moveBeforeLabel",
        select(others, draft.before, (v) => {
          draft.before = v;
          onRedraw();
        }),
      );
    }
    case "keepRows": {
      const wrap = el("div");
      wrap.append(renderTestFields(onRedraw), note("clean.keepNote"));
      return wrap;
    }
    case "flagOutsideRange": {
      const wrap = el("div");
      wrap.append(renderRangeFields("clean-flag"), note("clean.flagNote"));
      return wrap;
    }
  }
}
