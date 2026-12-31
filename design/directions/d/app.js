// DalyHub — направление Г: главная из А, навигация из В. Сверху — чьё это (сервисы), слева — разделы Хаба, поиск у аватарки.
(() => {
  "use strict";
  const { D, S, A, t, esc, plural, by, num, mac, ic, mark, glyph, face, svc, isAdmin, find, chosen, linkOf, leftText, pairDone, dots, here: hereNow, PAIR_STEPS, UPDATE_STEPS, ADMIN } = DHCore;
  const act = (a, arg) => `data-act="${a}"${arg !== undefined ? ` data-arg="${esc(arg)}"` : ""}`;
  const sw = (on, a, label, arg) => `<button class="switch" role="switch" aria-checked="${on}" aria-label="${esc(label)}" ${act(a, arg)}><i></i></button>`;
  const appIcon = (id, size = 48) => `<img class="appicon" src="../../brand/services/${id}.svg" width="${size}" height="${size}" alt="">`;

  // ---------- Каркас ----------
  const TABS = [["home", "Гостиная", "house"], ["apps", "Приложения", "devices"], ["services", "Управление", "sliders-horizontal"]];
  const tabOn = (id) => (id === "services" ? ADMIN.includes(S.route) : S.route === id);
  // Сверху — фильтр гостиной, поэтому вне её ничего не выбрано, а нажатие возвращает домой
  S.only = "all";
  A.only = (id) => {
    S.only = id;
    const first = shown()[0]; if (first) S.focus = first.id;
    if (S.route === "home") {
      DHCore.render(); scrollTo(0, 0);
      const box = DHCore.$(".only"), on = DHCore.$('.only [aria-pressed="true"]'); // узкий телефон: выбранный сервис виден целиком
      if (box.scrollWidth > box.clientWidth) box.scrollLeft = on.offsetLeft - 60;
    } else DHCore.go("home");
  };
  A.home = () => A.only("all");
  const mine = (x) => S.only === "all" || x?.service === S.only;
  const shown = () => D.resume.filter(mine);
  const ONLY = [["all", "Всё"], ["cinema", "Кино"], ["wave", "Музыка"], ["photos", "Фото"]];
  const only = () => `<div class="only" role="group" aria-label="Сервис">${ONLY.map(([id, n]) => `<button class="only--${id}" ${act("only", id)} aria-pressed="${S.route === "home" && S.only === id}">${id === "all" ? "" : glyph(id)}<span>${n}</span></button>`).join("")}</div>`;
  const ICON = { home: "house", apps: "devices", services: "sliders-horizontal" };
  const sections = (cls, attr = "") => `<nav class="${cls}" ${attr} aria-label="Разделы">${TABS.filter(([id]) => id !== "services" || isAdmin()).map(([id, name]) => `<button ${id === "home" ? act("home") : act("go", id)} aria-current="${tabOn(id) ? "page" : "false"}">${ic(ICON[id], tabOn(id) ? "fill" : "")}<span>${name}</span></button>`).join("")}</nav>`;
  function chrome(body) {
    return `<header class="top">
        <button class="brand" ${act("home")} aria-label="DalyHub, гостиная">${mark()}<span>DalyHub</span></button>
        ${only()}
        <div class="top__end">
          <button class="round" ${act("search")} aria-label="Поиск">${ic("magnifying-glass")}<kbd>${mac ? "⌘K" : "Ctrl K"}</kbd></button>
          <button class="me" ${act("menu")} aria-label="Профиль" aria-expanded="${S.menu}">${face(D.me, 40)}${S.private ? `<span class="me__off">${ic("eye-slash", "fill")}</span>` : ""}</button>
        </div>
        ${S.menu ? menu() : ""}
      </header>
      ${sections("rail", 'data-bar')}
      ${body}
      ${S.search.open ? search() : ""}${S.dialog ? dialog() : ""}${toast()}`;
  }
  const toast = () => `<div class="toast" role="status" data-on="${!!S.toast}">${S.toast ? `<span>${t(S.toast.text)}</span>` : ""}</div>`;
  function menu() {
    return `<div class="menu" data-menu data-key="menu">
      <div class="menu__me">${face(D.me, 44)}<div><b>${esc(D.me.name)}</b><span>${esc(D.me.handle)}</span></div></div>
      <button ${act("private")}>${ic("eye-slash")}<span>Приватная сессия</span><i class="switch" aria-checked="${S.private}"><i></i></i></button>
      <button ${act("go", "tv")}>${ic("television-simple")}<span>Войти на телевизоре</span></button>
      <button ${act("member")}>${ic("users")}<span>${S.asMember ? "Вернуться к управлению" : "Глазами участника"}</span></button>
      <button ${act("logout")}>${ic("sign-out")}<span>Выйти</span></button>
    </div>`;
  }

  // ---------- Гостиная ----------
  const playWord = (r) => (r.service === "wave" ? "Слушать" : "Продолжить");
  function art(r, w = 640) {
    // Музыка — обложка на своём же размытом фоне, кино — кадр: разницу видно до чтения подписи
    if (r.service !== "wave") return `<img class="art" src="${D.img(r.img, w, Math.round(w * .5625))}" style="object-position:${r.pos}" alt="">`;
    if (r.live) return `<img class="art art--dim" src="${D.img(r.img, w, Math.round(w * .5625))}" alt=""><span class="wavemark">${glyph("wave")}</span>`;
    return `<img class="art art--blur" src="${D.img(r.img, 320, 180)}" alt=""><img class="cover" src="${D.img(r.img, 320, 320)}" alt="">`;
  }
  // Сервиса ещё нет: та же сцена, но честно пустая
  const photos = () => `<main class="home home--photos" data-key="photos"><section class="hero" aria-label="DalyPhotos">
        <div class="hero__art"><img src="${D.img(1015, 1920, 1080)}" data-on="true" alt=""></div>
        <div class="hero__text"><p class="from from--photos">${glyph("photos")}<span>${t(svc("photos").fresh)}</span></p>
          <h1>DalyPhotos</h1><p class="hero__about">${t("Семейные фото и видео с телефонов: в полном качестве и у вас дома.")}</p>
          ${isAdmin() ? `<div class="hero__go"><button class="btn btn--main" ${act("go", "pair")}>Подготовить место</button></div>` : ""}</div></section></main>`;
  function home() {
    if (S.only === "photos") return photos();
    const list = shown(), r = by(list, S.focus) || list[0], rooms = D.rooms.filter(mine), all = S.only === "all";
    const pals = all ? D.friends : D.friends.filter((f) => mine(f.activity));
    return `<main class="home" data-key="home">
      <section class="hero" aria-label="Продолжить">
        <div class="hero__art">${D.resume.map((x) => `<img src="${D.img(x.img, 1920, 1080)}" style="object-position:${x.pos}" data-on="${x === r}" alt="">`).join("")}</div>
        <div class="hero__text" data-key="${r.id}">
          <p class="from from--${r.service}">${glyph(r.service)}<span>${svc(r.service).name}</span></p>
          <h1>${t(r.title)}</h1>
          <p class="hero__line">${dots(r.line, r.sub)}</p>
          <p class="hero__about">${t(r.text)}</p>
          <div class="hero__go">
            <button class="btn btn--main" ${act("play", r.id)}>${ic("play", "fill")}<span>${playWord(r)}</span></button>
            ${r.ost ? `<button class="btn" ${act("play", r.ost)}>${ic("music-notes")}<span>Саундтрек</span></button>` : r.film ? `<button class="btn" ${act("play", r.film)}>${ic("film-slate")}<span>К сериалу</span></button>` : ""}
            ${r.left ? `<span class="hero__left">${r.service === "wave" ? "ещё" : "осталось"} ${t(r.left)}</span>` : ""}
          </div>
        </div>
      </section>
      <section class="shelf shelf--resume">
        <div class="shelf__head"><h2>Продолжить</h2>${all ? "" : `<button class="link" ${act("open", S.only)}>Открыть ${svc(S.only).name}${ic("arrow-up-right")}</button>`}</div>
        <div class="row">${list.map((x) => `<button class="card" data-focus="${x.id}" ${act(x === r ? "play" : "focus", x.id)} aria-pressed="${x === r}">
          <span class="card__art card__art--${x.service}">${art(x)}${x.progress ? `<i class="prog prog--${x.service}"><b style="width:${x.progress * 100}%"></b></i>` : ""}</span>
          <b class="cut">${t(x.title)}</b><span class="cut">${t(x.line)}</span></button>`).join("")}</div>
      </section>
      <section class="shelf">
        <h2>Сейчас вместе</h2>
        <div class="rooms" data-n="${rooms.length}">${rooms.map((x) => {
          const on = S.room === x.id, who = [...x.people.map((p) => by(D.friends, p)), ...(on ? [D.me] : [])];
          return `<article class="room" data-on="${on}">
            <img class="room__art" src="${D.img(x.img, 1280, 640)}" style="object-position:${x.pos}" alt="">
            <div class="room__body">
              <div class="faces">${who.map((p) => face(p, 40)).join("")}</div>
              <h3>${t(x.title)}</h3>
              <p>${dots(on ? "Вы здесь" : `${x.service === "cinema" ? "Смотрят" : "Слушают"} ${who.map((p) => p.first).join(" и ")}`, x.state)}</p>
            </div>
            <button class="btn ${on ? "btn--quiet" : ""}" ${act("join", x.id)}>${on ? "Выйти" : x.service === "cinema" ? "Смотреть вместе" : "Слушать вместе"}</button>
          </article>`; }).join("")}</div>
      </section>
      <section class="shelf">
        <div class="shelf__head"><h2>Друзья</h2>
          <label class="priv"><span>${S.private ? "Вас не видно" : "Приватная сессия"}</span>${sw(S.private, "private", "Приватная сессия")}</label></div>
        <div class="row row--friends" data-few="${!all}">${pals.map((f) => `<div class="friend" data-off="${!f.activity}">
          <span class="friend__face">${face(f, 104)}${f.activity ? `<i class="badge badge--${f.activity.service}">${glyph(f.activity.service)}</i>` : ""}</span>
          <b class="cut">${esc(f.first)}</b><span>${t(f.activity ? f.activity.text : f.seen)}</span></div>`).join("")}</div>
      </section>
      ${all ? `<section class="shelf">
        <h2>Дома</h2>
        <div class="tiles">${D.services.map((s) => `<button class="tile" ${act("open", s.id)}>
          <span class="tile__art tile__art--${s.id}">${glyph(s.id)}</span>
          <b>${s.name}</b><span>${t(s.fresh)}</span></button>`).join("")}</div>
      </section>` : ""}
    </main>`;
  }

  // ---------- Вход ----------
  function login() {
    const L = S.login;
    return `<main class="login"><img class="login__bg" src="${D.img(594, 1920, 1080)}" alt="">
      <div class="login__box" data-key="${L.step === "password" ? "pw" : "st"}">
        ${mark("login__mark")}
        <h1>${t(D.home.name)}</h1>
        <p>${t("Один вход для кино, музыки и всего, что есть дома")}</p>
        ${L.step === "password" ? `<form data-submit="enter" class="login__form">
            <input class="field" type="text" autocomplete="username" placeholder="Почта или ник" aria-label="Почта или ник" value="mira">
            <input class="field" type="password" autocomplete="current-password" placeholder="Пароль" aria-label="Пароль" data-pass>
            <button class="btn btn--main btn--wide">Войти</button></form>
          <button class="link" ${act("login", "start")}>Другие способы</button>`
        : `<button class="btn btn--main btn--wide" ${act("key")} ${L.step === "key" ? "disabled" : ""}>${ic("fingerprint")}<span>${L.step === "key" ? "Приложите палец…" : "Войти ключом доступа"}</span></button>
          <button class="btn btn--wide" ${act("login", "password")}>По паролю</button>
          <div class="prov">${[["Google", ic("brand:google")], ["Apple", ic("brand:apple")], ["Discord", ic("brand:discord")], ["Telegram", ic("brand:telegram")], ["Twitch", ic("brand:twitch")]].map(([n, i]) => `<button class="round" ${act("enter")} aria-label="Войти через ${n}">${i}</button>`).join("")}</div>
          <button class="link" ${act("go", "tv")}>Есть код с телевизора</button>`}
      </div></main>${toast()}`;
  }

  // ---------- Код с телевизора ----------
  function tvScreen() {
    if (S.tv.step === "ok") return `<div class="tv__in" data-key="ok"><img src="${D.img(220, 960, 540)}" alt=""><div class="tv__hi">${face(D.me, 56)}<b>${t(`Добрый вечер, ${D.me.first}`)}</b></div></div>`;
    return `<div class="tv__in" data-key="code">${mark()}<span>${t("Введите код на")} ${esc(D.home.host)}/tv</span><b class="tn">${D.tv.code.slice(0, 3)} ${D.tv.code.slice(3)}</b></div>`;
  }
  function tv() {
    const { digits, step } = S.tv, ok = step === "ok";
    return chrome(`<main class="tvpage">
      <div class="tv" aria-hidden="true"><div class="tv__screen">${tvScreen()}</div><i class="tv__foot"></i></div>
      <div class="tvform">${ok ? `
          <h1>Телевизор вошёл</h1>
          <p class="lead">${t(`${D.tv.device}, ${D.tv.model}. Во всех сервисах дома сразу, больше ничего вводить не нужно.`)}</p>
          <ul class="ticks">${D.services.map((s) => `<li data-off="${s.mode === "slot"}">${appIcon(s.id, 36)}<b>${s.name}</b><span>${s.mode === "slot" ? "когда появится" : ic("check")}</span></li>`).join("")}</ul>
          <div class="btns"><button class="btn btn--main" ${act("go", "home")}>Готово</button><button class="btn" ${act("tvreset")}>Ещё один телевизор</button></div>`
        : `<h1>Код с телевизора</h1>
          <p class="lead">${t("Шесть цифр с экрана. Телевизор войдёт сразу и в кино, и в музыку.")}</p>
          <label class="code" data-step="${step}"><input data-tvinput inputmode="numeric" autocomplete="one-time-code" maxlength="6" aria-label="Код из шести цифр" value="${digits}">
            ${[0, 1, 2, 3, 4, 5].map((i) => `<span class="tn" data-cur="${step === "enter" && i === digits.length}">${digits[i] || ""}</span>`).join("")}</label>
          <p class="hint" data-bad="${step === "bad"}">${step === "bad" ? "Код не подошёл или устарел. На телевизоре уже показан новый" : step === "check" ? "Проверяем…" : "Код живёт 10 минут"}</p>
          <button class="link" ${act("tvfill")}>Подставить код из макета</button>`}
      </div></main>`);
  }

  // ---------- Приложения ----------
  function agentCard() {
    const lead = S.running[0], m = by(D.machines, S.machine);
    const line = !lead ? "Агент спит. Откройте любое приложение Daly на компьютере, и он проснётся"
      : S.handoff ? "Передаём работу соседнему приложению…"
      : S.running.length > 1 ? `Работает через ${svc(lead).name}. Если закрыть, продолжит ${svc(S.running[1]).name}` : `Работает через ${svc(lead).name}`;
    return `<section class="agent"><div class="agent__text"><h2>Домашний агент</h2>
        <p>${t("Помогает сервисам ходить в интернет через ваш домашний компьютер. Отдельной программы нет: он внутри приложений, и работает всегда только один.")}</p></div>
      <div class="agent__mac"><div class="agent__head">${ic("desktop-tower")}<div><b>${esc(m.name)}</b><span>${t(line)}</span></div><i class="lamp" data-on="${!!lead}"></i></div>
        <ul>${["wave", "cinema"].map((id) => { const on = S.running.includes(id), isLead = lead === id;
          return `<li data-off="${!on}">${appIcon(id, 44)}<div><b>${svc(id).name}</b><span>${!on ? "Закрыто" : isLead ? (S.handoff ? "Закрывается" : "Держит агента") : S.handoff ? "Подхватывает" : "Открыто, ждёт"}</span></div>
          <button class="btn btn--s" ${act(on ? "quit" : "launch", id)}>${on ? "Закрыть" : "Открыть"}</button></li>`; }).join("")}</ul></div></section>`;
  }
  function apps() {
    const here = hereNow();
    const get = (p, s) => p[s] ? `<button class="btn btn--s" ${act("get", `${p.id}:${s}`)}>${p[s][0]}</button>` : `<span class="none">пока нет</span>`;
    return chrome(`<main class="page"><h1>Приложения</h1>
      <h2 class="sub">Для этого ${{ ios: "iPhone", android: "телефона", mac: "Mac" }[here.id] || "компьютера"}</h2>
      <div class="here">${["cinema", "wave"].map((s) => `<article>${appIcon(s, 72)}<div><b>${svc(s).name}</b><span>${dots(`Версия ${here[s][1]}`, here[s][2])}</span></div><button class="btn ${s === "cinema" ? "btn--main" : ""}" ${act("get", `${here.id}:${s}`)}>${here[s][0]}</button></article>`).join("")}</div>
      ${agentCard()}
      <h2 class="sub">Другие устройства</h2>
      <ul class="plats"><li class="plats__head"><span></span><span>DalyCinema</span><span>DalyWave</span></li>${D.platforms.filter((p) => p !== here).map((p) => `<li>${ic(p.icon)}<div><b>${p.name}</b><span>${t(p.need)}</span></div>
        <div class="get"><em>DalyCinema</em>${get(p, "cinema")}</div><div class="get"><em>DalyWave</em>${get(p, "wave")}</div></li>`).join("")}</ul>
      <button class="tvlink" ${act("go", "tv")}>${ic("television-simple")}<span>${t("Поставили на телевизор? Введите код с его экрана")}</span>${ic("caret-right")}</button>
    </main>`);
  }

  // ---------- Управление ----------
  const SECT = [["services", "Сервисы", "stack"], ["people", "Люди и доступ", "users"], ["agent", "Домашний агент", "desktop-tower"], ["storage", "Диски и здоровье", "hard-drives"]];
  function admin(title, body, action = "") {
    return chrome(`<main class="admin"><nav class="side" data-tabs aria-label="Управление">${SECT.map(([id, n, i]) => `<button ${act("go", id)} aria-current="${S.route === id ? "page" : "false"}">${ic(i)}<span>${n}</span>${id === "storage" ? `<i class="warn" aria-label="Есть предупреждение"></i>` : ""}</button>`).join("")}</nav>
      <section class="admin__main"><div class="admin__head"><h1>${title}</h1>${action}</div>${body}</section></main>`);
  }
  function services() {
    const one = (s) => {
      const open = S.service === s.id, up = S.update?.id === s.id, managed = s.mode === "managed";
      const status = s.mode === "slot" ? (S.slot.ready ? "Установится, когда выйдет" : "Скоро") : s.next ? "Есть обновление" : "Работает";
      return `<article class="group svc" data-open="${open}">
        <button class="line line--big" ${act("service", s.id)} aria-expanded="${open}">${appIcon(s.id, 52)}<span class="line__t"><b>${s.name}</b><span>${dots(s.place, s.version && `версия ${s.version}`)}</span></span>
          <span class="state" data-s="${s.mode === "slot" ? "soon" : s.next ? "new" : "ok"}">${status}</span>${ic("caret-down", "caret")}</button>
        ${!open ? "" : managed ? `
          ${s.next || up ? `<div class="line line--up"><span class="line__t"><b>Версия ${s.next}</b><span>${up ? `${UPDATE_STEPS[S.update.step]}…` : t(s.nextNote)}</span></span>${up ? `<i class="steps">${UPDATE_STEPS.map((_, i) => `<i data-on="${i <= S.update.step}"></i>`).join("")}</i>` : `<button class="btn btn--main btn--s" ${act("update", s.id)}>Обновить</button>`}</div>` : ""}
          <div class="line"><span class="line__t"><b>Обновлять автоматически</b><span>${t("Ночью, сначала копия базы")}</span></span>${sw(S.auto[s.id], "auto", "Обновлять автоматически", s.id)}</div>
          <div class="line"><span class="line__t"><b>Копия базы</b><span>${t(s.backup)}</span></span><button class="btn btn--s" ${act("backup", s.id)}>Сделать сейчас</button></div>
          <div class="line"><span class="line__t"><b>Контейнеры Docker</b><span>${dots(s.parts)}</span></span><button class="btn btn--s" ${act("restart", s.id)}>Перезапустить</button></div>
          <dl class="facts"><div><dt>Адрес</dt><dd class="cut">${s.host}</dd></div><div><dt>Без перерыва</dt><dd>${s.uptime}</dd></div><div><dt>Процессор</dt><dd>${s.cpu}</dd></div><div><dt>Память</dt><dd>${s.mem}</dd></div></dl>`
        : s.mode === "paired" ? `
          <div class="line"><span class="line__t"><b>${t(s.parts)}</b><span>${t("Вход, друзья, полка «Продолжить» и поиск идут через Хаб")}</span></span><button class="btn btn--s" ${act("pair")}>Новый код</button></div>
          <div class="line"><span class="line__t"><b>Обновления и копии</b><span>${t("Этим занимается сам сервер в кладовке")}</span></span></div>
          <dl class="facts"><div><dt>Адрес</dt><dd class="cut">${s.host}</dd></div><div><dt>Без перерыва</dt><dd>${s.uptime}</dd></div><div><dt>Процессор</dt><dd>${s.cpu}</dd></div><div><dt>Память</dt><dd>${s.mem}</dd></div></dl>`
        : `<div class="line"><span class="line__t"><b>Место для семейных фото</b><span>${t("Выберите папку и адрес заранее, и сервис установится сам в день выхода")}</span></span><button class="btn btn--s" ${act("pair")}>Подготовить</button></div>`}
      </article>`; };
    return admin("Сервисы", `${D.services.map(one).join("")}
      <article class="group"><div class="line line--big"><span class="ghosticon">${ic("globe-simple")}</span><span class="line__t"><b>${D.outside[0].name}</b><span>${dots(D.outside[0].place, D.outside[0].host)}</span></span><span class="state" data-s="ok">Работает</span></div></article>`,
      `<button class="btn" ${act("pair")}>${ic("plus")}<span>Подключить</span></button>`);
  }
  const ROLE = { none: "Нет", member: "Да", admin: "Админ" };
  function people() {
    return admin("Люди и доступ", `<div class="group matrix"><div class="mrow mrow--head"><span></span>${D.services.map((s) => `<span>${appIcon(s.id, 28)}<em>${s.name.replace("Daly", "")}</em></span>`).join("")}</div>
      ${D.people.map((p) => `<div class="mrow"><div class="who">${face(p, 44)}<div><b class="cut">${esc(p.name)}</b><span class="cut">${t(p.role)}</span></div></div>
        ${D.services.map((s) => { const g = S.grants[p.id][s.id]; return `<button class="grant" data-g="${g}" ${act("grant", `${p.id}:${s.id}`)} aria-label="${esc(p.name)}, ${s.name}: ${ROLE[g]}">${g === "none" ? ic("minus") : g === "member" ? ic("check") : ""}<span>${ROLE[g]}</span></button>`; }).join("")}</div>`).join("")}</div>
      <p class="foot">${t("Нажмите на ячейку, чтобы сменить доступ. Он действует сразу, входить заново не нужно.")}</p>`,
      `<button class="btn btn--main" ${act("invite")}>${ic("user-plus")}<span>Пригласить</span></button>`);
  }
  function agent() {
    const m = by(D.machines, S.machine), lead = S.machine === "studio" ? S.running[0] : "cinema";
    return admin("Домашний агент", `<p class="lead">${t("Работает только один компьютер, остальные ждут. Выберите тот, что обычно включён.")}</p>
      <div class="group radios" role="radiogroup" aria-label="Активный компьютер">${D.machines.map((x) => { const on = S.machine === x.id, sw2 = S.switching === x.id;
        return `<button class="line line--big" role="radio" aria-checked="${on}" ${act("machine", x.id)} ${x.online ? "" : "disabled"}><span class="ghosticon">${ic(x.icon)}</span><span class="line__t"><b>${esc(x.name)}</b><span>${dots(x.os, !x.online ? x.seen : sw2 ? "переключаем…" : on ? (x.id === "studio" && !S.running.length ? "приложения закрыты" : `через ${svc(lead).name}`) : "ждёт, трафика нет")}</span></span><i class="radio"></i></button>`; }).join("")}</div>
      <h2 class="sub">Что разрешено агенту</h2>
      <div class="group">${[["Интернет", "Для источников кино и загрузки музыки", true], ["Домашняя сеть", "Хранилище и другие устройства дома", m.homeNetwork], ["Сам компьютер", "Программы, запущенные на нём", m.thisComputer]].map(([a, b, on]) => `<div class="line"><span class="line__t"><b>${a}</b><span>${t(b)}</span></span><span class="state" data-s="${on ? "ok" : "off"}">${on ? "Разрешено" : "Закрыто"}</span></div>`).join("")}</div>
      <p class="foot">${t(`Разрешения меняет только владелец на самом компьютере «${m.name}»: в настройках DalyCinema или DalyWave.`)}</p>`);
  }
  function storage() {
    return admin("Диски и здоровье", `<div class="group">${D.disks.map((d) => { const pc = Math.round(d.used / d.total * 100);
        return `<div class="disk"><div class="disk__head"><b>${d.name}</b><span>${t(`${num(d.used)} из ${num(d.total)} ${d.unit}`)}</span></div>
          <div class="meter" role="img" aria-label="Занято ${pc} %">${d.parts.map(([k, v]) => `<i class="m--${k}" style="width:${v / d.total * 100}%"></i>`).join("")}</div>
          <div class="legend">${d.parts.map(([k, v, n]) => `<span><i class="m--${k}"></i>${t(n)}</span>`).join("")}</div>${d.warn ? `<p class="alert">${ic("warning", "fill")}<span>${t(d.note)}</span></p>` : ""}</div>`; }).join("")}</div>
      <h2 class="sub">Здоровье</h2>
      <div class="group">${D.health.map((h) => `<div class="line"><i class="lamp" data-on="true" data-warn="${h.state === "warn"}"></i><span class="line__t"><b>${h.name}</b>${h.note ? `<span>${t(h.note)}</span>` : ""}</span><span class="val">${t(h.value)}</span></div>`).join("")}</div>`);
  }

  // ---------- Окна ----------
  function dialog() {
    const P = S.pair, wait = P.step === "wait", done = P.step === "done";
    const body = S.dialog === "invite" ? `<h2>Пригласить в дом</h2><p class="lead">${t("Ссылка на одного человека, действует неделю. Вы сразу станете друзьями.")}</p>
        <button class="copy" ${act("copy", D.invite)}><b class="cut">${D.invite}</b>${ic("copy")}</button>
        <h3>Что откроется</h3><ul class="ticks">${D.services.slice(0, 2).map((s) => `<li>${appIcon(s.id, 36)}<b>${s.name}</b><span>${ic("check")}</span></li>`).join("")}</ul>
        <div class="btns"><button class="btn btn--main btn--wide" ${act("close")}>Готово</button></div>`
      : `<h2>Подключить сервис</h2>
        <div class="seg" role="tablist"><button role="tab" aria-selected="${P.tab === "code"}" ${act("pairtab", "code")}>Уже где-то работает</button><button role="tab" aria-selected="${P.tab === "docker"}" ${act("pairtab", "docker")}>Поставить здесь</button></div>
        ${P.tab === "code" ? `<p class="lead">${t("Откройте настройки сервиса, раздел «DalyHub», и введите код. Вход и друзья настроятся сами.")}</p>
          <button class="copy copy--code" ${act("copy", P.code)}><b class="tn">${P.code}</b>${ic("copy")}</button>
          ${wait ? `<p class="hint">Ждём сервер, код действует ещё <span class="tn" data-left>${leftText()}</span></p>
            <div class="btns"><button class="btn" ${act("newcode")}>Другой код</button><button class="btn" ${act("answer")}>Показать ответ сервера</button></div>`
          : `<ul class="ticks ticks--run">${PAIR_STEPS.map(([id, n]) => `<li data-off="${!pairDone(id)}"><b>${n}</b><span>${ic("check")}</span></li>`).join("")}</ul>
            <div class="btns"><button class="btn btn--main btn--wide" ${act("close")} ${done ? "" : "disabled"}>${done ? "Готово" : "Подключаем…"}</button></div>`}`
        : `<p class="lead">${t("Хаб сам создаст контейнеры, базу и ключи.")}</p>
          <div class="pick">${D.services.map((s) => `<div data-on="${s.id === "photos"}">${appIcon(s.id, 44)}<b>${s.name.replace("Daly", "")}</b><span>${s.mode === "slot" ? "выйдет следующим" : "уже дома"}</span></div>`).join("")}</div>
          <form data-submit="slot"><label class="lab"><span>Папка с фотографиями</span><input class="field" value="/srv/media/photos"></label>
            <label class="lab"><span>Адрес</span><input class="field" value="${svc("photos").host}"></label>
            <button class="btn btn--main btn--wide">Поставить, когда выйдет</button></form>`}`;
    return `<div class="veil" data-self ${act("close")} data-key="dlg"><div class="dialog" role="dialog" aria-modal="true"><button class="x" ${act("close")} aria-label="Закрыть">${ic("x")}</button>${body}</div></div>`;
  }

  // ---------- Поиск ----------
  function pair(l) {
    return `<div class="duo"><div class="duo__film"><img src="${D.img(l.filmItem.img, 880, 495)}" alt=""></div><img class="duo__ost" src="${D.img(l.ostItem.img, 360, 360)}" alt="">
      <div class="duo__t"><h3>${t(l.filmItem.title)}</h3><p>${t(l.filmItem.sub)}</p></div>
      <div class="btns"><button class="btn btn--main" ${act("play", l.film)}>${ic("play", "fill")}<span>Смотреть</span></button><button class="btn" ${act("play", l.ost)}>${ic("music-notes")}<span>Саундтрек</span></button></div>
      <ol class="tracks">${l.tracks.map(([n, len], i) => `<li><button ${act("play", l.ost)}><i class="tn">${i + 1}</i><span class="cut">${t(n)}</span><em class="tn">${len}</em></button></li>`).join("")}</ol>
      <p class="hint">${dots(l.composer, `${l.count} ${plural(l.count, ["трек", "трека", "треков"])}`, l.total)}</p></div>`;
  }
  function search() {
    const groups = find(), x = chosen(), l = linkOf(x); let i = -1;
    const row = (r) => { i++; const on = i === S.search.i;
      return `<button class="hit" role="option" data-hit aria-selected="${on}" ${act("pick", i)}>${r.type === "command" ? `<span class="ghosticon">${ic(r.icon)}</span>` : `<img class="${r.service === "wave" ? "sq" : ""}" src="${D.img(r.img, 192, r.service === "wave" ? 192 : 108)}" alt="">`}<span class="line__t"><b class="cut">${t(r.title)}</b><span class="cut">${t(r.sub)}</span></span>${linkOf(r) && r.type !== "track" ? `<em class="tag">${r.service === "cinema" ? ic("music-notes") : ic("film-slate")}</em>` : ""}</button>`; };
    return `<div class="veil veil--find" data-self ${act("close")} data-key="find"><div class="find" role="dialog" aria-modal="true" aria-label="Поиск">
      <div class="find__in">${ic("magnifying-glass")}<input data-search value="${esc(S.search.q)}" placeholder="Фильм, трек или действие" aria-label="Поиск" autocomplete="off" spellcheck="false"><button class="link" ${act("close")}>Отмена</button></div>
      <div class="find__body"><div class="hits" role="listbox">${groups.map((g) => `<h3>${g.title}</h3>${g.items.map(row).join("")}`).join("") || `<p class="empty">${t(`По запросу «${S.search.q}» ничего нет. Проверьте название или попробуйте имя артиста.`)}</p>`}</div>
        <aside class="look" data-key="${x?.id}">${!x ? "" : l ? pair(l) : x.type === "command" ? `<div class="solo"><span class="ghosticon ghosticon--xl">${ic(x.icon)}</span><h3>${t(x.title)}</h3><p>${t(x.sub)}</p><button class="btn btn--main" ${act("run")}>Выполнить</button></div>`
          : `<div class="solo"><img class="${x.service === "wave" ? "sq" : ""}" src="${D.img(x.img, 880, x.service === "wave" ? 880 : 495)}" alt=""><h3>${t(x.title)}</h3><p>${t(x.sub)}</p><button class="btn btn--main" ${act("run")}>${ic("play", "fill")}<span>${x.service === "wave" ? "Слушать" : "Смотреть"}</span></button></div>`}</aside></div>
      ${S.search.sheet && l ? `<div class="sheet" data-self ${act("unsheet")}><div class="sheet__in">${pair(l)}</div></div>` : ""}
    </div></div>`;
  }

  const VIEWS = { login, tv, home: () => chrome(home()), apps, services, people, agent, storage };
  // На телефоне полку листают пальцем, на компьютере — стрелками, как пультом
  DHCore.start({
    view: () => VIEWS[S.route](),
    keys(e) {
      if (S.route !== "home" || !["ArrowLeft", "ArrowRight", "Enter"].includes(e.key) || (e.key === "Enter" && document.activeElement !== document.body)) return;
      const i = shown().findIndex((x) => x.id === S.focus);
      if (e.key === "Enter") return DHCore.A.play(S.focus);
      e.preventDefault();
      DHCore.A.focus(shown()[Math.max(0, Math.min(shown().length - 1, i + (e.key === "ArrowRight" ? 1 : -1)))].id);
      DHCore.$('.card[aria-pressed="true"]')?.scrollIntoView({ inline: "center", block: "nearest", behavior: "smooth" });
    },
  });
})();
