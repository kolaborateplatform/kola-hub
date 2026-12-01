// A script because `cp` does not exist in a Windows shell.
import {
  copyFileSync,
  mkdirSync,
  readdirSync,
  readFileSync,
  rmSync,
  writeFileSync,
} from "node:fs";
import { fileURLToPath } from "node:url";

process.chdir(fileURLToPath(new URL(".", import.meta.url)));

const isPreview = process.argv.includes("--preview");

for (const name of ["index.html", "theme.css", "styles.css"]) {
  copyFileSync(`src/${name}`, `dist/${name}`);
}

const toolStyles = ["clean", "sheets", "docs", "slides", "dashboards", "annotate", "posters", "help"];
mkdirSync("dist/styles", { recursive: true });
for (const tool of toolStyles) {
  copyFileSync(`src/styles/${tool}.css`, `dist/styles/${tool}.css`);
}

const fontSourceDir = "../node_modules/@fontsource/poppins";
const fontOutDir = "dist/fonts";
mkdirSync(fontOutDir, { recursive: true });

for (const fontFile of [
  "poppins-latin-400-normal.woff2",
  "poppins-latin-600-normal.woff2",
]) {
  copyFileSync(`${fontSourceDir}/files/${fontFile}`, `${fontOutDir}/${fontFile}`);
}
copyFileSync(`${fontSourceDir}/LICENSE`, `${fontOutDir}/LICENSE`);

// Embedded font bytes for offline PNG export in Posters (loaded lazily only when exporting).
const poppins400 = readFileSync(`${fontSourceDir}/files/poppins-latin-400-normal.woff2`).toString("base64");
const poppins600 = readFileSync(`${fontSourceDir}/files/poppins-latin-600-normal.woff2`).toString("base64");
mkdirSync("dist/screens/posters", { recursive: true });
writeFileSync(
  "dist/screens/posters/font-data.js",
  `export const POPPINS_400_WOFF2 = ${JSON.stringify(poppins400)};\nexport const POPPINS_600_WOFF2 = ${JSON.stringify(poppins600)};\n`,
);

const stringsDir = "../crates/kh-settings/strings";
if (isPreview) {
  const merged = {};
  for (const name of readdirSync(stringsDir).filter((file) => file.endsWith(".json"))) {
    Object.assign(merged, JSON.parse(readFileSync(`${stringsDir}/${name}`, "utf8")));
  }
  writeFileSync("dist/en.json", JSON.stringify(merged));
  mkdirSync("dist/charts", { recursive: true });
  copyFileSync("src/charts/demo.html", "dist/charts/demo.html");
} else {
  rmSync("dist/mock.js", { force: true });
  rmSync("dist/mock", { recursive: true, force: true });
  rmSync("dist/en.json", { force: true });
  rmSync("dist/charts/demo.html", { force: true });
  rmSync("dist/charts/demo.js", { force: true });
}
