// Фирменные файлы DalyHub из одного описания знака.
//   bun design/tools/brand.mjs
// Пишет SVG и PNG в design/brand/. PNG рисует установленный Google Chrome без окна.
import { mkdirSync, writeFileSync, rmSync, mkdtempSync } from "node:fs";
import { join, resolve, dirname } from "node:path";
import { fileURLToPath } from "node:url";
import { tmpdir } from "node:os";
import { execFileSync } from "node:child_process";

const BRAND = resolve(dirname(fileURLToPath(import.meta.url)), "../brand");
const CHROME = process.env.CHROME ?? "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome";
const C = { graphite: "#0D0D0C", paper: "#F3F1EA", light: "#F2F0E9", ink: "#121210", lime: "#C8F031" };

// Монограмма Daly: те же контуры, что у DalyCinema. Поле 100×100, центр знака — (49, 50)
const D = "M20 21H33V79H20ZM43 21H49A29 29 0 0 1 49 79H43V66H49A16 16 0 0 0 49 34H43Z";
const mark = (body, square) => `<path fill="${body}" d="${D}"/><rect x="39" y="43.5" width="13" height="13" fill="${square}"/>`;

// Суперэллипс — форма иконок iOS и macOS, как у DalyCinema и DalyWave
function squircle(x, y, size, n = 5, steps = 240) {
  const a = size / 2;
  let d = "";
  for (let i = 0; i <= steps; i++) {
    const t = (2 * Math.PI * i) / steps, c = Math.cos(t), s = Math.sin(t);
    d += (i ? "L" : "M") + (x + a + a * Math.sign(c) * Math.abs(c) ** (2 / n)).toFixed(1) + " " + (y + a + a * Math.sign(s) * Math.abs(s) ** (2 / n)).toFixed(1);
  }
  return d + "Z";
}
const markIn = (x, y, w, h, body, square, k = 0.84) =>
  `<g transform="translate(${x + w / 2} ${y + h / 2}) scale(${((Math.min(w, h) / 100) * k).toFixed(4)}) translate(-49 -50)">${mark(body, square)}</g>`;
const svg = (w, h, body) => `<svg xmlns="http://www.w3.org/2000/svg" width="${w}" height="${h}" viewBox="0 0 ${w} ${h}">${body}</svg>\n`;

const files = {
  // Для интерфейса: буква берёт цвет текста, квадрат — переменную --mark (по умолчанию лайм)
  "glyph.svg": svg(100, 100, mark("currentColor", C.lime)),
  "glyph-mono.svg": svg(100, 100, mark("currentColor", "currentColor")),
};
const renders = [];

for (const [suffix, field, body, square] of [["", C.graphite, C.light, C.lime], ["-light", C.paper, C.ink, C.lime], ["-lime", C.lime, C.graphite, C.graphite]]) {
  files[`icon-square${suffix}.svg`] = svg(1024, 1024, `<rect width="1024" height="1024" fill="${field}"/>${markIn(0, 0, 1024, 1024, body, square)}`);
  files[`icon-rounded${suffix}.svg`] = svg(1024, 1024, `<path d="${squircle(0, 0, 1024)}" fill="${field}"/>${markIn(0, 0, 1024, 1024, body, square)}`);
  files[`icon-macos${suffix}.svg`] = svg(1024, 1024, `<defs><filter id="s" x="-20%" y="-20%" width="140%" height="140%"><feDropShadow dx="0" dy="12" stdDeviation="14" flood-color="#000" flood-opacity=".32"/></filter></defs>
    <path d="${squircle(100, 100, 824)}" fill="${field}" filter="url(#s)"/>${markIn(100, 100, 824, 824, body, square)}`);
  files[`icon-tvos${suffix}.svg`] = svg(1280, 768, `<rect width="1280" height="768" fill="${field}"/>${markIn(0, 0, 1280, 768, body, square, 0.72)}`);
  renders.push(
    [`icon-square${suffix}.svg`, 1024, 1024, `icon-1024${suffix}.png`],
    [`icon-rounded${suffix}.svg`, 512, 512, `icon-rounded-512${suffix}.png`],
    [`icon-macos${suffix}.svg`, 1024, 1024, `icon-macos-1024${suffix}.png`],
    [`icon-tvos${suffix}.svg`, 1280, 768, `icon-tvos-1280${suffix}.png`],
  );
}
// Слоты каталога Xcode: фон даёт система. В монохромной версии квадрат тише, чтобы знак не слипся
files["icon-ios-dark.svg"] = svg(1024, 1024, markIn(0, 0, 1024, 1024, C.light, C.lime));
files["icon-ios-tinted.svg"] = svg(1024, 1024, `<g transform="translate(512 512) scale(8.6) translate(-49 -50)"><path fill="#fff" d="${D}"/><rect x="39" y="43.5" width="13" height="13" fill="#fff" fill-opacity=".62"/></g>`);
files["layers/background.svg"] = svg(1024, 1024, `<rect width="1024" height="1024" fill="${C.graphite}"/>`);
files["layers/letter.svg"] = svg(1024, 1024, `<g transform="translate(512 512) scale(8.6) translate(-49 -50)"><path fill="${C.light}" d="${D}"/></g>`);
files["layers/square.svg"] = svg(1024, 1024, `<g transform="translate(512 512) scale(8.6) translate(-49 -50)"><rect x="39" y="43.5" width="13" height="13" fill="${C.lime}"/></g>`);
// Место будущего DalyPhotos: объектив. Временный знак, свой появится вместе с сервисом
files["services/photos.svg"] = svg(1024, 1024, `<path d="${squircle(0, 0, 1024)}" fill="#0E2B27"/><g fill="none" stroke="#2DD4BF"><circle cx="512" cy="512" r="226" stroke-width="76"/></g><circle cx="512" cy="512" r="84" fill="#2DD4BF"/>`);
renders.push(
  ["icon-ios-dark.svg", 1024, 1024, "icon-ios-dark-1024.png"],
  ["icon-ios-tinted.svg", 1024, 1024, "icon-ios-tinted-1024.png"],
  ["icon-square.svg", 180, 180, "apple-touch-icon.png"],
  ["icon-rounded.svg", 32, 32, "favicon-32.png"],
);
files["favicon.svg"] = files["icon-rounded.svg"];

for (const dir of ["layers", "services"]) mkdirSync(join(BRAND, dir), { recursive: true });
for (const [name, content] of Object.entries(files)) writeFileSync(join(BRAND, name), content);

const tmp = mkdtempSync(join(tmpdir(), "dalyhub-brand-"));
try {
  for (const [src, w, h, out] of renders) {
    const body = files[src].replace(/width="\d+" height="\d+"/, `width="${w}" height="${h}"`);
    const page = join(tmp, "page.html");
    writeFileSync(page, `<!doctype html><html><body style="margin:0;background:transparent">${body}</body></html>`);
    execFileSync(CHROME, ["--headless=new", "--disable-gpu", "--hide-scrollbars", "--force-device-scale-factor=1",
      "--default-background-color=00000000", `--window-size=${w},${h}`, `--screenshot=${join(BRAND, out)}`, `file://${page}`], { stdio: "ignore" });
    console.log(out);
  }
} finally {
  rmSync(tmp, { recursive: true, force: true });
}
