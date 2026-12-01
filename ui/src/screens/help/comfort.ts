import type { Route, Settings } from "../../types.js";

const SVG_NS = "http://www.w3.org/2000/svg";
const HELP_STYLE_HREF = "styles/help.css";

export type HelpOriginRoute = Exclude<Route, "help">;

let lastOrigin: HelpOriginRoute = "home";

export function rememberHelpOrigin(route: Route): void {
  if (route !== "help") {
    lastOrigin = route;
  }
}

export function getHelpOrigin(): HelpOriginRoute {
  return lastOrigin;
}

export function ensureHelpStylesheet(): void {
  if (document.querySelector(`link[href="${HELP_STYLE_HREF}"]`)) return;
  const link = document.createElement("link");
  link.rel = "stylesheet";
  link.href = HELP_STYLE_HREF;
  document.head.appendChild(link);
}

/** Applies Comfort settings (text size and stronger contrast) to the root element. */
export function applyComfort(settings: Pick<Settings, "textSize" | "highContrast">): void {
  const root = document.documentElement;
  const isLarge = settings.textSize === "large";
  const isLarger = settings.textSize === "larger";
  const isContrast = Boolean(settings.highContrast);

  if (isLarge || isLarger || isContrast) {
    ensureHelpStylesheet();
  }

  root.classList.toggle("kh-text-large", isLarge);
  root.classList.toggle("kh-text-larger", isLarger);
  root.classList.toggle("kh-high-contrast", isContrast);
}

/** Inline SVG question-mark icon for the Help button (avoids editing shared dom.ts). */
export function helpQuestionIcon(className = "ic-md"): SVGSVGElement {
  const svg = document.createElementNS(SVG_NS, "svg");
  svg.setAttribute("viewBox", "0 0 24 24");
  svg.setAttribute("aria-hidden", "true");
  svg.setAttribute("class", className);

  const circle = document.createElementNS(SVG_NS, "circle");
  circle.setAttribute("cx", "12");
  circle.setAttribute("cy", "12");
  circle.setAttribute("r", "10");

  const path = document.createElementNS(SVG_NS, "path");
  path.setAttribute("d", "M9.09 9a3 3 0 0 1 5.83 1c0 2-3 3-3 3");

  const dot = document.createElementNS(SVG_NS, "line");
  dot.setAttribute("x1", "12");
  dot.setAttribute("y1", "17");
  dot.setAttribute("x2", "12.01");
  dot.setAttribute("y2", "17");

  svg.append(circle, path, dot);
  return svg;
}
