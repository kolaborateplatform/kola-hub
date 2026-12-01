import { api } from "./api.js";
import { button, el, icon } from "./dom.js";
import { formatBytes, t } from "./i18n.js";
import { renderApp, setNotice, showError, state } from "./state.js";
import type { UpdateOffer, UpdateStatus } from "./types.js";

/** Long enough for the window and the last project to open first. */
const FIRST_CHECK_DELAY_MS = 4000;

let status: UpdateStatus = { supported: false, offer: null };
let busy = false;

/** Redraws only the screens that show updates, so nobody loses their place while typing elsewhere. */
function redraw(): void {
  if (state.route === "home" || state.route === "settings") renderApp();
}

/** Asks quietly after start-up. Being offline, or any other failure, shows nothing. */
export function scheduleUpdateCheck(): void {
  setTimeout(() => {
    api.updateCheck(false).then(
      (found) => {
        status = found;
        if (found.offer && state.route === "home") renderApp();
      },
      () => undefined,
    );
  }, FIRST_CHECK_DELAY_MS);
}

async function download(): Promise<void> {
  busy = true;
  redraw();
  try {
    status = await api.updateDownload();
  } catch (err) {
    showError(err);
  } finally {
    busy = false;
    redraw();
  }
}

function action(offer: UpdateOffer): HTMLElement {
  if (offer.downloaded) {
    return button(t("update.install"), "primary", () => api.updateInstall().catch(showError));
  }
  const label = busy ? t("update.downloading") : t("update.download", { size: formatBytes(offer.size) });
  const control = button(label, "primary", () => void download());
  control.disabled = busy;
  return control;
}

/** The notice about a newer version, or nothing. */
export function updateNotice(): HTMLElement | null {
  const offer = status.offer;
  if (!offer) return null;
  const card = el("div", "card card-soft-green");
  const head = el("div", "row-gap");
  head.append(
    icon("check", "ic-md ic-green"),
    el("h2", "card-title text-green-dark", t("update.title", { version: offer.version })),
  );
  card.appendChild(head);
  if (offer.notes) card.appendChild(el("p", "body-sm", offer.notes));
  if (offer.downloaded) {
    const onMac = navigator.userAgent.includes("Mac");
    card.appendChild(el("p", "body-sm", t(onMac ? "update.readyMac" : "update.readyWindows")));
  }
  const row = el("div", "btn-row mt-sm");
  row.appendChild(action(offer));
  card.appendChild(row);
  return card;
}

/** The buttons on the Settings screen: check online, or take an update from a stick. */
export function checkNowButton(): HTMLElement {
  const row = el("div", "btn-row");
  const stick = button(t("update.fromStick"), "ghost", async () => {
    stick.disabled = true;
    try {
      const found = await api.updateFromStick();
      if (found) {
        status = found;
        setNotice("green", t("update.stickReady", { version: found.offer?.version ?? "" }));
      }
    } catch (err) {
      showError(err);
    } finally {
      stick.disabled = false;
    }
  });
  const control = button(t("update.checkNow"), "ghost", async () => {
    control.disabled = true;
    try {
      status = await api.updateCheck(true);
      if (!status.supported) setNotice("amber", t("update.unsupported"));
      else if (status.offer) setNotice("green", t("update.found", { version: status.offer.version }));
      else setNotice("green", t("update.current", { version: state.version }));
    } catch (err) {
      showError(err);
    } finally {
      control.disabled = false;
    }
  });
  row.append(control, stick);
  return row;
}
