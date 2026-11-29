import { badge, button, el, icon, type IconName } from "../dom.js";
import { t } from "../i18n.js";
import { navigate } from "../state.js";
import type { ScreenParts } from "./types.js";

export function placeholderScreen(prefix: string, iconName: IconName): ScreenParts {
  const header = el("div", "topbar");
  const headText = el("div", "topbar-text");
  headText.append(
    el("h1", "topbar-title", t(`${prefix}.title`)),
    el("div", "topbar-sub", t(`${prefix}.subtitle`)),
  );
  header.appendChild(headText);

  const body = el("div", "page-body");
  const card = el("div", "card placeholder-card");
  const top = el("div", "row-gap");
  top.append(icon(iconName, "ic-md"), badge(t("common.notBuiltYet"), "amber"));
  card.append(
    top,
    el("h2", "card-title mt-sm", t(`${prefix}.heading`)),
    el("p", "muted", t(`${prefix}.body`)),
  );
  const actions = el("div", "mt-md");
  actions.appendChild(button(t("common.goClean"), "primary", () => navigate("clean"), "clean"));
  card.appendChild(actions);
  body.appendChild(card);

  return { header, body };
}
