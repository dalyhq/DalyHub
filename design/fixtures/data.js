// Данные макетов DalyHub. Дом, люди, фильмы, музыка и адреса вымышлены: репозиторий может стать открытым.
// Тайтлы — из той же вымышленной медиатеки, что в макетах DalyCinema, чтобы экосистема читалась как одна.
// Картинки — фотографии Lorem Picsum (лицензия Unsplash) по постоянным id: играют роль кадров, пока нет своей медиатеки.
(function () {
  const img = (id, w = 1600, h = 900) => `https://picsum.photos/id/${id}/${w}/${h}`;

  const home = { name: "Дом на Лесной", host: "hub.lesnaya.example", version: "0.1.0" };

  const me = { id: "mira", name: "Мира Ланская", first: "Мира", handle: "@mira", img: 1027, pos: "60% 30%", admin: true };

  // ——— Сервисы дома. accent — цвет самого сервиса: он живёт только на его карточках ———
  const services = [
    { id: "cinema", name: "DalyCinema", what: "Фильмы, сериалы и аниме", verb: "Смотреть", accent: "#F7A43A", ink: "#1A1104", host: "cinema.lesnaya.example",
      fresh: "Вышла 8-я серия «Станции Сайто»", room: "Кинозал", version: "1.2.0", next: "1.3.0", mode: "managed", status: "ok",
      place: "На этом сервере", parts: "Сервер, база, раздача видео", uptime: "41 день", cpu: "6 %", mem: "1,1 ГБ", backup: "сегодня в 04:10", auto: true,
      nextNote: "Быстрее открывает большие медиатеки, исправлены субтитры на телевизоре" },
    { id: "wave", name: "DalyWave", what: "Музыка и личная волна", verb: "Слушать", accent: "#C46BFF", ink: "#FFFFFF", host: "wave.lesnaya.example",
      fresh: "Волна подстроилась под вечер", room: "Музыка", version: "0.9.4", next: null, mode: "paired", status: "ok",
      place: "Хранилище в кладовке", parts: "Подключён по коду 12 ноября", uptime: "18 дней", cpu: "11 %", mem: "2,4 ГБ", backup: "сегодня в 03:30", auto: false },
    { id: "photos", name: "DalyPhotos", what: "Семейный фотоархив", verb: "Смотреть", accent: "#2DD4BF", ink: "#06211D", host: "photos.lesnaya.example",
      fresh: "Появится следующим", room: "Фото", version: null, next: null, mode: "slot", status: "soon", place: "Место готово", parts: "" },
  ];
  // Сторонний сайт: Хаб только пускает на него, карточки у людей нет
  const outside = [{ id: "site", name: "Блог Миры", host: "mira.example", mode: "oidc", place: "Только вход через Хаб", status: "ok" }];

  // ——— Полка «Продолжить» ———
  const resume = [
    { id: "saito", service: "cinema", kind: "Аниме", title: "Станция Сайто", line: "2 сезон, 7 серия", sub: "Туннель без света", left: "14 мин", progress: .42, at: "10:09", img: 220, pos: "50% 60%", when: "вчера",
      text: "Мио идёт по путям в туннель, куда уезжает последний поезд, и впервые видит, где он останавливается.", ost: "ost-saito" },
    { id: "wave", service: "wave", kind: "Личная волна", title: "Моя волна", line: "Тихий вечер", sub: "«Фонари над каналом» — Юки Танабэ", left: null, progress: null, img: 249, pos: "50% 50%", when: "сейчас",
      text: "Спокойные вещи, которые вы дослушиваете до конца, и немного нового рядом с ними.", live: true },
    { id: "ash", service: "cinema", kind: "Фильм", title: "Пустыня Аш", line: "Фильм, 2024", sub: "Мира Солано", left: "1 ч 07 мин", progress: .57, at: "1:28:52", img: 184, pos: "50% 60%", when: "в субботу",
      text: "Караван переселенцев идёт через пустыню, которая каждую ночь меняет карту.", ost: "ost-ash" },
    { id: "ost-saito", service: "wave", kind: "Альбом", title: "Станция Сайто", line: "Саундтрек, 18 треков", sub: "Юки Танабэ", left: "12 треков", progress: .33, at: "трек 6", img: 227, pos: "50% 50%", when: "в пятницу",
      text: "Музыка к обоим сезонам: фортепиано, радиопомехи и шум ночного перрона.", film: "saito" },
    { id: "north", service: "cinema", kind: "Сериал", title: "Северный свет", line: "1 сезон, 4 серия", sub: "Тишина в эфире", left: "32 мин", progress: .38, at: "19:46", img: 1022, pos: "50% 70%", when: "20 декабря",
      text: "Метеоролог на полярной станции замечает, что сияние каждую ночь повторяет один и тот же рисунок." },
    { id: "kitchen", service: "wave", kind: "Плейлист", title: "Воскресная кухня", line: "Плейлист, 46 треков", sub: "Собрали вы и Тая", left: "31 трек", progress: .32, at: "трек 15", img: 766, pos: "50% 50%", when: "19 декабря",
      text: "Под кофе, блины и долгие разговоры." },
  ];

  // ——— Друзья. activity === null — человек не в сети или в приватной сессии: Хаб не различает их для других ———
  const friends = [
    { id: "lev", name: "Лев Орлов", first: "Лев", handle: "@lev", img: 1005, pos: "50% 30%", activity: { service: "cinema", text: "Смотрит «Последний вагон»" } },
    { id: "taya", name: "Тая Венгер", first: "Тая", handle: "@taya", img: 823, pos: "50% 30%", activity: { service: "wave", text: "Слушает «Кухонный джаз»" } },
    { id: "kostya", name: "Костя Дымов", first: "Костя", handle: "@kdymov", img: 669, pos: "50% 30%", activity: { service: "wave", text: "Слушает «Кухонный джаз»" } },
    { id: "asya", name: "Ася Чернышёва-Белозерская", first: "Ася", handle: "@asya", img: 996, pos: "50% 30%", activity: { service: "cinema", text: "Смотрит «Лес Кодама»" } },
    { id: "nika", name: "Ника Ланская", first: "Ника", handle: "@nika", img: 1011, pos: "50% 40%", activity: null, seen: "была час назад" },
    { id: "pavel", name: "Павел Рощин", first: "Павел", handle: "@roshchin", img: 883, pos: "50% 45%", activity: { service: "cinema", text: "Смотрит «Последний вагон»" } },
  ];

  // ——— Открытые комнаты ———
  const rooms = [
    { id: "last-car", service: "cinema", title: "Последний вагон", by: "lev", people: ["lev", "pavel"], state: "идёт 41-я минута", note: "Фильм, 1 ч 49 мин", img: 1033, pos: "50% 60%" },
    { id: "jazz", service: "wave", title: "Кухонный джаз", by: "taya", people: ["taya", "kostya"], state: "играет «Медный чайник»", note: "Очередь общая, 9 треков", img: 453, pos: "50% 40%" },
  ];

  // ——— Поиск ———
  const library = [
    { id: "saito", type: "title", service: "cinema", title: "Станция Сайто", alt: "saito station eki", sub: "Аниме, 2023, 2 сезона", img: 220, ost: "ost-saito" },
    { id: "saito-film", type: "title", service: "cinema", title: "Станция Сайто: Последний рейс", alt: "saito film", sub: "Аниме-фильм, 2026", img: 117, ost: "ost-saito" },
    { id: "ost-saito", type: "album", service: "wave", title: "Станция Сайто", alt: "saito ost soundtrack саундтрек музыка", sub: "Саундтрек, Юки Танабэ, 18 треков", img: 227, film: "saito" },
    { id: "t-lanterns", type: "track", service: "wave", title: "Фонари над каналом", alt: "saito lanterns станция", sub: "Юки Танабэ, «Станция Сайто»", img: 227, len: "3:48", film: "saito" },
    { id: "t-tunnel", type: "track", service: "wave", title: "Туннель без света", alt: "saito tunnel станция", sub: "Юки Танабэ, «Станция Сайто»", img: 227, len: "4:21", film: "saito" },
    { id: "ash", type: "title", service: "cinema", title: "Пустыня Аш", alt: "ash desert", sub: "Фильм, 2024, 2 ч 36 мин", img: 184, ost: "ost-ash" },
    { id: "ost-ash", type: "album", service: "wave", title: "Пустыня Аш", alt: "ash desert ost саундтрек музыка", sub: "Саундтрек, Идрис Вале, 14 треков", img: 1016, film: "ash" },
    { id: "north", type: "title", service: "cinema", title: "Северный свет", alt: "northern light", sub: "Сериал, 2025, 2 сезона", img: 1022 },
    { id: "last-car", type: "title", service: "cinema", title: "Последний вагон", alt: "last car", sub: "Фильм, 2025, 1 ч 49 мин", img: 1033 },
    { id: "kodama", type: "title", service: "cinema", title: "Лес Кодама", alt: "kodama forest", sub: "Аниме-фильм, 2020", img: 1021 },
    { id: "midnight", type: "title", service: "cinema", title: "Отель «Полночь»", alt: "hotel midnight", sub: "Сериал, 2024, 1 сезон", img: 1078 },
    { id: "kitchen", type: "playlist", service: "wave", title: "Воскресная кухня", alt: "kitchen", sub: "Плейлист, 46 треков", img: 766 },
    { id: "t-kettle", type: "track", service: "wave", title: "Медный чайник", alt: "kettle jazz джаз", sub: "Трио «Второй завтрак»", img: 453, len: "5:02" },
  ];
  // Связка «тайтл ↔ саундтрек»: Хаб сопоставил их по названию, году и композитору
  const links = {
    saito: { film: "saito", ost: "ost-saito", composer: "Юки Танабэ", tracks: [["Фонари над каналом", "3:48"], ["Туннель без света", "4:21"], ["Семь минут тишины", "7:00"], ["Билет до Сайто", "2:56"]], count: 18, total: "1 ч 04 мин" },
    ash: { film: "ash", ost: "ost-ash", composer: "Идрис Вале", tracks: [["Карта из песка", "5:12"], ["Колодец", "3:30"], ["Караван не спит", "6:04"], ["Белый полдень", "4:47"]], count: 14, total: "58 мин" },
  };
  const commands = [
    { id: "private", title: "Приватная сессия", alt: "скрыть активность друзья private", sub: "Скрыть активность во всех сервисах", icon: "eye-slash" },
    { id: "tv", title: "Войти на телевизоре", alt: "тв код tv", sub: "Ввести 6 цифр с экрана", icon: "television-simple" },
    { id: "apps", title: "Приложения", alt: "скачать apps агент", sub: "Для компьютера, телефона и телевизора", icon: "devices" },
    { id: "invite", title: "Пригласить в дом", alt: "друг ссылка инвайт", sub: "Ссылка для друга или семьи", icon: "user-plus", admin: true },
    { id: "pair", title: "Подключить сервис", alt: "pair код docker сервер", sub: "Поставить здесь или привязать по коду", icon: "plugs-connected", admin: true },
    { id: "agent", title: "Сменить домашний компьютер", alt: "агент mac", sub: "Через какой компьютер ходят сервисы", icon: "desktop-tower", admin: true },
  ];

  // ——— Приложения ———
  const platforms = [
    { id: "mac", name: "Mac", icon: "laptop", need: "macOS 15 и новее", cinema: ["Скачать", "1.2.0", "64 МБ"], wave: ["Скачать", "0.9.4", "48 МБ"], agent: true },
    { id: "win", name: "Windows", icon: "windows-logo", need: "Windows 10 и новее", cinema: ["Скачать", "1.2.0", "82 МБ"], wave: ["Скачать", "0.9.4", "57 МБ"], agent: true },
    { id: "linux", name: "Linux", icon: "linux-logo", need: "AppImage и AUR", cinema: null, wave: ["Скачать", "0.9.4", "61 МБ"], agent: true },
    { id: "ios", name: "iPhone и iPad", icon: "device-mobile", need: "iOS 18 и новее", cinema: ["App Store", "1.2.0"], wave: ["App Store", "0.9.4"] },
    { id: "android", name: "Android", icon: "android-logo", need: "Android 10 и новее", cinema: ["Скачать", "1.2.0", "38 МБ"], wave: ["Скачать", "0.9.4", "31 МБ"] },
    { id: "atv", name: "Apple TV", icon: "television-simple", need: "Вход — кодом с экрана", cinema: ["App Store", "1.2.0"], wave: ["App Store", "0.9.4"] },
    { id: "gtv", name: "Android TV", icon: "monitor-play", need: "Вход — кодом с экрана", cinema: ["Скачать", "1.2.0", "36 МБ"], wave: null },
    { id: "web", name: "Браузер", icon: "globe-simple", need: "Ничего ставить не надо", cinema: ["Открыть"], wave: ["Открыть"] },
  ];

  // ——— Домашний агент: живёт внутри приложений, активен ровно один компьютер ———
  const machines = [
    { id: "studio", name: "Mac Studio дома", os: "macOS 27", icon: "desktop-tower", online: true, seen: "на связи", ping: "18 мс", homeNetwork: true, thisComputer: false },
    { id: "air", name: "MacBook Air Миры", os: "macOS 27", icon: "laptop", online: true, seen: "ждёт", ping: "64 мс", homeNetwork: false, thisComputer: false, host: "DalyCinema" },
    { id: "pc", name: "Игровой компьютер", os: "Windows 11", icon: "desktop", online: false, seen: "не в сети со вторника", homeNetwork: false, thisComputer: false },
  ];

  // ——— Люди и доступ ———
  const people = [
    { id: "mira", name: "Мира Ланская", handle: "@mira", role: "Администратор", img: 1027, pos: "60% 30%", grants: { cinema: "admin", wave: "admin", photos: "admin" }, seen: "сейчас" },
    { id: "lev", name: "Лев Орлов", handle: "@lev", role: "Участник", img: 1005, pos: "50% 30%", grants: { cinema: "member", wave: "member", photos: "none" }, seen: "сейчас" },
    { id: "taya", name: "Тая Венгер", handle: "@taya", role: "Участник", img: 823, pos: "50% 30%", grants: { cinema: "member", wave: "admin", photos: "member" }, seen: "сейчас" },
    { id: "kostya", name: "Костя Дымов", handle: "@kdymov", role: "Участник", img: 669, pos: "50% 30%", grants: { cinema: "none", wave: "member", photos: "none" }, seen: "сейчас" },
    { id: "asya", name: "Ася Чернышёва-Белозерская", handle: "@asya", role: "Участник", img: 996, pos: "50% 30%", grants: { cinema: "member", wave: "none", photos: "none" }, seen: "сейчас" },
    { id: "nika", name: "Ника Ланская", handle: "@nika", role: "Детский, до 12+", img: 1011, pos: "50% 40%", grants: { cinema: "member", wave: "member", photos: "member" }, seen: "час назад" },
    { id: "pavel", name: "Павел Рощин", handle: "@roshchin", role: "Участник", img: 883, pos: "50% 45%", grants: { cinema: "member", wave: "none", photos: "none" }, seen: "сейчас" },
  ];

  // ——— Диски и здоровье ———
  const disks = [
    { id: "media", name: "Медиатека", path: "/srv/media", used: 13.9, total: 16, unit: "ТБ", warn: true, note: "При нынешнем темпе хватит примерно на 5 недель",
      parts: [["cinema", 12.6, "Фильмы и сериалы"], ["wave", 1.3, "Музыка"]] },
    { id: "system", name: "Система и базы", path: "/", used: 148, total: 512, unit: "ГБ", parts: [["hub", 21, "Хаб и базы"], ["cinema", 74, "Кадры и постеры"], ["wave", 53, "Обложки и кэш"]] },
    { id: "backup", name: "Резервные копии", path: "/mnt/backup", used: 0.9, total: 4, unit: "ТБ", parts: [["hub", 0.9, "14 дней копий"]] },
  ];
  const health = [
    { id: "login", name: "Вход и аккаунты", state: "ok", value: "112 мс", note: "" },
    { id: "bridge", name: "Связь с сервисами", state: "ok", value: "2 из 2", note: "" },
    { id: "backup", name: "Копия баз", state: "ok", value: "04:10", note: "сегодня, хранится 14 дней" },
    { id: "cert", name: "Сертификаты", state: "ok", value: "61 день", note: "продлятся сами" },
    { id: "disk", name: "Место для медиатеки", state: "warn", value: "87 %", note: "свободно 2,1 ТБ" },
  ];

  window.DH = { img, home, me, services, outside, resume, friends, rooms, library, links, commands, platforms, machines, people, disks, health,
    tv: { code: "482913", device: "Телевизор в гостиной", model: "Apple TV 4K" }, pairCode: "PAIR-7KQM-4X9T", invite: "hub.lesnaya.example/i/veter-42" };
})();
