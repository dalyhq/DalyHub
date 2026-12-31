// Собирает shared/icons.js: только те значки, что встречаются в макетах.
//   bun design/tools/icons.mjs
// Phosphor (MIT) — «ph», логотипы сервисов входа — «brand:имя» из Simple Icons (CC0).
import { readFileSync, writeFileSync } from "node:fs";
import { resolve, dirname } from "node:path";
import { fileURLToPath } from "node:url";

const root = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const modules = resolve(root, "../apps/web/node_modules/@iconify-json");
const set = (n) => JSON.parse(readFileSync(`${modules}/${n}/icons.json`, "utf8"));
const ph = set("ph"), si = set("simple-icons");
const files = ["fixtures/data.js", "shared/core.js", "directions/a/app.js", "directions/b/app.js", "directions/c/app.js"];
const names = new Set();
for (const f of files) {
  let src = "";
  try { src = readFileSync(`${root}/${f}`, "utf8"); } catch { continue; }
  // Имена бывают и в списках ([id, подпись, "stack"]), поэтому берём любую строку, похожую на имя значка
  for (const m of src.matchAll(/"((?:brand:)?[a-z][a-z0-9-]+)"/g)) if (m[1].startsWith("brand:") || ph.icons[m[1]]) names.add(m[1]);
  // А явный вызов ic("имя") обязан найтись, иначе это опечатка
  for (const m of src.matchAll(/\bic\("([a-z0-9:-]+)"/g)) names.add(m[1]);
}
const out = {};
let bad = 0;
const take = (key, lib, name, size) => {
  const real = lib.icons[name] ? name : lib.aliases?.[name]?.parent;
  if (!real) { console.log("нет значка", key); bad++; return; }
  out[key] = [lib.icons[real].width ?? lib.width ?? size, lib.icons[real].body];
};
for (const n of [...names].sort()) {
  if (n.startsWith("brand:")) take(n, si, n.slice(6), 24);
  else { take(n, ph, n, 256); if (ph.icons[n + "-fill"]) out[n + "/fill"] = [256, ph.icons[n + "-fill"].body]; }
}
writeFileSync(`${root}/shared/icons.js`, `// Собрано tools/icons.mjs — руками не править. Phosphor Icons (MIT), Simple Icons (CC0)\nwindow.DHI=${JSON.stringify(out)};\n`);
console.log(`значков: ${Object.keys(out).length}`);
process.exit(bad ? 1 : 0);
