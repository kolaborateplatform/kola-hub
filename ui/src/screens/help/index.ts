import { button, el } from "../../dom.js";
import { t } from "../../i18n.js";
import { getRecentErrorCodes, navigate, renderApp, state } from "../../state.js";
import type { ScreenParts } from "../types.js";
import { getHelpOrigin, type HelpOriginRoute } from "./comfort.js";
import { guideForRoute, PROBLEMS, renderDiagram, SCREEN_GUIDES } from "./guides.js";

type HelpTab = "guide" | "problems" | "details";

let activeTab: HelpTab = "guide";
let selectedGuideRoute: HelpOriginRoute | null = null;
let copyStatus: "" | "copied" | "failed" = "";

export function leaveHelpScreen(): void {
  selectedGuideRoute = null;
  copyStatus = "";
}

function buildHelperText(): string | null {
  const name = state.settings.helperName?.trim() ?? "";
  const contact = state.settings.helperContact?.trim() ?? "";
  if (!name && !contact) return null;
  if (name && contact) return `${name} (${contact})`;
  return name || contact;
}

function renderHelperBox(compact: boolean): HTMLElement {
  const box = el("div", compact ? "help-helper-inline" : "card card-soft-green stack-xs");
  if (!compact) {
    box.appendChild(el("h2", "card-title text-green-dark", t("help.whoHelpsHeading")));
  }
  const helper = buildHelperText();
  if (helper) {
    box.appendChild(el("div", "bold break-word", helper));
  } else {
    box.appendChild(el("p", "muted", t("help.whoHelpsEmpty")));
  }
  if (!compact) {
    const actions = el("div", "mt-sm");
    actions.appendChild(
      button(t("help.whoHelpsEdit"), "outline", () => navigate("settings"), "settings"),
    );
    box.appendChild(actions);
  }
  return box;
}

function buildProblemDetailsText(): string {
  const codes = getRecentErrorCodes();
  const errorLine = codes.length > 0 ? codes.join(", ") : t("help.detailsErrorsNone");
  const screenSize = `${window.screen.width}x${window.screen.height}`;
  const windowSize = `${window.innerWidth}x${window.innerHeight}`;
  return [
    `${t("help.detailsFieldVersion")}: ${state.version}`,
    `${t("help.detailsFieldEngine")}: ${navigator.userAgent}`,
    `${t("help.detailsFieldScreen")}: ${screenSize}`,
    `${t("help.detailsFieldWindow")}: ${windowSize}`,
    `${t("help.detailsFieldLanguage")}: ${state.settings.language || "en"}`,
    `${t("help.detailsFieldErrors")}: ${errorLine}`,
  ].join("\n");
}

async function copyText(text: string): Promise<boolean> {
  if (navigator.clipboard?.writeText) {
    try {
      await navigator.clipboard.writeText(text);
      return true;
    } catch {
      // Fall through to selection-based copy.
    }
  }
  const area = document.createElement("textarea");
  area.value = text;
  area.setAttribute("readonly", "true");
  area.className = "help-sr-copy";
  document.body.appendChild(area);
  area.select();
  let ok = false;
  try {
    ok = document.execCommand("copy");
  } catch {
    ok = false;
  }
  area.remove();
  return ok;
}

function renderGuideTab(origin: HelpOriginRoute): HTMLElement {
  const route = selectedGuideRoute ?? origin;
  const guide = guideForRoute(route);
  const wrap = el("div", "card stack-md");

  const pickerRow = el("div", "help-picker-row");
  const pickerLabel = el("label", "help-picker-label", t("help.pickScreenLabel"));
  pickerLabel.htmlFor = "help-screen-select";
  const select = el("select", "inp inp-md");
  select.id = "help-screen-select";
  for (const item of SCREEN_GUIDES) {
    const opt = el("option", "", t(item.titleKey));
    opt.value = item.route;
    select.appendChild(opt);
  }
  select.value = route;
  select.addEventListener("change", () => {
    selectedGuideRoute = select.value as HelpOriginRoute;
    renderApp();
  });
  pickerRow.append(pickerLabel, select);

  const heading = el("h2", "help-guide-title", t(guide.titleKey));
  const purpose = el("p", "help-guide-for", t(guide.forKey));

  const stepsTitle = el("h3", "card-title-sm", t("help.guideStepsHeading"));
  const list = el("ol", "help-steps");
  for (const key of guide.stepKeys) {
    list.appendChild(el("li", "help-step", t(key)));
  }

  wrap.append(pickerRow, heading, purpose);
  if (guide.diagram) {
    wrap.appendChild(renderDiagram(guide.diagram));
  }
  wrap.append(stepsTitle, list);

  const backRow = el("div", "btn-row");
  const originGuide = guideForRoute(origin);
  backRow.appendChild(
    button(t("help.backTo", { screen: t(originGuide.titleKey) }), "outline", () => {
      navigate(origin);
    }),
  );
  wrap.appendChild(backRow);
  return wrap;
}

function renderProblemsTab(): HTMLElement {
  const wrap = el("div", "stack-md");
  wrap.appendChild(el("p", "muted", t("help.problemsIntro")));

  for (const prob of PROBLEMS) {
    const details = el("details", "card help-problem");
    const summary = el("summary", "help-problem-summary", t(prob.titleKey));
    const body = el("div", "help-problem-body stack-sm");

    const list = el("ol", "help-steps");
    for (const key of prob.stepKeys) {
      list.appendChild(el("li", "help-step", t(key)));
    }
    const helperPrompt = el("div", "help-ask-helper stack-xs");
    helperPrompt.append(
      el("div", "muted", t("help.askHelperNote")),
      renderHelperBox(true),
    );
    body.append(list, helperPrompt);
    details.append(summary, body);
    wrap.appendChild(details);
  }
  return wrap;
}

function renderDetailsTab(): HTMLElement {
  const wrap = el("div", "card stack-md");
  wrap.append(
    el("h2", "card-title", t("help.detailsHeading")),
    el("p", "muted", t("help.detailsIntro")),
  );

  const exactText = buildProblemDetailsText();
  const pre = el("pre", "help-details-pre", exactText);
  pre.tabIndex = 0;
  wrap.appendChild(pre);

  const actions = el("div", "btn-row");
  actions.appendChild(
    button(t("help.detailsCopy"), "primary", async () => {
      const ok = await copyText(exactText);
      copyStatus = ok ? "copied" : "failed";
      renderApp();
    }, "check"),
  );
  wrap.appendChild(actions);

  if (copyStatus === "copied") {
    const status = el("p", "text-green-dark body-sm", t("help.detailsCopied"));
    status.setAttribute("role", "status");
    wrap.appendChild(status);
  } else if (copyStatus === "failed") {
    const status = el("p", "text-amber body-sm", t("help.detailsCopyFailed"));
    status.setAttribute("role", "alert");
    wrap.appendChild(status);
  }
  return wrap;
}

export function renderHelpScreen(): ScreenParts {
  const origin = getHelpOrigin();
  const originGuide = guideForRoute(origin);

  const header = el("div", "topbar");
  const headText = el("div", "topbar-text");
  headText.append(
    el("h1", "topbar-title", t("help.title")),
    el("div", "topbar-sub", t("help.subtitle")),
  );
  const actions = el("div", "topbar-actions");
  actions.appendChild(
    button(t("help.backTo", { screen: t(originGuide.titleKey) }), "outline", () => {
      navigate(origin);
    }),
  );
  header.append(headText, actions);

  const body = el("div", "page-body");
  const tabBar = el("div", "help-tabs");
  tabBar.setAttribute("role", "tablist");
  const tabs: [HelpTab, string][] = [
    ["guide", t("help.tabGuide")],
    ["problems", t("help.tabProblems")],
    ["details", t("help.tabDetails")],
  ];
  for (const [id, label] of tabs) {
    const tabBtn = el("button", activeTab === id ? "help-tab active" : "help-tab", label);
    tabBtn.type = "button";
    tabBtn.setAttribute("role", "tab");
    tabBtn.setAttribute("aria-selected", activeTab === id ? "true" : "false");
    tabBtn.addEventListener("click", () => {
      activeTab = id;
      copyStatus = "";
      renderApp();
    });
    tabBar.appendChild(tabBtn);
  }

  const layout = el("div", "help-layout");
  const mainPane = el("div", "stack-md min-w-0");
  if (activeTab === "guide") {
    mainPane.appendChild(renderGuideTab(origin));
  } else if (activeTab === "problems") {
    mainPane.appendChild(renderProblemsTab());
  } else {
    mainPane.appendChild(renderDetailsTab());
  }

  const sidePane = el("div", "stack-md");
  sidePane.appendChild(renderHelperBox(false));

  layout.append(mainPane, sidePane);
  body.append(tabBar, layout);
  return { header, body };
}
