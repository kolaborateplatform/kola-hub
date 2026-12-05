import { el } from "../../dom.js";
import { t } from "../../i18n.js";
import type { HelpOriginRoute } from "./comfort.js";

const SVG_NS = "http://www.w3.org/2000/svg";

export type DiagramKind = "clean" | "posters" | "backup" | "annotate";

export interface ScreenGuideDef {
  route: HelpOriginRoute;
  titleKey: string;
  forKey: string;
  stepKeys: readonly string[];
  diagram?: DiagramKind;
}

export interface ProblemDef {
  id: string;
  titleKey: string;
  stepKeys: readonly string[];
}

export const SCREEN_GUIDES: readonly ScreenGuideDef[] = [
  {
    route: "home",
    titleKey: "help.guide.home.title",
    forKey: "help.guide.home.for",
    stepKeys: [
      "help.guide.home.s1",
      "help.guide.home.s2",
      "help.guide.home.s3",
      "help.guide.home.s4",
    ],
  },
  {
    route: "files",
    titleKey: "help.guide.files.title",
    forKey: "help.guide.files.for",
    stepKeys: [
      "help.guide.files.s1",
      "help.guide.files.s2",
      "help.guide.files.s3",
      "help.guide.files.s4",
    ],
  },
  {
    route: "clean",
    titleKey: "help.guide.clean.title",
    forKey: "help.guide.clean.for",
    stepKeys: [
      "help.guide.clean.s1",
      "help.guide.clean.s2",
      "help.guide.clean.s3",
      "help.guide.clean.s4",
      "help.guide.clean.s5",
    ],
    diagram: "clean",
  },
  {
    route: "sheets",
    titleKey: "help.guide.sheets.title",
    forKey: "help.guide.sheets.for",
    stepKeys: [
      "help.guide.sheets.s1",
      "help.guide.sheets.s2",
      "help.guide.sheets.s3",
      "help.guide.sheets.s4",
      "help.guide.sheets.s5",
    ],
  },
  {
    route: "dashboards",
    titleKey: "help.guide.dashboards.title",
    forKey: "help.guide.dashboards.for",
    stepKeys: [
      "help.guide.dashboards.s1",
      "help.guide.dashboards.s2",
      "help.guide.dashboards.s3",
      "help.guide.dashboards.s4",
      "help.guide.dashboards.s5",
    ],
  },
  {
    route: "annotate",
    titleKey: "help.guide.annotate.title",
    forKey: "help.guide.annotate.for",
    stepKeys: [
      "help.guide.annotate.s1",
      "help.guide.annotate.s2",
      "help.guide.annotate.s3",
      "help.guide.annotate.s4",
      "help.guide.annotate.s5",
    ],
    diagram: "annotate",
  },
  {
    route: "docs",
    titleKey: "help.guide.docs.title",
    forKey: "help.guide.docs.for",
    stepKeys: [
      "help.guide.docs.s1",
      "help.guide.docs.s2",
      "help.guide.docs.s3",
      "help.guide.docs.s4",
      "help.guide.docs.s5",
    ],
  },
  {
    route: "slides",
    titleKey: "help.guide.slides.title",
    forKey: "help.guide.slides.for",
    stepKeys: [
      "help.guide.slides.s1",
      "help.guide.slides.s2",
      "help.guide.slides.s3",
      "help.guide.slides.s4",
      "help.guide.slides.s5",
    ],
  },
  {
    route: "posters",
    titleKey: "help.guide.posters.title",
    forKey: "help.guide.posters.for",
    stepKeys: [
      "help.guide.posters.s1",
      "help.guide.posters.s2",
      "help.guide.posters.s3",
      "help.guide.posters.s4",
      "help.guide.posters.s5",
      "help.guide.posters.s6",
    ],
    diagram: "posters",
  },
  {
    route: "backup",
    titleKey: "help.guide.backup.title",
    forKey: "help.guide.backup.for",
    stepKeys: [
      "help.guide.backup.s1",
      "help.guide.backup.s2",
      "help.guide.backup.s3",
      "help.guide.backup.s4",
      "help.guide.backup.s5",
    ],
    diagram: "backup",
  },
  {
    route: "settings",
    titleKey: "help.guide.settings.title",
    forKey: "help.guide.settings.for",
    stepKeys: [
      "help.guide.settings.s1",
      "help.guide.settings.s2",
      "help.guide.settings.s3",
      "help.guide.settings.s4",
      "help.guide.settings.s5",
    ],
  },
];

export const PROBLEMS: readonly ProblemDef[] = [
  {
    id: "cantFindFile",
    titleKey: "help.prob.cantFindFile.title",
    stepKeys: [
      "help.prob.cantFindFile.s1",
      "help.prob.cantFindFile.s2",
      "help.prob.cantFindFile.s3",
      "help.prob.cantFindFile.s4",
    ],
  },
  {
    id: "wontOpen",
    titleKey: "help.prob.wontOpen.title",
    stepKeys: [
      "help.prob.wontOpen.s1",
      "help.prob.wontOpen.s2",
      "help.prob.wontOpen.s3",
      "help.prob.wontOpen.s4",
    ],
  },
  {
    id: "looksDifferent",
    titleKey: "help.prob.looksDifferent.title",
    stepKeys: [
      "help.prob.looksDifferent.s1",
      "help.prob.looksDifferent.s2",
      "help.prob.looksDifferent.s3",
      "help.prob.looksDifferent.s4",
    ],
  },
  {
    id: "diskFull",
    titleKey: "help.prob.diskFull.title",
    stepKeys: [
      "help.prob.diskFull.s1",
      "help.prob.diskFull.s2",
      "help.prob.diskFull.s3",
      "help.prob.diskFull.s4",
    ],
  },
  {
    id: "forgotWords",
    titleKey: "help.prob.forgotWords.title",
    stepKeys: [
      "help.prob.forgotWords.s1",
      "help.prob.forgotWords.s2",
      "help.prob.forgotWords.s3",
    ],
  },
  {
    id: "updateFailed",
    titleKey: "help.prob.updateFailed.title",
    stepKeys: [
      "help.prob.updateFailed.s1",
      "help.prob.updateFailed.s2",
      "help.prob.updateFailed.s3",
      "help.prob.updateFailed.s4",
    ],
  },
];

export function guideForRoute(route: HelpOriginRoute): ScreenGuideDef {
  return SCREEN_GUIDES.find((g) => g.route === route) ?? SCREEN_GUIDES[0];
}

function svgEl(tag: string, attrs: Record<string, string>, text?: string): SVGElement {
  const node = document.createElementNS(SVG_NS, tag);
  for (const [k, v] of Object.entries(attrs)) {
    node.setAttribute(k, v);
  }
  if (text !== undefined) {
    node.textContent = text;
  }
  return node;
}

export function renderDiagram(kind: DiagramKind): HTMLElement {
  const figure = el("figure", "help-figure");
  const svg = document.createElementNS(SVG_NS, "svg");
  svg.setAttribute("viewBox", "0 0 280 72");
  svg.setAttribute("aria-hidden", "true");
  svg.setAttribute("class", "help-diagram");

  let captionKey = "";
  if (kind === "clean") {
    captionKey = "help.svg.cleanCaption";
    svg.append(
      svgEl("rect", { x: "6", y: "14", width: "80", height: "44", rx: "8", class: "hsvg-red" }),
      svgEl("text", { x: "46", y: "41", "text-anchor": "middle", class: "hsvg-txt-red" }, t("help.svg.cleanOld")),
      svgEl("path", { d: "M90 36h12m-4-4 4 4-4 4", class: "hsvg-stroke" }),
      svgEl("rect", { x: "106", y: "14", width: "80", height: "44", rx: "8", class: "hsvg-green" }),
      svgEl("text", { x: "146", y: "41", "text-anchor": "middle", class: "hsvg-txt-green" }, t("help.svg.cleanNew")),
      svgEl("rect", { x: "194", y: "14", width: "80", height: "44", rx: "8", class: "hsvg-amber" }),
      svgEl("text", { x: "234", y: "41", "text-anchor": "middle", class: "hsvg-txt-amber" }, t("help.svg.cleanCheck")),
    );
  } else if (kind === "posters") {
    captionKey = "help.svg.postersCaption";
    svg.append(
      svgEl("rect", { x: "20", y: "6", width: "110", height: "60", rx: "6", class: "hsvg-card" }),
      svgEl("rect", { x: "30", y: "14", width: "90", height: "14", rx: "3", class: "hsvg-green" }),
      svgEl("text", { x: "75", y: "24", "text-anchor": "middle", class: "hsvg-txt-green" }, t("help.svg.postersTitle")),
      svgEl("rect", { x: "30", y: "34", width: "42", height: "24", rx: "3", class: "hsvg-soft" }),
      svgEl("text", { x: "51", y: "50", "text-anchor": "middle", class: "hsvg-txt" }, t("help.svg.postersWords")),
      svgEl("rect", { x: "78", y: "34", width: "42", height: "24", rx: "3", class: "hsvg-amber" }),
      svgEl("text", { x: "99", y: "50", "text-anchor": "middle", class: "hsvg-txt-amber" }, t("help.svg.postersPic")),
      svgEl("path", { d: "M144 36h24m-5-5 5 5-5 5", class: "hsvg-stroke" }),
      svgEl("rect", { x: "180", y: "14", width: "80", height: "44", rx: "8", class: "hsvg-green" }),
      svgEl("text", { x: "220", y: "40", "text-anchor": "middle", class: "hsvg-txt-green" }, "PNG / PDF"),
    );
  } else if (kind === "backup") {
    captionKey = "help.svg.backupCaption";
    svg.append(
      svgEl("rect", { x: "34", y: "24", width: "36", height: "30", rx: "6", class: "hsvg-green" }),
      svgEl("path", { d: "M42 24v-6a10 10 0 0 1 20 0v6", class: "hsvg-stroke" }),
      svgEl("path", { d: "M84 38h28m-5-5 5 5-5 5", class: "hsvg-stroke" }),
      svgEl("rect", { x: "124", y: "18", width: "76", height: "38", rx: "8", class: "hsvg-card" }),
      svgEl("rect", { x: "200", y: "26", width: "18", height: "22", rx: "3", class: "hsvg-soft" }),
      svgEl("text", { x: "162", y: "42", "text-anchor": "middle", class: "hsvg-txt" }, t("help.svg.backupUsb")),
    );
  } else {
    captionKey = "help.svg.annotateCaption";
    for (let i = 0; i < 3; i++) {
      const x = 36 + i * 76;
      svg.append(
        svgEl("rect", { x: String(x), y: "14", width: "56", height: "44", rx: "8", class: "hsvg-card" }),
        svgEl("text", { x: String(x + 28), y: "42", "text-anchor": "middle", class: "hsvg-txt" }, String(i + 1)),
      );
    }
  }

  figure.append(svg, el("figcaption", "muted", t(captionKey)));
  return figure;
}
