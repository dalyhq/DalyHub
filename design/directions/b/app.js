// DalyHub — направление Б «Пульт». Сетка на линиях в 1px, списки вместо каруселей, всё достаётся с клавиатуры.
(() => {
  "use strict";
  const { D, S, A, t, esc, plural, by, num, mac, phone, ic, mark, glyph, face, svc, isAdmin, find, chosen, linkOf, leftText, pairDone, dots, here: hereNow, PAIR_STEPS, UPDATE_STEPS, ADMIN } = DHCore;
  const act = (a, arg) => `data-act="${a}"${arg !== undefined ? ` data-arg="${esc(arg)}"` : ""}`;
  const key = (k) => `<kbd>${k}</kbd>`;
  const nn = (i) => String(i + 1).padStart(2, "0");
  const sw = (on, a, label, arg) => `<button class="switch" role="switch" aria-checked="${on}" aria-label="${esc(label)}" ${act(a, arg)}><i></i></button>`;
  const appIcon = (id, size = 32) => `<img class="appicon" src="../../brand/services/${id}.svg" width="${size}" height="${size}" alt="">`;
  const g = (id) => `<span class="g g--${id}">${glyph(id)}</span>`;

  // ---------- Каркас ----------
  const TABS = [["home", "Гостиная", "house"], ["apps", "Приложения", "devices"], ["services", "Управление", "sliders-horizontal"]];
  const tabOn = (id) => (id === "services" ? ADMIN.includes(S.route) : S.route === id);
  const tabs = () => TABS.filter(([id]) => id !== "services" || isAdmin());
  function chrome(body, hints = []) {
    const list = [...hints, ["/", "поиск"], ["P", S.private ? "показаться друзьям" : "приватная сессия"], ["T", "тема"]];
    return `<header class="top">
        <button class="brand" ${act("go", "home")} aria-label="Гостиная">${mark()}<span>DalyHub</span></button>
        <nav class="tabs" aria-label="Разделы">${tabs().map(([id, n], i) => `<button ${act("go", id)} aria-current="${tabOn(id) ? "page" : "false"}"><i>${i + 1}</i>${n}</button>`).join("")}</nav>
        <span class="top__gap"></span>
        <button class="cell find-open" ${act("search")} aria-label="Поиск">${ic("magnifying-glass")}<span>Найти</span>${key(mac ? "⌘K" : "Ctrl K")}</button>
        <button class="cell icon" ${act("theme")} aria-label="${S.theme === "dark" ? "Светлая тема" : "Тёмная тема"}">${ic(S.theme === "dark" ? "sun" : "moon")}</button>
        <button class="cell me" ${act("menu")} aria-label="Профиль" aria-expanded="${S.menu}">${face(D.me, 28)}${S.private ? ic("eye-slash") : ""}</button>
        ${S.menu ? menu() : ""}
      </header>
      ${body}
      <footer class="keys" data-bar aria-hidden="true">${list.map(([k, n]) => `<span>${key(k)}${n}</span>`).join("")}</footer>
      <nav class="bar" data-bar aria-label="Разделы">${[tabs()[0], ["search", "Поиск", "magnifying-glass"], ...tabs().slice(1)].map(([id, n]) => {
        const i = { home: ic("house"), search: ic("magnifying-glass"), apps: ic("devices"), services: ic("sliders-horizontal") }[id];
        return `<button ${id === "search" ? act("search") : act("go", id)} aria-current="${id !== "search" && tabOn(id) ? "page" : "false"}">${i}<span>${n}</span></button>`; }).join("")}</nav>
      ${S.search.open ? search() : ""}${S.dialog ? dialog() : ""}${toast()}`;
  }
  const toast = () => `<div class="toast" role="status" data-on="${!!S.toast}">${S.toast ? `<span>${t(S.toast.text)}</span>` : ""}</div>`;
  const menu = () => `<div class="menu" data-menu data-key="menu"><div class="menu__me"><b>${esc(D.me.name)}</b><span>${esc(D.me.handle)}</span></div>
      <button ${act("private")}><span>Приватная сессия</span><i class="switch" aria-checked="${S.private}"><i></i></i></button>
      <button ${act("go", "tv")}><span>Войти на телевизоре</span>${ic("television-simple")}</button>
      <button ${act("member")}><span>${S.asMember ? "Вернуться к управлению" : "Глазами участника"}</span>${ic("users")}</button>
      <button ${act("logout")}><span>Выйти</span>${ic("sign-out")}</button></div>`;

  // ---------- Гостиная ----------
  function home() {
    const r = by(D.resume, S.focus) || D.resume[0];
    const second = r.ost ? ["play", r.ost, "Саундтрек"] : r.film ? ["play", r.film, "К сериалу"] : null;
    return `<main class="home">
      <section class="now" aria-label="Продолжить">
        <div class="now__pic" data-key="p-${r.id}"><img src="${D.img(r.img, 1600, 900)}" style="object-position:${r.pos}" alt=""></div>
        <div class="now__txt">
          <h1>${t(r.title)}</h1>
          <p class="now__line">${dots(r.line, r.sub)}</p>
          <p class="now__about">${t(r.text)}</p>
        </div>
        <div class="now__go"><button class="btn btn--main" ${act("play", r.id)}>${ic("play", "fill")}<span>${r.service === "wave" ? "Слушать" : "Продолжить"}</span>${key("⏎")}</button>${second ? `<button class="btn" ${act(second[0], second[1])}><span>${second[2]}</span>${key("S")}</button>` : ""}</div>
      </section>
      <section class="list">
        <h2>Продолжить</h2>
        <ol>${D.resume.map((x, i) => `<li><button class="row" data-focus="${x.id}" aria-pressed="${x === r}" ${act(x === r ? "play" : "focus", x.id)}>
          <i class="n">${nn(i)}</i>${g(x.service)}<span class="row__t"><b class="cut">${t(x.title)}</b><span class="cut">${t(x.line)}</span></span><em class="mono">${x.left ? t(x.left) : "сейчас"}</em>
          ${x.progress ? `<i class="track track--${x.service}" style="--p:${x.progress}"></i>` : ""}</button></li>`).join("")}</ol>
      </section>
      <section class="rooms"><h2>Сейчас вместе</h2><div class="rooms__in">${D.rooms.map((x) => { const on = S.room === x.id, who = [...x.people.map((p) => by(D.friends, p)), ...(on ? [D.me] : [])];
        return `<article class="room" data-on="${on}"><img src="${D.img(x.img, 900, 500)}" style="object-position:${x.pos}" alt="">
          <div class="room__t"><h3>${t(x.title)}</h3><p>${t(on ? "Вы здесь" : `${x.service === "cinema" ? "Смотрят" : "Слушают"} ${who.map((p) => p.first).join(" и ")}`)}</p><p>${t(x.state)}</p></div>
          <button class="btn" ${act("join", x.id)}><span>${on ? "Выйти" : x.service === "cinema" ? "Смотреть вместе" : "Слушать вместе"}</span>${ic(on ? "sign-out" : "arrow-right")}</button></article>`; }).join("")}</div></section>
      <section class="pals"><div class="pals__h"><h2>Друзья</h2><label><span>${S.private ? "Вас не видно" : "Приватная сессия"}</span>${sw(S.private, "private", "Приватная сессия")}</label></div>
        <ul>${D.friends.map((f) => `<li data-off="${!f.activity}">${face(f, 32)}<b>${esc(f.first)}</b><span>${t(f.activity ? f.activity.text : f.seen)}</span>${f.activity ? g(f.activity.service) : ""}</li>`).join("")}</ul></section>
      <section class="svcs"><h2>Дома</h2><div class="svcs__in">${D.services.map((s) => `<button ${act("open", s.id)} class="s s--${s.id}">${g(s.id)}<b>${s.name}</b><span>${t(s.fresh)}</span>${ic(s.mode === "slot" ? "plus" : "arrow-up-right")}</button>`).join("")}</div></section>
    </main>`;
  }

  // ---------- Вход ----------
  function login() {
    const L = S.login;
    return `<main class="login"><div class="login__sign" aria-hidden="true"><i></i><i></i><i></i><i></i>${mark()}</div>
      <div class="login__box"><div class="login__h"><h1>${t(D.home.name)}</h1><p>${t("Один вход для кино, музыки и всего, что есть дома")}</p></div>
        ${L.step === "password" ? `<form data-submit="enter" data-key="pw"><label class="lab"><span>Почта или ник</span><input type="text" autocomplete="username" value="mira"></label><label class="lab"><span>Пароль</span><input type="password" autocomplete="current-password" data-pass></label>
            <button class="btn btn--main btn--row"><span>Войти</span>${key("⏎")}</button></form><button class="btn btn--row" ${act("login", "start")}><span>Другие способы</span>${ic("arrow-left")}</button>`
        : `<button class="btn btn--main btn--row" ${act("key")} ${L.step === "key" ? "disabled" : ""}><span>${L.step === "key" ? "Приложите палец…" : "Войти ключом доступа"}</span>${ic("fingerprint")}</button>
          <button class="btn btn--row" ${act("login", "password")}><span>По паролю</span>${ic("password")}</button>
          <div class="prov">${[["Google", ic("brand:google")], ["Apple", ic("brand:apple")], ["Discord", ic("brand:discord")], ["Telegram", ic("brand:telegram")], ["Twitch", ic("brand:twitch")]].map(([n, i]) => `<button ${act("enter")} aria-label="Войти через ${n}">${i}</button>`).join("")}</div>
          <button class="btn btn--row" ${act("go", "tv")}><span>Код с телевизора</span>${ic("television-simple")}</button>`}
        <div class="login__f"><span class="mono">${D.home.host}</span><button ${act("theme")} aria-label="Сменить тему">${ic(S.theme === "dark" ? "sun" : "moon")}</button></div></div></main>${toast()}`;
  }

  // ---------- Код с телевизора ----------
  function tv() {
    const { digits, step } = S.tv, ok = step === "ok";
    return chrome(`<main class="tvp"><section class="tvp__form">${ok ? `<h1>Телевизор вошёл</h1><p class="lead">${t(`${D.tv.device}, ${D.tv.model}. Во всех сервисах дома сразу.`)}</p>`
        : `<h1>Код с телевизора</h1><p class="lead">${t("Шесть цифр с экрана. Телевизор войдёт сразу и в кино, и в музыку.")}</p>`}
      ${ok ? "" : `<label class="code" data-step="${step}"><input data-tvinput inputmode="numeric" autocomplete="one-time-code" maxlength="6" aria-label="Код из шести цифр" value="${digits}">${[0, 1, 2, 3, 4, 5].map((i) => `<span data-cur="${step === "enter" && i === digits.length}">${digits[i] || ""}</span>`).join("")}</label>
        <p class="hint" data-bad="${step === "bad"}">${step === "bad" ? "Код не подошёл или устарел. На телевизоре уже показан новый" : step === "check" ? "Проверяем…" : "Код живёт 10 минут"}</p>`}
      ${ok ? `<div class="btns"><button class="btn btn--main" ${act("go", "home")}>Готово</button><button class="btn" ${act("tvreset")}>Ещё один телевизор</button></div>` : `<div class="btns"><button class="btn" ${act("tvfill")}>Подставить код из макета</button></div>`}</section>
      <section class="tvp__set" aria-hidden="true"><div class="set">${ok ? `<img src="${D.img(220, 960, 540)}" alt=""><b class="set__hi">${t(`Добрый вечер, ${D.me.first}`)}</b>` : `${mark()}<b class="set__code">${D.tv.code.slice(0, 3)} ${D.tv.code.slice(3)}</b><span>${D.home.host}/tv</span>`}</div></section>
      <ul class="tvp__svc">${D.services.map((s) => { const soon = s.mode === "slot"; return `<li data-on="${ok && !soon}">${g(s.id)}<b>${s.name}</b><span>${soon ? "когда появится" : ok ? "вошёл" : "войдёт сразу"}</span></li>`; }).join("")}</ul></main>`);
  }

  // ---------- Приложения ----------
  function apps() {
    const here = hereNow(), lead = S.running[0], m = by(D.machines, S.machine);
    const get = (p, s) => p[s] ? `<button class="btn" ${act("get", `${p.id}:${s}`)}><span>${p[s][0]}</span>${ic(p[s][0] === "Скачать" ? "download-simple" : "arrow-up-right")}</button>` : `<span class="none">пока нет</span>`;
    return chrome(`<main class="apps"><div class="head"><h1>Приложения</h1></div>
      <section class="get">${["cinema", "wave"].map((s) => `<article>${appIcon(s, 56)}<div><b>${svc(s).name}</b><span>${dots(`для ${{ mac: "Mac", ios: "iPhone", android: "Android" }[here.id] || "Windows"}`, here[s][1], here[s][2])}</span></div><button class="btn ${s === "cinema" ? "btn--main" : ""}" ${act("get", `${here.id}:${s}`)}><span>${here[s][0]}</span>${ic(here[s][0] === "Скачать" ? "download-simple" : "arrow-up-right")}</button></article>`).join("")}</section>
      <section class="agent"><div class="agent__t"><h2>Домашний агент</h2><p>${t("Помогает сервисам ходить в интернет через ваш домашний компьютер. Отдельной программы нет: он внутри приложений, и работает всегда только один.")}</p></div>
        <div class="agent__m"><i class="lamp" data-on="${!!lead}"></i><b>${esc(m.name)}</b><span>${t(!lead ? "Агент спит. Откройте любое приложение Daly, и он проснётся" : S.handoff ? "Передаём работу соседнему приложению…" : "На связи")}</span></div>
        ${["wave", "cinema"].map((id) => { const on = S.running.includes(id), isLead = lead === id;
          return `<div class="agent__a" data-lead="${isLead}" data-off="${!on}">${appIcon(id, 40)}<div><b>${svc(id).name}</b><span>${!on ? "Закрыто" : isLead ? (S.handoff ? "Закрывается" : "Держит агента") : S.handoff ? "Подхватывает" : "Открыто, ждёт"}</span></div><button class="btn" ${act(on ? "quit" : "launch", id)}>${on ? "Закрыть" : "Открыть"}</button></div>`; }).join("")}</section>
      <section class="tbl plats"><div class="tr th"><span>Другие устройства</span><span>DalyCinema</span><span>DalyWave</span></div>${D.platforms.filter((p) => p !== here).map((p) => `<div class="tr"><div class="plat">${ic(p.icon)}<b>${p.name}</b><span>${t(p.need)}</span></div><div data-l="DalyCinema">${get(p, "cinema")}</div><div data-l="DalyWave">${get(p, "wave")}</div></div>`).join("")}</section>
      <button class="btn btn--row tvlink" ${act("go", "tv")}><span>${t("Поставили на телевизор? Введите код с его экрана")}</span>${ic("arrow-right")}</button></main>`);
  }

  // ---------- Управление ----------
  const SECT = [["services", "Сервисы"], ["people", "Люди и доступ"], ["agent", "Домашний агент"], ["storage", "Диски и здоровье"]];
  const admin = (title, body, action = "") => chrome(`<main class="admin"><nav class="sub" data-tabs aria-label="Управление">${SECT.map(([id, n]) => `<button ${act("go", id)} aria-current="${S.route === id ? "page" : "false"}">${n}${id === "storage" ? `<i class="warn"></i>` : ""}</button>`).join("")}</nav>
      <div class="head"><h1>${title}</h1>${action}</div>${body}</main>`, [["← →", "раздел"]]);
  const fact = (k, v) => `<div><dt>${k}</dt><dd>${v}</dd></div>`;
  function services() {
    const one = (s) => {
      const open = S.service === s.id, up = S.update?.id === s.id, slot = s.mode === "slot";
      const status = slot ? (S.slot.ready ? "ждёт выхода" : "скоро") : s.next ? "есть обновление" : "работает";
      return `<article class="svc" data-open="${open}"><button class="tr" ${act("service", s.id)} aria-expanded="${open}"><span class="nm">${appIcon(s.id, 32)}<b>${s.name}</b></span><span class="pl">${t(s.place)}</span><span class="mono ver">${s.version || ""}</span><span class="st" data-s="${slot ? "soon" : s.next ? "new" : "ok"}">${status}</span>${ic(open ? "minus" : "plus")}</button>
        ${!open ? "" : `<div class="svc__in">${s.mode === "managed" ? `
          ${s.next || up ? `<div class="do do--up"><div><b>${t(`Версия ${s.next}`)}</b><span>${up ? `${UPDATE_STEPS[S.update.step]}…` : t(s.nextNote)}</span></div>${up ? `<i class="steps">${UPDATE_STEPS.map((_, i) => `<i data-on="${i <= S.update.step}"></i>`).join("")}</i>` : `<button class="btn btn--main" ${act("update", s.id)}>Обновить</button>`}</div>` : ""}
          <div class="do"><div><b>Обновлять автоматически</b><span>${t("Ночью, сначала копия базы")}</span></div>${sw(S.auto[s.id], "auto", "Обновлять автоматически", s.id)}</div>
          <div class="do"><div><b>Копия базы</b><span>${t(s.backup)}</span></div><button class="btn" ${act("backup", s.id)}>Сделать сейчас</button></div>
          <div class="do"><div><b>Контейнеры Docker</b><span>${t(s.parts)}</span></div><button class="btn" ${act("restart", s.id)}>Перезапустить</button></div>`
        : s.mode === "paired" ? `<div class="do"><div><b>${t(s.parts)}</b><span>${t("Вход, друзья, полка «Продолжить» и поиск идут через Хаб")}</span></div><button class="btn" ${act("pair")}>Новый код</button></div>
          <div class="do"><div><b>Обновления и копии</b><span>${t("Этим занимается сам сервер в кладовке")}</span></div></div>`
        : `<div class="do"><div><b>Место для семейных фото</b><span>${t("Выберите папку и адрес заранее, и сервис установится сам в день выхода")}</span></div><button class="btn" ${act("pair")}>Подготовить</button></div>`}
          ${slot ? "" : `<dl class="facts">${fact("Адрес", s.host)}${fact("Без перерыва", t(s.uptime))}${fact("Процессор", t(s.cpu))}${fact("Память", t(s.mem))}</dl>`}</div>`}</article>`; };
    const o = D.outside[0];
    return admin("Сервисы", `<section class="tbl svct"><div class="tr th"><span>Название</span><span>Где работает</span><span>Версия</span><span>Состояние</span><span></span></div>${D.services.map(one).join("")}
      <article class="svc"><div class="tr"><span class="nm"><span class="globe">${ic("globe-simple")}</span><b>${o.name}</b></span><span class="pl">${t(o.place)}</span><span class="ver"></span><span class="st" data-s="ok">работает</span></div></article></section>`,
      `<button class="btn" ${act("pair")}>${ic("plus")}<span>Подключить</span></button>`);
  }
  const ROLE = { none: "нет", member: "да", admin: "админ" };
  const people = () => admin("Люди и доступ", `<section class="tbl mx"><div class="tr th"><span>Кто</span>${D.services.map((s) => `<span>${g(s.id)}${s.name.replace("Daly", "")}</span>`).join("")}</div>${D.people.map((p) => `<div class="tr"><div class="who">${face(p, 40)}<div><b class="cut">${esc(p.name)}</b><span class="cut">${t(p.role)}</span></div></div>
        ${D.services.map((s) => { const v = S.grants[p.id][s.id]; return `<button class="gr" data-g="${v}" ${act("grant", `${p.id}:${s.id}`)} aria-label="${esc(p.name)}, ${s.name}: ${ROLE[v]}"><i></i>${ROLE[v]}</button>`; }).join("")}</div>`).join("")}</section>
      <p class="foot">${t("Нажмите на ячейку, чтобы сменить доступ. Он действует сразу, входить заново не нужно.")}</p>`, `<button class="btn btn--main" ${act("invite")}>${ic("user-plus")}<span>Пригласить</span></button>`);
  function agent() {
    const m = by(D.machines, S.machine), lead = S.machine === "studio" ? S.running[0] : "cinema";
    return admin("Домашний агент", `<p class="lead pad">${t("Работает только один компьютер, остальные ждут. Выберите тот, что обычно включён.")}</p>
      <section class="tbl macs" role="radiogroup" aria-label="Активный компьютер">${D.machines.map((x) => { const on = S.machine === x.id;
        return `<button class="tr" role="radio" aria-checked="${on}" ${act("machine", x.id)} ${x.online ? "" : "disabled"}><i class="radio"></i><span class="nm"><b>${esc(x.name)}</b></span><span class="os">${t(x.os)}</span><span class="how">${t(!x.online ? x.seen : S.switching === x.id ? "переключаем…" : on ? (x.id === "studio" && !lead ? "приложения закрыты" : `через ${svc(lead).name}`) : "ждёт, трафика нет")}</span><span class="mono ping">${x.ping ? t(x.ping) : ""}</span></button>`; }).join("")}</section>
      <h2 class="h2pad">Что разрешено агенту</h2>
      <section class="allow">${[["Интернет", "Для источников кино и загрузки музыки", true], ["Домашняя сеть", "Хранилище и другие устройства дома", m.homeNetwork], ["Сам компьютер", "Программы, запущенные на нём", m.thisComputer]].map(([a, b, on]) => `<div><b>${a}</b><span>${t(b)}</span><em class="st" data-s="${on ? "ok" : "soon"}">${on ? "разрешено" : "закрыто"}</em></div>`).join("")}</section>
      <p class="foot">${t(`Разрешения меняет только владелец на самом компьютере «${m.name}»: в настройках DalyCinema или DalyWave.`)}</p>`);
  }
  // Диск — полоса из делений: одно деление всегда одна и та же доля
  const storage = () => admin("Диски и здоровье", `<section class="disks">${D.disks.map((d) => { const N = 48; let used = 0; const cells = d.parts.flatMap(([k, v]) => { const n = Math.max(1, Math.round(v / d.total * N)); used += n; return Array(n).fill(k); });
      return `<article><div class="disk__h"><h2>${d.name}</h2><span class="mono">${t(`${num(d.used)} из ${num(d.total)} ${d.unit}`)}</span></div><div class="ticks" role="img" aria-label="Занято ${Math.round(d.used / d.total * 100)} %">${Array.from({ length: N }, (_, i) => `<i class="${cells[i] ? `m--${cells[i]}` : ""}"></i>`).join("")}</div>
        <p class="legend">${d.parts.map(([k, , n]) => `<span><i class="m--${k}"></i>${t(n)}</span>`).join("")}</p>${d.warn ? `<p class="alert">${ic("warning")}<span>${t(d.note)}</span></p>` : ""}</article>`; }).join("")}</section>
      <h2 class="h2pad">Здоровье</h2><section class="tbl hl">${D.health.map((h) => `<div class="tr"><i class="lamp" data-on="true" data-warn="${h.state === "warn"}"></i><b>${h.name}</b><span>${t(h.note)}</span><em class="mono">${t(h.value)}</em></div>`).join("")}</section>`);

  // ---------- Окна ----------
  function dialog() {
    const P = S.pair, wait = P.step === "wait", done = P.step === "done", inv = S.dialog === "invite";
    const body = inv ? `<p class="lead">${t("Ссылка на одного человека, действует неделю. Вы сразу станете друзьями.")}</p>
        <button class="copy" ${act("copy", D.invite)}><b class="mono cut">${D.invite}</b>${ic("copy")}</button>
        <ul class="chk">${D.services.slice(0, 2).map((s) => `<li>${g(s.id)}<b>${s.name}</b>${ic("check")}</li>`).join("")}</ul><button class="btn btn--main btn--row" ${act("close")}><span>Готово</span></button>`
      : `<div class="seg" role="tablist"><button role="tab" aria-selected="${P.tab === "code"}" ${act("pairtab", "code")}>Уже где-то работает</button><button role="tab" aria-selected="${P.tab === "docker"}" ${act("pairtab", "docker")}>Поставить здесь</button></div>
        ${P.tab === "code" ? `<p class="lead">${t("Откройте настройки сервиса, раздел «DalyHub», и введите код. Вход и друзья настроятся сами.")}</p>
          <button class="copy copy--code" ${act("copy", P.code)} aria-label="Скопировать код ${P.code}">${P.code.split("-").map((x) => `<b>${x}</b>`).join("")}${ic("copy")}</button>
          ${wait ? `<p class="hint">Ждём сервер, код действует ещё <span class="mono" data-left>${leftText()}</span></p><div class="two"><button class="btn" ${act("newcode")}>Другой код</button><button class="btn" ${act("answer")}>Показать ответ сервера</button></div>`
          : `<ul class="chk">${PAIR_STEPS.map(([id, n], i) => `<li data-off="${!pairDone(id)}"><i class="n">${nn(i)}</i><b>${n}</b>${ic("check")}</li>`).join("")}</ul><button class="btn btn--main btn--row" ${act("close")} ${done ? "" : "disabled"}><span>${done ? "Готово" : "Подключаем…"}</span></button>`}`
        : `<p class="lead">${t("Хаб сам создаст контейнеры, базу и ключи.")}</p><div class="pick">${D.services.map((s) => `<div data-on="${s.id === "photos"}">${g(s.id)}<b>${s.name.replace("Daly", "")}</b><span>${s.mode === "slot" ? "выйдет следующим" : "уже дома"}</span></div>`).join("")}</div>
          <form data-submit="slot"><label class="lab"><span>Папка с фотографиями</span><input class="mono" value="/srv/media/photos"></label><label class="lab"><span>Адрес</span><input class="mono" value="${svc("photos").host}"></label><button class="btn btn--main btn--row"><span>Поставить, когда выйдет</span></button></form>`}`;
    return `<div class="veil" data-self ${act("close")} data-key="dlg"><div class="dialog" role="dialog" aria-modal="true"><div class="dialog__h"><h2>${inv ? "Пригласить в дом" : "Подключить сервис"}</h2><button ${act("close")} aria-label="Закрыть">${ic("x")}</button></div>${body}</div></div>`;
  }

  // ---------- Поиск ----------
  const link = (l) => `<div class="link2"><div class="link2__p"><figure><img src="${D.img(l.filmItem.img, 720, 405)}" alt=""><figcaption>${g("cinema")}<b>${t(l.filmItem.title)}</b><span>${t(l.filmItem.sub)}</span></figcaption></figure>
      <figure><img src="${D.img(l.ostItem.img, 480, 405)}" alt=""><figcaption>${g("wave")}<b>Саундтрек</b><span>${t(l.composer)}</span></figcaption></figure></div>
      <div class="two"><button class="btn btn--main" ${act("play", l.film)}>${ic("play", "fill")}<span>Смотреть</span></button><button class="btn" ${act("play", l.ost)}>${ic("music-notes")}<span>Слушать</span></button></div>
      <ol>${l.tracks.map(([n, len], i) => `<li><button ${act("play", l.ost)}><i class="n">${nn(i)}</i><b class="cut">${t(n)}</b><em class="mono">${len}</em></button></li>`).join("")}</ol><p class="link2__f">${dots(`${l.count} ${plural(l.count, ["трек", "трека", "треков"])}`, l.total)}</p></div>`;
  function search() {
    const groups = find(), x = chosen(), l = linkOf(x); let i = -1;
    const row = (r) => { i++; return `<button class="hit" role="option" data-hit aria-selected="${i === S.search.i}" ${act("pick", i)}>${r.type === "command" ? `<span class="hit__i">${ic(r.icon)}</span>` : `<img src="${D.img(r.img, 144, 144)}" alt="">`}<span class="row__t"><b class="cut">${t(r.title)}</b><span class="cut">${t(r.sub)}</span></span>${linkOf(r) && r.type !== "track" ? `<em>${ic("link-simple")}</em>` : ""}</button>`; };
    return `<div class="veil veil--find" data-self ${act("close")} data-key="find"><div class="find" role="dialog" aria-modal="true" aria-label="Поиск"><div class="find__in">${ic("magnifying-glass")}<input data-search value="${esc(S.search.q)}" placeholder="Фильм, трек или действие" aria-label="Поиск" autocomplete="off" spellcheck="false"><button ${act("close")} aria-label="Закрыть поиск">${ic("x")}</button></div>
      <div class="find__b"><div class="hits" role="listbox">${groups.map((q) => `<h3>${q.title}</h3>${q.items.map(row).join("")}`).join("") || `<p class="empty">${t(`По запросу «${S.search.q}» ничего нет. Проверьте название или попробуйте имя артиста.`)}</p>`}</div>
        <aside class="look" data-key="${x?.id}">${!x ? "" : l ? link(l) : `<div class="solo">${x.type === "command" ? `<span class="solo__i">${ic(x.icon)}</span>` : `<img src="${D.img(x.img, 880, 495)}" alt="">`}<h3>${t(x.title)}</h3><p>${t(x.sub)}</p><button class="btn btn--main" ${act("run")}><span>${x.type === "command" ? "Выполнить" : x.service === "wave" ? "Слушать" : "Смотреть"}</span>${key("⏎")}</button></div>`}</aside></div>
      <div class="find__f"><span>${key("↑↓")}выбрать</span><span>${key("⏎")}открыть</span><span>${key("Esc")}закрыть</span></div>
      ${S.search.sheet && l ? `<div class="sheet" data-self ${act("unsheet")}><div>${link(l)}</div></div>` : ""}</div></div>`;
  }

  const HOME = [["↑↓", "выбрать"], ["⏎", "продолжить"], ["1 2 3", "разделы"]];
  const VIEWS = { login, tv, home: () => chrome(home(), HOME), apps, services, people, agent, storage };
  const step = (list, cur, d) => list[(list.indexOf(cur) + d + list.length) % list.length];
  DHCore.start({
    view: () => VIEWS[S.route](),
    // Клавиши по месту, а не по букве: в русской раскладке работают так же
    keys(e) {
      if (e.metaKey || e.ctrlKey || e.altKey) return;
      const n = { Digit1: 0, Digit2: 1, Digit3: 2 }[e.code];
      if (n !== undefined && tabs()[n]) return DHCore.go(tabs()[n][0]);
      if (e.code === "KeyP") return A.private();
      if (e.code === "KeyT") return A.theme();
      if (S.route === "home") {
        const d = { ArrowDown: 1, KeyJ: 1, ArrowUp: -1, KeyK: -1 }[e.code];
        if (d) { e.preventDefault(); A.focus(step(D.resume.map((x) => x.id), S.focus, d)); if (document.activeElement?.matches(".row")) DHCore.$('.row[aria-pressed="true"]').focus(); return; }
        const r = by(D.resume, S.focus);
        if (e.code === "KeyS" && (r.ost || r.film)) return A.play(r.ost || r.film);
        if (e.key === "Enter" && document.activeElement === document.body) return A.play(S.focus);
      }
      if (ADMIN.includes(S.route) && (e.key === "ArrowLeft" || e.key === "ArrowRight")) DHCore.go(step(ADMIN, S.route, e.key === "ArrowRight" ? 1 : -1));
    },
  });
})();
