import { annotateHandlers } from "./annotate.js";
import { dashboardsHandlers } from "./dashboards.js";
import { docsHandlers } from "./docs.js";
import { postersHandlers } from "./posters.js";
import { sheetsHandlers } from "./sheets.js";
import { slidesHandlers } from "./slides.js";
import type { MockHandlers } from "./types.js";

export const toolHandlers: MockHandlers = {
  ...annotateHandlers,
  ...dashboardsHandlers,
  ...docsHandlers,
  ...postersHandlers,
  ...sheetsHandlers,
  ...slidesHandlers,
};
