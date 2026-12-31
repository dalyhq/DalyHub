// DalyHub — направление В «Свет комнат». У каждого сервиса свой источник света, и он освещает всю комнату.
(() => {
  "use strict";
  const { D, S, A, $, t, esc, plural, by, num, mac, reduced, ic, mark, glyph, face, svc, isAdmin, find, chosen, linkOf, leftText, pairDone, dots, here: hereNow, PAIR_STEPS, UPDATE_STEPS, ADMIN } = DHCore;
  const act = (a, arg) => `data-act="${a}"${arg !== undefined ? ` data-arg="${esc(arg)}"` : ""}`;
  const sw = (on, a, label, arg) => `<button class="switch" role="switch" aria-checked="${on}" aria-label="${esc(label)}" ${act(a, arg)}><i></i></button>`;
  const appIcon = (id, size = 40) => `<img class="appicon" src="../../brand/services/${id}.svg" width="${size}" height="${size}" alt="">`;
  // Чей свет горит: дома — выбранного сервиса, на входе — Хаба, в управлении — ровный рабочий
  const lightNow = () => (S.route === "home" ? S.light : ADMIN.includes(S.route) ? "work" : "hub");

  // ---------- Каркас ----------
  const TABS = [["home", "Гостиная", "house"], ["search", "Поиск", "magnifying-glass"], ["apps", "Приложения", "devices"], ["services", "Управление", "sliders-horizontal"]];
  const ICON = { home: (f) => ic("house", f), search: () => ic("magnifying-glass"), apps: (f) => ic("devices", f), services: (f) => ic("sliders-horizontal", f) };
  const tabOn = (id) => id !== "search" && (id === "services" ? ADMIN.includes(S.route) : S.route === id);
  function chrome(body) {
    const tabs = TABS.filter(([id]) => id !== "services" || isAdmin());
    return `<div class="env" data-light="${lightNow()}">
      <header class="top"><button class="brand" ${act("go", "home")} aria-label="DalyHub, гостиная">${mark()}<span>DalyHub</span></button>
        ${S.route === "home" ? `<div class="lights glass" role="group" aria-label="Свет в комнате">${[["cinema", "Кино"], ["wave", "Музыка"], ["photos", "Фото"]].map(([id, n]) => `<button class="lt lt--${id}" ${act("light", id)} aria-pressed="${S.light === id}" aria-label="${n}">${glyph(id)}<span>${n}</span></button>`).join("")}</div>` : ""}
        <button class="me" ${act("menu")} aria-label="Профиль" aria-expanded="${S.menu}">${S.private ? `<span class="me__off">${ic("eye-slash")}<b>Вас не видно</b></span>` : ""}${face(D.me, 40)}</button>
        ${S.menu ? menu() : ""}</header>
      <nav class="dock glass" data-bar aria-label="Разделы">${tabs.map(([id, n]) => `<button ${id === "search" ? act("search") : act("go", id)} aria-current="${tabOn(id) ? "page" : "false"}">${ICON[id](tabOn(id) ? "fill" : "")}<span>${n}</span></button>`).join("")}</nav>
      ${body}</div>
      ${S.search.open ? search() : ""}${S.dialog ? dialog() : ""}${toast()}`;
  }
  const toast = () => `<div class="toast glass" role="status" data-on="${!!S.toast}">${S.toast ? `<span>${t(S.toast.text)}</span>` : ""}</div>`;
  const menu = () => `<div class="menu glass" data-menu data-key="menu"><div class="menu__me"><b>${esc(D.me.name)}</b><span>${esc(D.me.handle)}</span></div>
      <button ${act("private")}>${ic("eye-slash")}<span>Приватная сессия</span><i class="switch" aria-checked="${S.private}"><i></i></i></button>
      <button ${act("go", "tv")}>${ic("television-simple")}<span>Войти на телевизоре</span></button>
      <button ${act("member")}>${ic("users")}<span>${S.asMember ? "Вернуться к управлению" : "Глазами участника"}</span></button>
      <button ${act("logout")}>${ic("sign-out")}<span>Выйти</span></button></div>`;

  // ---------- Гостиная ----------
  const stills = (w, h) => D.resume.map((x) => `<img src="${D.img(x.img, w, h)}" style="object-position:${x.pos}" data-on="${S.light !== "photos" && x.id === S.focus}" alt="">`).join("");
  function home() {
    const ph = S.light === "photos", r = by(D.resume, S.focus) || D.resume[0], music = r.service === "wave";
    const text = ph ? `<h1>DalyPhotos</h1><p class="say__line">${t(svc("photos").fresh)}</p><p class="say__about">${t("Семейные фото и видео с телефонов, в полном качестве и у вас дома. Рамки уже на стене.")}</p>
        <div class="btns"><button class="btn btn--main" ${act("pair")}>Подготовить место</button></div>`
      : `<h1>${t(r.title)}</h1><p class="say__line">${dots(r.line, r.sub)}</p><p class="say__about">${t(r.text)}</p>
        <div class="btns"><button class="btn btn--main" ${act("play", r.id)}>${ic("play", "fill")}<span>${music ? "Слушать" : "Продолжить"}</span></button>
        ${r.ost ? `<button class="btn" ${act("play", r.ost)}>${ic("music-notes")}<span>Саундтрек</span></button>` : r.film ? `<button class="btn" ${act("play", r.film)}>${ic("film-slate")}<span>К сериалу</span></button>` : ""}</div>`;
    return `<main class="home"><section class="scene" data-scene="${ph ? "photos" : music ? "wave" : "cinema"}" aria-label="Продолжить">
        <canvas class="fx" data-still aria-hidden="true"></canvas>
        <div class="spill" aria-hidden="true">${stills(320, 180)}</div>
        <div class="screen" aria-hidden="true">${stills(1280, 720)}${r.progress && !ph ? `<i style="--p:${r.progress}"></i>` : ""}</div>
        <div class="mirror" aria-hidden="true"><div>${stills(320, 180)}</div></div>
        <div class="frames" aria-hidden="true"><i></i><i></i><i></i></div>
        <div class="say" data-key="${ph ? "photos" : r.id}">${text}</div>
        <div class="shelf">${D.resume.map((x) => { const on = !ph && x === r; return `<button class="card card--${x.service}" data-focus="${x.id}" ${act(on ? "play" : "focus", x.id)} aria-pressed="${on}"><span class="card__art"><img src="${D.img(x.img, 480, 270)}" style="object-position:${x.pos}" alt="">${x.service === "wave" ? glyph("wave") : ""}</span><b class="cut">${t(x.title)}</b><span class="cut">${dots(x.line, x.service === "cinema" && x.left)}</span></button>`; }).join("")}</div>
      </section>
      <section class="sec"><h2>Сейчас вместе</h2><div class="rooms">${D.rooms.map((x) => { const on = S.room === x.id, who = [...x.people.map((p) => by(D.friends, p)), ...(on ? [D.me] : [])];
        return `<article class="room room--${x.service}" data-on="${on}"><img class="room__glow" src="${D.img(x.img, 320, 160)}" alt=""><div class="room__in"><img src="${D.img(x.img, 1280, 640)}" style="object-position:${x.pos}" alt="">
          <div class="room__t glass"><div class="faces">${who.map((p) => face(p, 36)).join("")}</div><div><h3>${t(x.title)}</h3><p>${on ? "Вы здесь" : t(x.state)}</p></div><button class="btn" ${act("join", x.id)}>${on ? "Выйти" : x.service === "cinema" ? "Смотреть вместе" : "Слушать вместе"}</button></div></div></article>`; }).join("")}</div></section>
      <section class="sec"><div class="sec__h"><h2>Друзья</h2><label class="priv"><span>${S.private ? "Вас не видно" : "Приватная сессия"}</span>${sw(S.private, "private", "Приватная сессия")}</label></div>
        <div class="pals">${D.friends.map((f) => `<div class="pal pal--${f.activity ? f.activity.service : "off"}">${face(f, 72)}<b>${esc(f.first)}</b><span>${t(f.activity ? f.activity.text : f.seen)}</span></div>`).join("")}</div></section>
      <section class="sec sec--doors"><h2>Дома</h2><div class="doors">${D.services.map((s) => `<button class="door door--${s.id}" ${act("open", s.id)}><span class="door__way">${glyph(s.id)}</span><i class="door__floor"></i><b>${s.name}</b><span>${t(s.fresh)}</span></button>`).join("")}</div></section></main>`;
  }

  // ---------- Свет ----------
  // Луч заканчивается ровно на экране, пыль видно только внутри луча, волна живёт на стене: свет ведёт себя как свет
  const fx = { t: 0, dust: Array.from({ length: 90 }, (_, i) => ({ u: (i * .618) % 1, v: (i * .381 + .13) % 1, s: .4 + (i % 7) / 5, p: i })), on: 0 };
  function draw(now) {
    const c = $(".fx"); if (!c) return false;
    const box = c.getBoundingClientRect(), dpr = Math.min(2, devicePixelRatio), w = box.width, h = box.height;
    if (c.width !== Math.round(w * dpr) || c.height !== Math.round(h * dpr)) { c.width = Math.round(w * dpr); c.height = Math.round(h * dpr); }
    const g = c.getContext("2d"), T = reduced ? 4 : now / 1000, scene = c.parentElement.dataset.scene;
    g.setTransform(dpr, 0, 0, dpr, 0, 0); g.clearRect(0, 0, w, h);
    const q = $(".screen").getBoundingClientRect(), x = q.left - box.left, y = q.top - box.top, small = w < 760;
    if (scene === "cinema") {
      const px = small ? w * .5 : -40, py = small ? -60 : h * .2, a = small ? [x, y] : [x, y], b = small ? [x + q.width, y] : [x, y + q.height];
      const flick = 1 + Math.sin(T * 7.3) * .02 + Math.sin(T * 2.1) * .03;
      const grad = g.createLinearGradient(px, py, (a[0] + b[0]) / 2, (a[1] + b[1]) / 2);
      grad.addColorStop(0, `rgba(255,214,160,${.30 * flick})`); grad.addColorStop(1, `rgba(247,164,58,${.07 * flick})`);
      g.fillStyle = grad; g.beginPath(); g.moveTo(px, py); g.lineTo(...a); g.lineTo(...b); g.closePath(); g.fill();
      for (const d of fx.dust) {
        const u = (d.u + T * .006 * d.s) % 1, v = .5 + Math.sin(d.p + T * .12 * d.s) * .46, k = .12 + u * .86;
        const ex = a[0] + (b[0] - a[0]) * v, ey = a[1] + (b[1] - a[1]) * v;
        g.fillStyle = `rgba(255,226,186,${(.12 + .5 * Math.abs(Math.sin(d.p * 2 + T * .5))) * (1 - k * .5)})`;
        g.beginPath(); g.arc(px + (ex - px) * k, py + (ey - py) * k, .5 + d.s * .55, 0, 7); g.fill();
      }
    } else if (scene === "wave") {
      // Лента на стене: «сумерки» DalyWave, отражение на полу слабее и размыто
      const floor = h * (small ? 1 : parseFloat(getComputedStyle(c.parentElement).getPropertyValue("--floor")) || .7), mid = y + q.height * (small ? .5 : .26), amp = small ? 34 : 54;
      const col = g.createLinearGradient(0, 0, w, 0); [[0, "#6E5BFF"], [.35, "#B44CFF"], [.7, "#FF4F9A"], [1, "#FF9A5B"]].forEach(([s, v]) => col.addColorStop(s, v));
      const line = (cy, sc) => { g.beginPath(); for (let i = -10; i <= w + 10; i += 6) { const k = i / w; const yy = cy + sc * amp * (Math.sin(k * 7 + T * .7) * .55 + Math.sin(k * 13 - T * .9) * .28 + Math.sin(k * 23 + T * 1.6) * .13); i < 0 ? g.moveTo(i, yy) : g.lineTo(i, yy); } };
      g.strokeStyle = col; g.lineCap = "round";
      for (const [lw, al, bl] of [[90, .10, 60], [34, .16, 26], [5, 1, 0]]) { g.save(); g.globalAlpha = al; g.lineWidth = lw; if (bl) g.filter = `blur(${bl}px)`; line(mid, 1); g.stroke(); g.restore(); }
      if (!small) { g.save(); g.globalAlpha = .28; g.lineWidth = 26; g.filter = "blur(18px)"; line(floor + (floor - mid) * .42, -.4); g.stroke(); g.restore(); }
    }
    return true;
  }
  function loop(now) { if (!draw(now) || reduced) { fx.on = 0; return; } fx.on = requestAnimationFrame(loop); }
  addEventListener("resize", () => draw(performance.now()));

  // ---------- Вход ----------
  function login() {
    const L = S.login;
    return `<div class="env" data-light="hub"><main class="login"><div class="lamp3" aria-hidden="true"><i class="lamp3__cone"></i>${mark()}</div>
      <div class="login__box glass" data-key="${L.step === "password" ? "pw" : "st"}"><h1>${t(D.home.name)}</h1><p>${t("Один вход для кино, музыки и всего, что есть дома")}</p>
        ${L.step === "password" ? `<form data-submit="enter"><input class="field" type="text" autocomplete="username" placeholder="Почта или ник" aria-label="Почта или ник" value="mira"><input class="field" type="password" autocomplete="current-password" placeholder="Пароль" aria-label="Пароль" data-pass><button class="btn btn--main btn--wide">Войти</button></form><button class="link" ${act("login", "start")}>Другие способы</button>`
        : `<button class="btn btn--main btn--wide" ${act("key")} ${L.step === "key" ? "disabled" : ""}>${ic("fingerprint")}<span>${L.step === "key" ? "Приложите палец…" : "Войти ключом доступа"}</span></button><button class="btn btn--wide" ${act("login", "password")}>По паролю</button>
          <div class="prov">${[["Google", ic("brand:google")], ["Apple", ic("brand:apple")], ["Discord", ic("brand:discord")], ["Telegram", ic("brand:telegram")], ["Twitch", ic("brand:twitch")]].map(([n, i]) => `<button ${act("enter")} aria-label="Войти через ${n}">${i}</button>`).join("")}</div>
          <button class="link" ${act("go", "tv")}>Есть код с телевизора</button>`}</div></main></div>${toast()}`;
  }

  // ---------- Код с телевизора ----------
  function tv() {
    const { digits, step } = S.tv, ok = step === "ok";
    return chrome(`<main class="tvp" data-ok="${ok}"><div class="tvset" aria-hidden="true">${ok ? `<img class="tvset__glow" src="${D.img(220, 320, 180)}" alt="">` : ""}<div class="tvset__in">${ok ? `<img src="${D.img(220, 960, 540)}" alt=""><b class="tvset__hi">${t(`Добрый вечер, ${D.me.first}`)}</b>` : `${mark()}<b>${D.tv.code.slice(0, 3)} ${D.tv.code.slice(3)}</b><span>${D.home.host}/tv</span>`}</div></div>
      <div class="tvform">${ok ? `<h1>Телевизор вошёл</h1><p class="lead">${t(`${D.tv.device}, ${D.tv.model}. Во всех сервисах дома сразу.`)}</p>`
        : `<h1>Код с телевизора</h1><p class="lead">${t("Шесть цифр с экрана. Телевизор войдёт сразу и в кино, и в музыку.")}</p>
        <label class="code" data-step="${step}"><input data-tvinput inputmode="numeric" autocomplete="one-time-code" maxlength="6" aria-label="Код из шести цифр" value="${digits}">${[0, 1, 2, 3, 4, 5].map((i) => `<span class="glass" data-full="${!!digits[i]}" data-cur="${step === "enter" && i === digits.length}">${digits[i] || ""}</span>`).join("")}</label>
        <p class="hint" data-bad="${step === "bad"}">${step === "bad" ? "Код не подошёл или устарел. На телевизоре уже показан новый" : step === "check" ? "Проверяем…" : "Код живёт 10 минут"}</p>`}
        <ul class="lit">${D.services.map((s) => { const soon = s.mode === "slot"; return `<li class="lamp-${s.id}" data-lit="${ok && !soon}">${glyph(s.id)}<b>${s.name}</b><span>${soon ? "когда появится" : ok ? "вошёл" : "войдёт сразу"}</span></li>`; }).join("")}</ul>
        ${ok ? `<div class="btns"><button class="btn btn--main" ${act("go", "home")}>Готово</button><button class="btn" ${act("tvreset")}>Ещё один телевизор</button></div>` : `<button class="link" ${act("tvfill")}>Подставить код из макета</button>`}</div></main>`);
  }

  // ---------- Приложения ----------
  function apps() {
    const here = hereNow(), lead = S.running[0], m = by(D.machines, S.machine);
    const get = (p, s) => p[s] ? `<button class="btn btn--s" ${act("get", `${p.id}:${s}`)}>${p[s][0]}</button>` : `<span class="none">пока нет</span>`;
    return chrome(`<main class="page"><h1>Приложения</h1>
      <div class="here">${["cinema", "wave"].map((s) => `<article class="glass here--${s}">${appIcon(s, 64)}<div><b>${svc(s).name}</b><span>${dots(`для ${{ mac: "Mac", ios: "iPhone", android: "Android" }[here.id] || "Windows"}`, here[s][1], here[s][2])}</span></div><button class="btn ${s === "cinema" ? "btn--main" : ""}" ${act("get", `${here.id}:${s}`)}>${here[s][0]}</button></article>`).join("")}</div>
      <section class="agent glass"><div class="agent__t"><h2>Домашний агент</h2><p>${t("Помогает сервисам ходить в интернет через ваш домашний компьютер. Отдельной программы нет: он внутри приложений, и работает всегда только один.")}</p></div>
        <div class="agent__m" data-on="${!!lead}"><div class="agent__s"><b>${esc(m.name)}</b><span>${t(!lead ? "Агент спит. Откройте любое приложение Daly, и он проснётся" : S.handoff ? "Передаём работу соседнему приложению…" : "На связи")}</span></div>
          <div class="agent__a">${["wave", "cinema"].map((id) => { const on = S.running.includes(id), isLead = lead === id;
            return `<div class="holder" data-lead="${isLead}" data-off="${!on}">${appIcon(id, 56)}<b>${svc(id).name}</b><span>${!on ? "Закрыто" : isLead ? (S.handoff ? "Закрывается" : "Держит агента") : S.handoff ? "Подхватывает" : "Открыто, ждёт"}</span><button class="btn btn--s" ${act(on ? "quit" : "launch", id)}>${on ? "Закрыть" : "Открыть"}</button></div>`; }).join("")}</div></div></section>
      <h2 class="h2">Другие устройства</h2><div class="plats">${D.platforms.filter((p) => p !== here).map((p) => `<article class="glass"><div class="plat">${ic(p.icon)}<div><b>${p.name}</b><span>${t(p.need)}</span></div></div><div class="plat__g"><em>DalyCinema</em>${get(p, "cinema")}</div><div class="plat__g"><em>DalyWave</em>${get(p, "wave")}</div></article>`).join("")}
        <button class="glass tvlink" ${act("go", "tv")}>${ic("television-simple")}<b>${t("Поставили на телевизор?")}</b><span>${t("Введите код с его экрана")}</span></button></div></main>`);
  }

  // ---------- Управление ----------
  const SECT = [["services", "Сервисы"], ["people", "Люди и доступ"], ["agent", "Домашний агент"], ["storage", "Диски и здоровье"]];
  const admin = (title, body, action = "") => chrome(`<main class="page admin"><nav class="sub glass" data-tabs aria-label="Управление">${SECT.map(([id, n]) => `<button ${act("go", id)} aria-current="${S.route === id ? "page" : "false"}">${n}${id === "storage" ? `<i class="warn"></i>` : ""}</button>`).join("")}</nav>
      <div class="head"><h1>${title}</h1>${action}</div>${body}</main>`);
  const facts = (s) => `<dl class="facts"><div><dt>Адрес</dt><dd class="cut">${s.host}</dd></div><div><dt>Без перерыва</dt><dd>${t(s.uptime)}</dd></div><div><dt>Процессор</dt><dd>${t(s.cpu)}</dd></div><div><dt>Память</dt><dd>${t(s.mem)}</dd></div></dl>`;
  function services() {
    const ln = (b, s, end = "") => `<div class="ln"><div><b>${t(b)}</b><span>${t(s)}</span></div>${end}</div>`;
    const one = (s) => {
      const open = S.service === s.id, up = S.update?.id === s.id, slot = s.mode === "slot";
      const status = slot ? (S.slot.ready ? "Ждёт выхода" : "Скоро") : s.next ? "Есть обновление" : "Работает";
      return `<article class="svc glass lamp-${s.id}" data-open="${open}" data-lit="${!slot}"><button class="svc__h" ${act("service", s.id)} aria-expanded="${open}"><i class="tube"></i>${appIcon(s.id, 48)}<span class="svc__t"><b>${s.name}</b><span>${dots(s.place, s.version && `версия ${s.version}`)}</span></span><em data-new="${!!s.next}">${status}</em>${ic("caret-down")}</button>
        ${!open ? "" : `<div class="svc__in">${s.mode === "managed" ? `
          ${s.next || up ? ln(`Версия ${s.next}`, up ? `${UPDATE_STEPS[S.update.step]}…` : s.nextNote, up ? `<i class="steps">${UPDATE_STEPS.map((_, i) => `<i data-on="${i <= S.update.step}"></i>`).join("")}</i>` : `<button class="btn btn--main btn--s" ${act("update", s.id)}>Обновить</button>`) : ""}
          ${ln("Обновлять автоматически", "Ночью, сначала копия базы", sw(S.auto[s.id], "auto", "Обновлять автоматически", s.id))}
          ${ln("Копия базы", s.backup, `<button class="btn btn--s" ${act("backup", s.id)}>Сделать сейчас</button>`)}
          ${ln("Контейнеры Docker", s.parts, `<button class="btn btn--s" ${act("restart", s.id)}>Перезапустить</button>`)}`
        : s.mode === "paired" ? ln(s.parts, "Вход, друзья, полка «Продолжить» и поиск идут через Хаб", `<button class="btn btn--s" ${act("pair")}>Новый код</button>`) + ln("Обновления и копии", "Этим занимается сам сервер в кладовке")
        : ln("Место для семейных фото", "Выберите папку и адрес заранее, и сервис установится сам в день выхода", `<button class="btn btn--s" ${act("pair")}>Подготовить</button>`)}${slot ? "" : facts(s)}</div>`}</article>`; };
    const o = D.outside[0];
    return admin("Сервисы", `${D.services.map(one).join("")}<article class="svc glass" data-lit="false"><div class="svc__h"><i class="tube"></i><span class="globe">${ic("globe-simple")}</span><span class="svc__t"><b>${o.name}</b><span>${t(o.place)}</span></span><em>Работает</em></div></article>`,
      `<button class="btn" ${act("pair")}>${ic("plus")}<span>Подключить</span></button>`);
  }
  const ROLE = { none: "Нет", member: "Есть", admin: "Админ" };
  const people = () => admin("Люди и доступ", `<section class="mx glass"><div class="mx__h"><span></span>${D.services.map((s) => `<span class="lamp-${s.id}">${glyph(s.id)}${s.name.replace("Daly", "")}</span>`).join("")}</div>${D.people.map((p) => `<div class="mx__r"><div class="who">${face(p, 44)}<div><b class="cut">${esc(p.name)}</b><span class="cut">${t(p.role)}</span></div></div>
        ${D.services.map((s) => { const v = S.grants[p.id][s.id]; return `<button class="gr lamp-${s.id}" data-g="${v}" ${act("grant", `${p.id}:${s.id}`)} aria-label="${esc(p.name)}, ${s.name}: ${ROLE[v]}"><i></i><span>${ROLE[v]}</span></button>`; }).join("")}</div>`).join("")}</section>
      <p class="foot">${t("Нажмите на лампу, чтобы сменить доступ. Он действует сразу, входить заново не нужно.")}</p>`, `<button class="btn btn--main" ${act("invite")}>${ic("user-plus")}<span>Пригласить</span></button>`);
  function agent() {
    const m = by(D.machines, S.machine), lead = S.machine === "studio" ? S.running[0] : "cinema";
    return admin("Домашний агент", `<p class="lead">${t("Работает только один компьютер, остальные ждут. Выберите тот, что обычно включён.")}</p>
      <section class="macs" role="radiogroup" aria-label="Активный компьютер">${D.machines.map((x) => { const on = S.machine === x.id;
        return `<button class="mac glass" role="radio" aria-checked="${on}" ${act("machine", x.id)} ${x.online ? "" : "disabled"}>${ic(x.icon)}<b>${esc(x.name)}</b><span>${t(x.os)}</span><em>${t(!x.online ? x.seen : S.switching === x.id ? "переключаем…" : on ? (x.id === "studio" && !lead ? "приложения закрыты" : `через ${svc(lead).name}, ${x.ping}`) : "ждёт, трафика нет")}</em></button>`; }).join("")}</section>
      <h2 class="h2">Что разрешено агенту</h2><section class="allow glass">${[["Интернет", "Для источников кино и загрузки музыки", true], ["Домашняя сеть", "Хранилище и другие устройства дома", m.homeNetwork], ["Сам компьютер", "Программы, запущенные на нём", m.thisComputer]].map(([a, b, on]) => `<div class="ln"><div><b>${a}</b><span>${t(b)}</span></div><em data-on="${on}">${on ? "Разрешено" : "Закрыто"}</em></div>`).join("")}</section>
      <p class="foot">${t(`Разрешения меняет только владелец на самом компьютере «${m.name}»: в настройках DalyCinema или DalyWave.`)}</p>`);
  }
  // Диск — трубка света: занятое место горит цветом того, кто его занял
  const storage = () => admin("Диски и здоровье", `<section class="disks">${D.disks.map((d) => `<article class="glass"><div class="disk__h"><b>${d.name}</b><span>${t(`${num(d.used)} из ${num(d.total)} ${d.unit}`)}</span></div><div class="neon" role="img" aria-label="Занято ${Math.round(d.used / d.total * 100)} %">${d.parts.map(([k, v]) => `<i class="lamp-${k}" style="width:${v / d.total * 100}%"></i>`).join("")}</div>
        <p class="legend">${d.parts.map(([k, , n]) => `<span><i class="lamp-${k}"></i>${t(n)}</span>`).join("")}</p>${d.warn ? `<p class="alert">${ic("warning")}<span>${t(d.note)}</span></p>` : ""}</article>`).join("")}</section>
      <h2 class="h2">Здоровье</h2><section class="hl glass">${D.health.map((h) => `<div class="ln"><i class="bulb" data-warn="${h.state === "warn"}"></i><div><b>${h.name}</b>${h.note ? `<span>${t(h.note)}</span>` : ""}</div><em>${t(h.value)}</em></div>`).join("")}</section>`);

  // ---------- Окна ----------
  function dialog() {
    const P = S.pair, wait = P.step === "wait", done = P.step === "done", inv = S.dialog === "invite";
    const body = inv ? `<p class="lead">${t("Ссылка на одного человека, действует неделю. Вы сразу станете друзьями.")}</p><button class="copy" ${act("copy", D.invite)}><b class="cut">${D.invite}</b>${ic("copy")}</button>
        <ul class="lit">${D.services.slice(0, 2).map((s) => `<li class="lamp-${s.id}" data-lit="true">${glyph(s.id)}<b>${s.name}</b><span>откроется сразу</span></li>`).join("")}</ul><button class="btn btn--main btn--wide" ${act("close")}>Готово</button>`
      : `<div class="seg" role="tablist"><button role="tab" aria-selected="${P.tab === "code"}" ${act("pairtab", "code")}>Уже где-то работает</button><button role="tab" aria-selected="${P.tab === "docker"}" ${act("pairtab", "docker")}>Поставить здесь</button></div>
        ${P.tab === "code" ? `<p class="lead">${t("Откройте настройки сервиса, раздел «DalyHub», и введите код. Вход и друзья настроятся сами.")}</p>
          <button class="copy copy--code" data-done="${done}" ${act("copy", P.code)} aria-label="Скопировать код ${P.code}"><b>${P.code}</b>${ic("copy")}</button>
          ${wait ? `<p class="hint">Ждём сервер, код действует ещё <span class="tn" data-left>${leftText()}</span></p><div class="two"><button class="btn" ${act("newcode")}>Другой код</button><button class="btn" ${act("answer")}>Показать ответ сервера</button></div>`
          : `<ul class="chain">${PAIR_STEPS.map(([id, n]) => `<li data-on="${pairDone(id)}"><i class="bulb"></i>${n}</li>`).join("")}</ul><button class="btn btn--main btn--wide" ${act("close")} ${done ? "" : "disabled"}>${done ? "Готово" : "Подключаем…"}</button>`}`
        : `<p class="lead">${t("Хаб сам создаст контейнеры, базу и ключи.")}</p><ul class="lit lit--pick">${D.services.map((s) => `<li class="lamp-${s.id}" data-lit="${s.id === "photos"}">${glyph(s.id)}<b>${s.name}</b><span>${s.mode === "slot" ? "выйдет следующим" : "уже дома"}</span></li>`).join("")}</ul>
          <form data-submit="slot"><label class="lab"><span>Папка с фотографиями</span><input class="field" value="/srv/media/photos"></label><label class="lab"><span>Адрес</span><input class="field" value="${svc("photos").host}"></label><button class="btn btn--main btn--wide">Поставить, когда выйдет</button></form>`}`;
    return `<div class="veil" data-self ${act("close")} data-key="dlg"><div class="dialog glass" role="dialog" aria-modal="true"><div class="dialog__h"><h2>${inv ? "Пригласить в дом" : "Подключить сервис"}</h2><button ${act("close")} aria-label="Закрыть">${ic("x")}</button></div>${body}</div></div>`;
  }

  // ---------- Поиск ----------
  // Связка: кадр светит на обложку, обложка — обратно; тайтл и музыка стоят в одном свете
  const link = (l) => `<div class="duo"><div class="duo__s"><img class="duo__glow" src="${D.img(l.filmItem.img, 320, 180)}" alt=""><img class="duo__f" src="${D.img(l.filmItem.img, 960, 540)}" alt=""><img class="duo__o" src="${D.img(l.ostItem.img, 400, 400)}" alt=""></div>
      <h3>${t(l.filmItem.title)}</h3><p>${dots(l.filmItem.sub, `музыка: ${l.composer}`)}</p>
      <div class="two"><button class="btn btn--main" ${act("play", l.film)}>${ic("play", "fill")}<span>Смотреть</span></button><button class="btn" ${act("play", l.ost)}>${ic("music-notes")}<span>Слушать</span></button></div>
      <ol>${l.tracks.map(([n, len]) => `<li><button ${act("play", l.ost)}><b class="cut">${t(n)}</b><em class="tn">${len}</em></button></li>`).join("")}</ol><p class="duo__n">${dots(`${l.count} ${plural(l.count, ["трек", "трека", "треков"])}`, l.total)}</p></div>`;
  function search() {
    const groups = find(), x = chosen(), l = linkOf(x); let i = -1;
    const row = (r) => { i++; return `<button class="hit" role="option" data-hit aria-selected="${i === S.search.i}" ${act("pick", i)}>${r.type === "command" ? `<span class="hit__i">${ic(r.icon)}</span>` : `<img src="${D.img(r.img, 144, 144)}" alt="">`}<span class="hit__t"><b class="cut">${t(r.title)}</b><span class="cut">${t(r.sub)}</span></span>${linkOf(r) && r.type !== "track" ? `<em>${ic("link-simple")}</em>` : ""}</button>`; };
    const lt = l ? "cinema" : x?.service || "hub";
    return `<div class="veil veil--find" data-self ${act("close")} data-key="find"><div class="find glass" data-light="${lt}" role="dialog" aria-modal="true" aria-label="Поиск"><div class="find__in">${ic("magnifying-glass")}<input data-search value="${esc(S.search.q)}" placeholder="Фильм, трек или действие" aria-label="Поиск" autocomplete="off" spellcheck="false"><button ${act("close")} aria-label="Закрыть поиск">${ic("x")}</button></div>
      <div class="find__b"><div class="hits" role="listbox">${groups.map((q) => `<h3>${q.title}</h3>${q.items.map(row).join("")}`).join("") || `<p class="empty">${t(`По запросу «${S.search.q}» ничего нет. Проверьте название или попробуйте имя артиста.`)}</p>`}</div>
        <aside class="look" data-key="${x?.id}">${!x ? "" : l ? link(l) : `<div class="solo">${x.type === "command" ? `<span class="solo__i">${ic(x.icon)}</span>` : `<img src="${D.img(x.img, 880, 495)}" alt="">`}<h3>${t(x.title)}</h3><p>${t(x.sub)}</p><button class="btn btn--main" ${act("run")}>${x.type === "command" ? "Выполнить" : x.service === "wave" ? "Слушать" : "Смотреть"}</button></div>`}</aside></div>
      ${S.search.sheet && l ? `<div class="sheet" data-self ${act("unsheet")}><div class="glass">${link(l)}</div></div>` : ""}</div></div>`;
  }

  const VIEWS = { login, tv, home: () => chrome(home()), apps, services, people, agent, storage };
  DHCore.start({
    view: () => VIEWS[S.route](),
    after() { if (S.route === "home" && !fx.on) fx.on = requestAnimationFrame(loop); else if (reduced) draw(0); },
    keys(e) {
      if (S.route !== "home" || e.metaKey || e.ctrlKey || e.altKey) return;
      const d = { ArrowRight: 1, ArrowLeft: -1 }[e.key]; if (!d) return;
      e.preventDefault(); const ids = D.resume.map((x) => x.id); A.focus(ids[(ids.indexOf(S.focus) + d + ids.length) % ids.length]);
    },
  });
})();
