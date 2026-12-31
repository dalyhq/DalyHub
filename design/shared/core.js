// Общее поведение трёх направлений: состояние, действия, поиск, маршруты.
// Внешний вид здесь не описан — разметку и пластику каждое направление пишет само.
(function () {
  "use strict";
  const D = window.DH;
  const NB = "\u00a0";

  // ---------- Утилиты ----------
  const $ = (s, r = document) => r.querySelector(s);
  const $$ = (s, r = document) => [...r.querySelectorAll(s)];
  const esc = (v) => String(v ?? "").replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" })[c]);
  // Типографика: предлоги и короткие слова не остаются в конце строки, число не отрывается от единицы
  const t = (v) => esc(v)
    .replace(/(^|[\s(«])([а-яёА-ЯЁ]{1,2}) (?=\S)/g, `$1$2${NB}`).replace(/(^|[\s(«\u00a0])([а-яёА-ЯЁ]{1,2}) (?=\S)/g, `$1$2${NB}`)
    .replace(/ — /g, `${NB}— `).replace(/(\d) (?=[%А-Яа-яё\d])/g, `$1${NB}`);
  const plural = (n, f) => { const a = Math.abs(n) % 100, b = a % 10; return a > 10 && a < 20 ? f[2] : b > 1 && b < 5 ? f[1] : b === 1 ? f[0] : f[2]; };
  const by = (list, id) => list.find((x) => x.id === id);
  const phone = () => matchMedia("(max-width: 759px)").matches;
  const reduced = () => matchMedia("(prefers-reduced-motion: reduce)").matches;
  const mac = !/Windows|Linux|Android/.test(navigator.userAgent);
  const num = (n) => String(n).replace(".", ",");

  function ic(name, cls = "") {
    const fill = /\bfill\b/.test(cls) && DHI[name + "/fill"];
    const [w, body] = DHI[fill ? name + "/fill" : name] || [256, ""];
    return `<svg class="ic ${cls}" viewBox="0 0 ${w} ${w}" aria-hidden="true">${body}</svg>`;
  }
  // Знак Daly. Квадрат — «огонёк присутствия»: в приватной сессии он гаснет до контура
  const mark = (cls = "") => `<svg class="mark ${cls}" viewBox="18 19 62 62" aria-hidden="true"><path fill="currentColor" d="M20 21H33V79H20ZM43 21H49A29 29 0 0 1 49 79H43V66H49A16 16 0 0 0 49 34H43Z"/><rect class="mark__dot" x="39" y="43.5" width="13" height="13"/></svg>`;
  const GLYPH = {
    cinema: `<g fill="currentColor" stroke="currentColor" stroke-linecap="round" stroke-linejoin="round"><path d="M19 25V75" fill="none" stroke-width="10.5"/><path d="M35 31V69L66 50Z" stroke-width="8"/><circle cx="82" cy="50" r="7.5" stroke="none"/></g>`,
    wave: `<path d="M16 31C18.83 37.33 27.33 67.33 33 69C38.67 70.67 44.33 41 50 41C55.67 41 61.33 70.67 67 69C72.67 67.33 81.17 37.33 84 31" fill="none" stroke="currentColor" stroke-width="11.5" stroke-linecap="round" stroke-linejoin="round"/>`,
    photos: `<g fill="currentColor" stroke="currentColor" stroke-linecap="round" stroke-linejoin="round"><path d="M20 56V31A11 11 0 0 1 31 20H54" fill="none" stroke-width="11.5"/><path d="M34 76L55.5 41.5L77 76Z" stroke-width="8"/><circle cx="76.5" cy="25" r="7.5" stroke="none"/></g>`,
  };
  const glyph = (id, cls = "") => `<svg class="glyph ${cls}" viewBox="0 0 100 100" aria-hidden="true">${GLYPH[id] || ""}</svg>`;
  const face = (p, size = 40, cls = "") => `<img class="face ${cls}" src="${D.img(p.img, size * 3, size * 3)}" width="${size}" height="${size}" style="object-position:${p.pos || "50% 30%"}" alt="">`;

  // Перечисление через точку. При переносе строки точка не повисает ни в конце, ни в начале
  const dots = (...p) => `<span class="bits">${p.filter(Boolean).map((x) => `<span class="bit">${t(x)}</span>`).join("")}</span>`;
  // Устройство, с которого смотрят: ему страница приложений предлагает загрузку первой
  const here = () => by(D.platforms, phone() ? (/Android/.test(navigator.userAgent) && !/iPhone/.test(navigator.userAgent) ? "android" : "ios") : mac ? "mac" : "win");

  // ---------- Состояние ----------
  const store = (k, v) => { try { if (v === undefined) return localStorage.getItem("dh-" + k); localStorage.setItem("dh-" + k, v); } catch { return null; } };
  const S = {
    route: "home",
    focus: "saito",            // что в фокусе полки «Продолжить»
    light: "cinema",           // чей свет горит (направление В)
    private: false,
    asMember: false,           // «Глазами участника»: Управление исчезает
    room: null,                // комната, в которую вошли
    menu: false,
    theme: store("theme") || (matchMedia("(prefers-color-scheme: light)").matches ? "light" : "dark"),
    login: { step: "start", pass: "" },   // start | password | key
    tv: { digits: "", step: "enter" },    // enter | check | ok | bad
    search: { open: false, q: "", i: 0 },
    running: ["wave", "cinema"],          // открытые на Mac Studio приложения, первый — ведущий агент
    handoff: false,
    machine: "studio",
    switching: null,
    service: "cinema",                    // раскрытый сервис в «Управлении»
    update: null,                         // { id, step }
    auto: { cinema: true },
    grants: Object.fromEntries(D.people.map((p) => [p.id, { ...p.grants }])),
    dialog: null,                         // pair | invite
    pair: { tab: "code", step: "wait", left: 600, code: D.pairCode },
    slot: { ready: false },
    toast: null,
  };
  const isAdmin = () => D.me.admin && !S.asMember;
  const services = () => D.services;
  const svc = (id) => by(D.services, id);

  // ---------- Отрисовка: сравниваем с текущим деревом, чтобы переходы и фокус не сбрасывались ----------
  function morph(a, b) {
    if (a.nodeType !== b.nodeType || a.nodeName !== b.nodeName || (a.dataset?.key !== b.dataset?.key)) { a.replaceWith(b); return; }
    if (a.nodeType === 3) { if (a.data !== b.data) a.data = b.data; return; }
    if (a.nodeType !== 1) return;
    if (a.hasAttribute("data-still")) return; // холсты живут сами
    for (const { name } of [...a.attributes]) if (!b.hasAttribute(name)) a.removeAttribute(name);
    for (const { name, value } of [...b.attributes]) if (a.getAttribute(name) !== value) a.setAttribute(name, value);
    if (a.nodeName === "INPUT") { if (a.value !== b.value && b.hasAttribute("value")) a.value = b.value; return; }
    const kids = [...b.childNodes];
    kids.forEach((k, i) => { const cur = a.childNodes[i]; if (!cur) a.append(k); else morph(cur, k); });
    while (a.childNodes.length > kids.length) a.lastChild.remove();
  }
  let view = () => "";
  let after = () => {};
  function render() {
    const root = $("#root");
    const next = document.createElement("div");
    next.id = "root";
    next.innerHTML = view(S);
    morph(root, next);
    const h = document.documentElement;
    h.dataset.theme = S.theme;
    h.toggleAttribute("data-private", S.private);
    h.toggleAttribute("data-locked", !!(S.search.open || S.dialog));
    document.title = `${TITLES[S.route] || "Гостиная"} · DalyHub`;
    after(S);
  }
  const TITLES = { login: "Вход", tv: "Вход на телевизоре", home: "Гостиная", apps: "Приложения", services: "Сервисы", people: "Люди и доступ", agent: "Домашний агент", storage: "Диски и здоровье" };

  // ---------- Маршруты: #home, #services, а также состояния #search, #pair, #invite ----------
  const ADMIN = ["services", "people", "agent", "storage"];
  function go(route) { if (location.hash.slice(1) === route) apply(route); else location.hash = route; }
  function apply(route) {
    const prev = S.route;
    S.menu = false; S.dialog = null; S.search.open = false;
    if (route === "search") { S.search.open = true; if (!S.search.q) S.search.q = "сайто"; if (!TITLES[S.route]) S.route = "home"; }
    else if (route === "pair" || route === "invite") { S.route = route === "pair" ? "services" : "people"; openDialog(route); }
    else if (route === "private") { S.route = "home"; S.private = true; }
    else S.route = TITLES[route] ? route : "home";
    if (ADMIN.includes(S.route) && !isAdmin()) S.route = "home";
    render();
    if (prev !== S.route) scrollTo(0, 0);
    const tab = $("[data-tabs] [aria-current=page]"), box = tab?.parentElement; // узкая полоса вкладок: текущая видна целиком
    if (box && box.scrollWidth > box.clientWidth) box.scrollLeft = tab.offsetLeft - box.offsetLeft - 20;
    if (S.search.open) focusSearch();
    if (S.route === "tv") $("[data-tvinput]")?.focus({ preventScroll: true });
  }
  addEventListener("hashchange", () => apply(location.hash.slice(1)));

  // ---------- Сообщение внизу ----------
  let toastTimer;
  function toast(text, icon = "check") {
    S.toast = { text, icon }; render();
    clearTimeout(toastTimer); toastTimer = setTimeout(() => { S.toast = null; render(); }, 3200);
  }

  // ---------- Поиск ----------
  const norm = (s) => s.toLowerCase().replace(/ё/g, "е");
  function find(q = S.search.q) {
    const n = norm(q.trim());
    const cmds = D.commands.filter((c) => !c.admin || isAdmin()).map((c) => ({ ...c, type: "command" }));
    if (!n) return [
      { id: "recent", title: "Недавнее", items: ["saito", "kitchen", "north"].map((id) => by(D.library, id)) },
      { id: "cmd", title: "Действия", items: cmds.slice(0, 4) }];
    const hit = (x) => n.split(/\s+/).every((w) => norm(`${x.title} ${x.alt || ""} ${x.sub}`).includes(w));
    const lib = D.library.filter(hit);
    return [
      { id: "cinema", title: "DalyCinema", items: lib.filter((x) => x.service === "cinema").slice(0, 4) },
      { id: "wave", title: "DalyWave", items: lib.filter((x) => x.service === "wave").slice(0, 4) },
      { id: "cmd", title: "Действия", items: cmds.filter(hit) },
    ].filter((g) => g.items.length);
  }
  const flat = () => find().flatMap((g) => g.items);
  const chosen = () => flat()[S.search.i] || null;
  // Связка тайтла и саундтрека для выбранной строки — в обе стороны
  function linkOf(x) {
    const l = x && D.links[x.ost ? (x.ost === "ost-ash" ? "ash" : "saito") : x.film];
    return l ? { ...l, filmItem: by(D.library, l.film), ostItem: by(D.library, l.ost) } : null;
  }
  function focusSearch() { const i = $("[data-search]"); if (i) { i.focus({ preventScroll: true }); i.setSelectionRange(i.value.length, i.value.length); } }

  // ---------- Действия ----------
  let tvTimer, pairTimer, clock;
  const wait = (ms) => new Promise((r) => setTimeout(r, reduced() ? Math.min(ms, 60) : ms));

  function openDialog(id) {
    S.dialog = id;
    clearTimeout(pairTimer); clearInterval(clock);
    if (id === "pair") {
      Object.assign(S.pair, { step: "wait", left: 600 });
      clock = setInterval(() => {
        if (S.dialog !== "pair" || S.pair.step !== "wait") return;
        if (S.pair.left > 0) S.pair.left--;
        const el = $("[data-left]"); if (el) el.textContent = leftText();
      }, 1000);
    }
  }
  const leftText = () => `${Math.floor(S.pair.left / 60)}:${String(S.pair.left % 60).padStart(2, "0")}`;

  const A = {
    go,
    focus(id) { S.focus = id; const r = by(D.resume, id); if (r) S.light = r.service; render(); },
    light(id) { S.light = id; const r = D.resume.find((x) => x.service === id); if (r) S.focus = r.id; render(); },
    menu() { S.menu = !S.menu; render(); },
    private() {
      S.private = !S.private; S.menu = false;
      toast(S.private ? "Друзья больше не видят, что вы смотрите и слушаете" : "Друзья снова видят, что вы смотрите и слушаете", S.private ? "eye-slash" : "eye");
    },
    member() { S.asMember = !S.asMember; S.menu = false; if (ADMIN.includes(S.route) && !isAdmin()) go("home"); toast(S.asMember ? "Так Хаб видят друзья и семья" : "Управление снова на месте", "users"); },
    theme() { S.theme = S.theme === "dark" ? "light" : "dark"; store("theme", S.theme); render(); },
    logout() { S.menu = false; S.login.step = "start"; S.room = null; go("login"); },
    play(id) { const r = by(D.resume, id) || by(D.library, id); if (r) toast(`${svc(r.service).name}: «${r.title}»${r.at ? `, ${r.at}` : ""}`, "play"); },
    open(id) { const s = svc(id); toast(id === "photos" ? "DalyPhotos появится следующим. Место для него уже готово" : `Открываем ${s.name}. Входить заново не нужно`, "arrow-up-right"); },
    join(id) { const r = by(D.rooms, id); if (S.room === id) { S.room = null; toast(`Вы вышли из комнаты «${r.title}»`, "sign-out"); } else { S.room = id; toast(`Вы в комнате «${r.title}»`, "users"); } },
    get(arg) { const [p, s] = arg.split(":"); const x = by(D.platforms, p); toast(x[s][0] === "Скачать" ? `${svc(s).name} для ${x.name}: загрузка началась` : `${svc(s).name}: открываем ${x[s][0] === "App Store" ? "App Store" : "в браузере"}`, "download-simple"); },
    copy(text) { navigator.clipboard?.writeText(text).catch(() => {}); toast("Скопировано", "copy"); },

    // Вход
    login(step) { S.login.step = step; render(); if (step === "password") $("[data-pass]")?.focus(); },
    async key() { S.login.step = "key"; render(); await wait(1400); if (S.route === "login" && S.login.step === "key") { S.login.step = "start"; go("home"); } },
    enter() { S.login.step = "start"; go("home"); },

    // Телевизор: любой код подходит, 000000 показывает ошибку
    async tvcheck() {
      if (S.tv.digits.length < 6 || S.tv.step === "check") return;
      S.tv.step = "check"; render(); await wait(900);
      S.tv.step = S.tv.digits === "000000" ? "bad" : "ok"; render();
    },
    tvreset() { S.tv = { digits: "", step: "enter" }; render(); $("[data-tvinput]")?.focus(); },
    tvfill() { S.tv = { digits: D.tv.code, step: "enter" }; render(); A.tvcheck(); },

    // Поиск
    search() { S.search.open = !S.search.open; S.search.i = 0; S.menu = false; render(); if (S.search.open) focusSearch(); else if (location.hash === "#search") history.replaceState(null, "", "#" + S.route); },
    pick(i) { S.search.i = +i; render(); if (phone()) A.run(); },
    run() {
      const x = chosen(); if (!x) return;
      if (x.type !== "command") { if (phone() && linkOf(x) && S.search.sheet !== x.id) { S.search.sheet = x.id; render(); return; } S.search.sheet = null; A.close(); A.play(x.id); return; }
      A.close();
      ({ private: A.private, tv: () => go("tv"), apps: () => go("apps"), invite: () => go("invite"), pair: () => go("pair"), agent: () => go("agent") })[x.id]();
    },
    unsheet() { S.search.sheet = null; render(); },
    close() {
      S.search.open = false; S.search.sheet = null; S.dialog = null; S.menu = false; clearTimeout(pairTimer); clearInterval(clock);
      if (["#search", "#pair", "#invite"].includes(location.hash)) history.replaceState(null, "", "#" + S.route);
      render();
    },

    // Агент: приложение закрыли — роль за доли секунды берёт соседнее
    async quit(id) {
      if (S.handoff) return;
      const lead = S.running[0] === id;
      if (lead && S.running.length > 1) { S.handoff = true; render(); await wait(700); S.handoff = false; S.running = S.running.filter((x) => x !== id); toast(`Агент продолжил работу через ${svc(S.running[0]).name}`, "arrows-left-right"); return; }
      S.running = S.running.filter((x) => x !== id);
      toast(S.running.length ? "Агент этого не заметил: он работает в другом приложении" : "Агент остановлен: на компьютере не открыто ни одного приложения Daly", S.running.length ? "check" : "warning");
    },
    launch(id) { if (!S.running.includes(id)) S.running.push(id); toast(S.running.length > 1 ? "Второй агент не запускается: один уже работает" : `Агент снова на связи через ${svc(id).name}`); },
    async machine(id) {
      if (S.machine === id || S.switching || !by(D.machines, id).online) return;
      S.switching = id; render(); await wait(900);
      S.machine = id; S.switching = null; toast(`Домашний агент теперь — ${by(D.machines, id).name}`, "swap");
    },

    // Сервисы
    service(id) { S.service = S.service === id ? null : id; render(); },
    auto(id) { S.auto[id] = !S.auto[id]; render(); },
    async update(id) {
      if (S.update) return;
      for (let i = 0; i < 4; i++) { S.update = { id, step: i }; render(); await wait(850); }
      const s = svc(id); s.version = s.next; s.next = null; S.update = null; toast(`${s.name} ${s.version} установлен. Копия базы сохранена`);
    },
    restart(id) { toast(`${svc(id).name} перезапускается. Те, кто смотрит, заметят паузу в пару секунд`, "arrow-clockwise"); },
    backup(id) { toast(`Копия базы ${svc(id).name} готова: 214 МБ`, "database"); },
    pair() { go("pair"); },
    pairtab(tab) { S.pair.tab = tab; render(); },
    newcode() { const a = "23456789ABCDEFGHJKMNPQRSTVWXYZ", r = () => Array.from({ length: 4 }, () => a[Math.floor(Math.random() * a.length)]).join(""); Object.assign(S.pair, { code: `PAIR-${r()}-${r()}`, left: 600, step: "wait" }); render(); },
    // В макете сервер «отзывается» по кнопке; в настоящем Хабе это делает сам сервис
    async answer() { for (const s of ["found", "login", "friends", "bridge", "done"]) { if (S.dialog !== "pair") return; S.pair.step = s; render(); await wait(650); } },
    slot() { S.slot.ready = true; A.close(); toast("Готово. Хаб поставит DalyPhotos, когда он выйдет", "check"); },

    // Люди
    invite() { go("invite"); },
    grant(arg) {
      const [p, s] = arg.split(":"), order = ["none", "member", "admin"], g = S.grants[p];
      if (p === "mira") { toast("Доступ владельца дома не меняется", "lock-simple"); return; }
      const kid = p === "nika";
      g[s] = kid ? (g[s] === "none" ? "member" : "none") : order[(order.indexOf(g[s]) + 1) % 3];
      const who = by(D.people, p).name.split(" ")[0];
      toast(`${who} · ${svc(s).name}: ${({ none: "доступа нет", member: "участник", admin: "администратор" })[g[s]]}`, g[s] === "none" ? "lock-simple" : "check");
    },
  };

  // Прогресс «сопряжения»: какие шаги пройдены
  const PAIR_STEPS = [["found", "Сервер отозвался"], ["login", "Вход через Хаб настроен"], ["friends", "Общие друзья подключены"], ["bridge", "Полка «Продолжить» и поиск работают"]];
  const pairDone = (id) => { const o = ["wait", "found", "login", "friends", "bridge", "done"]; return o.indexOf(S.pair.step) >= o.indexOf(id); };
  const UPDATE_STEPS = ["Копия базы", "Загрузка", "Перезапуск", "Проверка"];

  // ---------- События ----------
  document.addEventListener("click", (e) => {
    const el = e.target.closest("[data-act]");
    if (S.menu && !e.target.closest("[data-menu]") && !(el && el.dataset.act === "menu")) { S.menu = false; if (!el) { render(); return; } }
    if (!el || el.disabled) return;
    if (el.dataset.self !== undefined && e.target !== el) return; // подложка окна: только сама подложка
    e.preventDefault();
    A[el.dataset.act]?.(el.dataset.arg, el);
  });
  document.addEventListener("submit", (e) => { e.preventDefault(); A[e.target.dataset.submit]?.(); });
  document.addEventListener("input", (e) => {
    if (e.target.matches("[data-search]")) { S.search.q = e.target.value; S.search.i = 0; S.search.sheet = null; render(); }
    if (e.target.matches("[data-tvinput]")) {
      S.tv.digits = e.target.value.replace(/\D/g, "").slice(0, 6); S.tv.step = "enter"; e.target.value = S.tv.digits; render();
      clearTimeout(tvTimer); if (S.tv.digits.length === 6) tvTimer = setTimeout(A.tvcheck, 250);
    }
  });
  document.addEventListener("focusin", (e) => { const el = e.target.closest?.("[data-focus]"); if (el && S.focus !== el.dataset.focus && el.matches(":focus-visible")) A.focus(el.dataset.focus); });
  addEventListener("keydown", (e) => {
    const typing = e.target.matches?.("input, textarea");
    if ((e.metaKey || e.ctrlKey) && e.code === "KeyK") { e.preventDefault(); A.search(); return; }
    if (S.search.open) {
      const n = flat().length;
      if (e.key === "ArrowDown" || e.key === "ArrowUp") { e.preventDefault(); if (n) { S.search.i = (S.search.i + (e.key === "ArrowDown" ? 1 : n - 1)) % n; render(); $("[data-hit][aria-selected=true]")?.scrollIntoView({ block: "nearest" }); } }
      else if (e.key === "Enter") { e.preventDefault(); A.run(); }
      else if (e.key === "Escape") { e.preventDefault(); A.close(); }
      return;
    }
    if (e.key === "Escape" && (S.dialog || S.menu)) { A.close(); return; }
    if (typing || S.dialog || S.route === "login") return;
    if (e.key === "/") { e.preventDefault(); A.search(); }
    keys(e);
  });
  let keys = () => {};

  function start(opts) { view = opts.view; after = opts.after || after; keys = opts.keys || keys; apply(location.hash.slice(1) || "home"); }

  window.DHCore = { D, S, A, $, $$, esc, t, plural, by, num, phone, reduced, mac, NB, dots, here, ic, mark, glyph, face, svc, services, isAdmin, find, flat, chosen, linkOf, leftText, pairDone, PAIR_STEPS, UPDATE_STEPS, TITLES, ADMIN, start, render, toast, go };
})();
