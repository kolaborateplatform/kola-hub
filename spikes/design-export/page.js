const FONT = "__FONT__";
const blocked = [];
document.addEventListener("securitypolicyviolation", (e) => blocked.push(e.violatedDirective));
const picture = (() => {
  const c = document.createElement("canvas");
  c.width = c.height = 8;
  const x = c.getContext("2d");
  x.fillStyle = "#ff0000";
  x.fillRect(0, 0, 8, 8);
  return c.toDataURL();
})();
const svg = (w, h, withFont) =>
  `<svg xmlns="http://www.w3.org/2000/svg" width="${w}" height="${h}" viewBox="0 0 1000 1414" preserveAspectRatio="none">` +
  (withFont ? `<style>@font-face{font-family:KhSpike;src:url(data:font/woff2;base64,${FONT}) format("woff2")}</style>` : "") +
  `<rect width="1000" height="1414" fill="#ffffff"/>` +
  `<text x="50" y="200" font-size="110" font-family="KhSpike, monospace">Open Day 2026</text>` +
  `<image href="${picture}" x="100" y="400" width="400" height="400"/></svg>`;
const address = (text) => "data:image/svg+xml;charset=utf-8," + encodeURIComponent(text);
const load = async (w, h, withFont) => {
  const img = new Image();
  img.src = address(svg(w, h, withFont));
  await img.decode();
  return img;
};
const draw = async (w, h, withFont) => {
  const img = await new Promise((resolve, reject) => {
    const i = new Image();
    i.onload = () => resolve(i);
    i.onerror = () => reject(new Error("svg failed to load"));
    i.src = address(svg(w, h, withFont));
  });
  const c = document.createElement("canvas");
  c.width = w;
  c.height = h;
  const x = c.getContext("2d");
  x.drawImage(img, 0, 0, w, h);
  return { c, x };
};
const ink = ({ x }) => {
  const d = x.getImageData(0, 0, 1000, 280).data;
  let count = 0, hash = 0;
  for (let i = 0; i < d.length; i += 4) if (d[i] < 128) { count++; hash = (hash * 31 + i) % 1000000007; }
  return { count, hash };
};
window.spike = {
  blocked,
  async fontApplied() {
    const first = ink(await draw(1000, 1414, true));
    const fallback = ink(await draw(1000, 1414, false));
    return { applied: first.count > 0 && first.hash !== fallback.hash, first: first.count, fallback: fallback.count };
  },
  async pictureDrawn() {
    const { x } = await draw(1000, 1414, true);
    const p = x.getImageData(300, 600, 1, 1).data;
    return p[0] > 200 && p[1] < 60;
  },
  async png(w, h) {
    const start = performance.now();
    const { c } = await draw(w, h, true);
    const blob = await new Promise((done) => c.toBlob(done, "image/png"));
    return { bytes: blob ? blob.size : 0, ms: Math.round(performance.now() - start) };
  },
  async sheets(count, w, h) {
    for (let i = 0; i < count; i++) {
      const sheet = document.createElement("div");
      sheet.className = "sheet";
      const img = await load(w * 4, h * 4, true);
      sheet.appendChild(img);
      document.body.appendChild(sheet);
    }
  },
};
