// Проверка макетов вживую: bun design/tools/check.mjs   (сервер на 4300 уже запущен: make design)
// Ошибки консоли, вылет за ширину экрана, цели меньше 44 точек на телефоне и главные сценарии во всех направлениях.
import { createRequire } from "node:module";
import { fileURLToPath } from "node:url";
const { chromium } = createRequire(fileURLToPath(new URL("../../../../DalyWave/package.json", import.meta.url)))("playwright-core");
const ROUTES = ["login", "tv", "home", "apps", "services", "people", "agent", "storage", "pair", "invite", "search"];
const SIZES = { phone: [390, 844], small: [360, 640], tablet: [820, 1180], desktop: [1440, 900], wide: [1920, 1080] };
const browser = await chromium.launch({ channel: "chrome", headless: true });
const bad = [];
async function page(d, w, h) {
  const p = await browser.newPage({ viewport: { width: w, height: h }, hasTouch: w < 760, reducedMotion: "reduce" });
  p.on("console", (m) => m.type() === "error" && bad.push(`${d} ${w}: консоль: ${m.text()}`));
  p.on("pageerror", (e) => bad.push(`${d} ${w}: ${e.message}`));
  return p;
}
const url = (d, r) => `http://localhost:4300/directions/${d}/#${r}`;
async function layout(d, size) {
  const [w, h] = SIZES[size], p = await page(d, w, h);
  for (const r of ROUTES) {
    await p.goto("about:blank"); await p.goto(url(d, r), { waitUntil: "domcontentloaded" }); await p.waitForSelector("#root > *"); await p.waitForTimeout(120);
    const res = await p.evaluate((touch) => {
      const over = document.documentElement.scrollWidth - innerWidth, small = [];
      if (touch) for (const b of document.querySelectorAll("button, input, a")) {
        const q = b.getBoundingClientRect(); if (!q.width || getComputedStyle(b).visibility === "hidden") continue;
        const a = getComputedStyle(b, "::after"), extra = a.position === "absolute" && a.content !== "none" ? -2 * (parseFloat(a.top) || 0) : 0;
        const label = b.closest("label"); const hh = Math.max(q.height + Math.max(0, extra), label ? label.getBoundingClientRect().height : 0);
        if (hh < 43.5 || q.width < 43.5) small.push(`${(b.getAttribute("aria-label") || b.textContent).trim().slice(0, 24)} ${Math.round(q.width)}×${Math.round(hh)}`);
      }
      return { over, small: [...new Set(small)] };
    }, w < 760);
    if (res.over > 0) bad.push(`${d} ${size} #${r}: шире экрана на ${res.over}`);
    if (res.small.length) bad.push(`${d} ${size} #${r}: мелкие цели: ${res.small.join("; ")}`);
  }
  await p.close();
}
async function flow(d) {
  const p = await page(d, 1440, 900), S = () => p.evaluate(() => JSON.parse(JSON.stringify(DHCore.S)));
  const ok = (name, v) => v || bad.push(`${d}: сценарий: ${name}`);
  const open = async (r) => { await p.goto("about:blank"); await p.goto(url(d, r)); await p.waitForSelector("#root > *"); };
  await open("login"); await p.click('[data-act="login"][data-arg="password"]'); await p.fill("[data-pass]", "x"); await p.keyboard.press("Enter"); await p.waitForTimeout(900); ok("вход по паролю", (await S()).route === "home");
  await open("tv"); await p.locator("[data-tvinput]").focus(); await p.keyboard.type("482913", { delay: 25 }); await p.waitForTimeout(1600); ok("код телевизора", (await S()).tv.step === "ok");
  await open("home"); await p.keyboard.press("ControlOrMeta+k"); await p.waitForSelector("[data-search]"); await p.fill("[data-search]", "сайто"); await p.keyboard.press("ArrowDown"); ok("поиск и стрелки", (await S()).search.i === 1); await p.keyboard.press("Escape"); ok("Esc закрывает поиск", !(await S()).search.open);
  await p.locator('[data-act="join"]').first().click(); ok("вход в комнату", !!(await S()).room);
  await p.locator('main [data-act="private"]').first().click(); ok("приватная сессия", await p.evaluate(() => document.documentElement.hasAttribute("data-private")));
  await open("apps"); await p.click('[data-act="quit"][data-arg="wave"]'); await p.waitForTimeout(2600); const run = (await S()).running; ok(`агент переходит к соседу (${run})`, run[0] === "cinema");
  await open("pair"); await p.click('[data-act="answer"]'); await p.waitForTimeout(4200); ok("сопряжение", (await S()).pair.step === "done");
  await open("people"); const g = (await S()).grants; await p.locator('[data-act="grant"]').nth(5).click(); ok("смена доступа", JSON.stringify(g) !== JSON.stringify((await S()).grants));
  await open("agent"); await p.locator('[data-act="machine"]').nth(1).click(); await p.waitForTimeout(1800); ok("смена компьютера", (await S()).machine !== "studio");
  if (d === "d") {
    await open("home"); await p.click('[data-act="only"][data-arg="cinema"]'); ok("«Кино» оставляет только кино", await p.evaluate(() => [...document.querySelectorAll(".card")].every((c) => ["saito", "ash", "north"].includes(c.dataset.focus)) && document.querySelectorAll(".room").length === 1));
    await p.click('.rail [data-act="go"][data-arg="apps"]'); await p.waitForTimeout(150); ok("раздел слева", (await S()).route === "apps"); await p.click('[data-act="only"][data-arg="wave"]'); await p.waitForTimeout(150); const s = await S(); ok("сервис сверху возвращает в гостиную", s.route === "home" && s.focus === "wave");
  }
  if (d === "b") { await open("home"); await p.keyboard.press("j"); ok("j выбирает следующее", (await S()).focus === "wave"); await p.keyboard.press("2"); await p.waitForTimeout(150); ok("2 открывает приложения", (await S()).route === "apps"); const th = (await S()).theme; await p.keyboard.press("t"); ok("t меняет тему", (await S()).theme !== th); }
  await p.close();
}
await Promise.all(["a", "b", "c", "d"].flatMap((d) => [flow(d), (async () => { for (const s of Object.keys(SIZES)) await layout(d, s); })()]));
await browser.close();
console.log(bad.length ? [...new Set(bad)].join("\n") : "всё в порядке");
process.exit(bad.length ? 1 : 0);
