// Вымышленный дом: те же люди, тайтлы и музыка, что в макетах (design/fixtures/data.js).
const pic = (id, w = 1600, h = 900) => `/pictures/${id}-${w}x${h}.jpg`
const C = 'https://cinema.lesnaya.example', W = 'https://wave.lesnaya.example'
const app = (scheme, path, server) => `${scheme}://${path}${path.includes('?') ? '&' : '?'}server=${encodeURIComponent(server)}`
const film = (id) => ({ appUrl: app('dalycinema', `title/${id}`, C), webUrl: `${C}/title/${id}` })
const watch = (id, episode) => ({ appUrl: app('dalycinema', `play/${id}${episode ? `?episode=${episode}` : ''}`, C), webUrl: `${C}/watch/${id}${episode ? `?e=${episode}` : ''}` })
const listen = (type, id, page) => ({ appUrl: app('dalywave', `play?type=${type}&id=${id}`, W), webUrl: `${W}/${page ?? type}/${id}` })
const ago = (hours) => new Date(Date.now() - hours * 3600_000).toISOString()
const words = (s) => s.toLowerCase().replaceAll('ё', 'е')
const GB = 1e9, TB = 1e12

const titles = [
  { id: 'saito', kind: 'anime', title: 'Станция Сайто', subtitle: 'Аниме, 2023, 2 сезона', year: 2023, composer: 'Юки Танабэ', img: 220, alt: 'saito station eki' },
  { id: 'saito-film', kind: 'anime', title: 'Станция Сайто: Последний рейс', subtitle: 'Аниме-фильм, 2026', year: 2026, img: 117, alt: 'saito film' },
  { id: 'ash', kind: 'movie', title: 'Пустыня Аш', subtitle: 'Фильм, 2024, 2 ч 36 мин', year: 2024, composer: 'Идрис Вале', img: 184, alt: 'ash desert' },
  { id: 'north', kind: 'series', title: 'Северный свет', subtitle: 'Сериал, 2025, 2 сезона', year: 2025, img: 1022, alt: 'northern light' },
  { id: 'last-car', kind: 'movie', title: 'Последний вагон', subtitle: 'Фильм, 2025, 1 ч 49 мин', year: 2025, img: 1033, alt: 'last car' },
  { id: 'kodama', kind: 'anime', title: 'Лес Кодама', subtitle: 'Аниме-фильм, 2020', year: 2020, img: 1021, alt: 'kodama forest' },
  { id: 'midnight', kind: 'series', title: 'Отель «Полночь»', subtitle: 'Сериал, 2024, 1 сезон', year: 2024, img: 1078, alt: 'hotel midnight' },
]
const music = [
  { id: 'ost-saito', kind: 'album', title: 'Станция Сайто', subtitle: 'Саундтрек, Юки Танабэ, 18 треков', img: 227, alt: 'saito ost soundtrack саундтрек музыка' },
  { id: 't-lanterns', kind: 'track', title: 'Фонари над каналом', subtitle: 'Юки Танабэ, «Станция Сайто»', img: 227, ms: 228_000, alt: 'saito lanterns станция сайто' },
  { id: 't-tunnel', kind: 'track', title: 'Туннель без света', subtitle: 'Юки Танабэ, «Станция Сайто»', img: 227, ms: 261_000, alt: 'saito tunnel станция сайто' },
  { id: 'ost-ash', kind: 'album', title: 'Пустыня Аш', subtitle: 'Саундтрек, Идрис Вале, 14 треков', img: 1016, alt: 'ash desert ost саундтрек музыка' },
  { id: 'kitchen', kind: 'playlist', title: 'Воскресная кухня', subtitle: 'Плейлист, 46 треков', img: 766, alt: 'kitchen' },
  { id: 't-kettle', kind: 'track', title: 'Медный чайник', subtitle: 'Трио «Второй завтрак»', img: 453, ms: 302_000, alt: 'kettle jazz джаз' },
]
const soundtracks = {
  'Станция Сайто': { id: 'ost-saito', title: 'Станция Сайто', artist: 'Юки Танабэ', year: 2023, trackCount: 18, durationMs: 64 * 60_000, img: 227, confidence: .97,
    tracks: [['Фонари над каналом', 228], ['Туннель без света', 261], ['Семь минут тишины', 420], ['Билет до Сайто', 176]] },
  'Пустыня Аш': { id: 'ost-ash', title: 'Пустыня Аш', artist: 'Идрис Вале', year: 2024, trackCount: 14, durationMs: 58 * 60_000, img: 1016, confidence: .94,
    tracks: [['Карта из песка', 312], ['Колодец', 210], ['Караван не спит', 364], ['Белый полдень', 287]] },
}
const find = (list, q) => list.filter((x) => words(`${x.title} ${x.alt}`).includes(words(q)))
const build = (platform, file, version, mb, needs, store) => ({ platform, url: file, version, sizeBytes: mb ? mb * 1e6 : null, needs, store })

export const data = {
  home: 'Дом на Лесной',
  people: [
    { handle: 'mira', name: 'Мира Ланская', img: 1027 },
    { handle: 'lev', name: 'Лев Орлов', img: 1005, grants: { cinema: 'member', wave: 'member' } },
    { handle: 'taya', name: 'Тая Венгер', img: 823, grants: { cinema: 'member', wave: 'admin' } },
    { handle: 'kdymov', name: 'Костя Дымов', img: 669, grants: { cinema: null, wave: 'member' } },
    { handle: 'asya', name: 'Ася Чернышёва-Белозерская', img: 996, grants: { cinema: 'member', wave: null } },
    { handle: 'nika', name: 'Ника Ланская', img: 1011, role: 'kid', age: 12, grants: { cinema: 'member', wave: 'member' } },
    { handle: 'roshchin', name: 'Павел Рощин', img: 883, grants: { cinema: 'member', wave: null } },
  ],
  site: { title: 'Блог Миры', publicUrl: 'https://mira.example', redirectUris: ['https://mira.example/callback'] },
  doing: [
    ['lev', 'cinema', 'Смотрит «Последний вагон»', { roomUrl: `${C}/watch/last-car?room=last-car`, appUrl: app('dalycinema', 'watch/last-car?room=last-car', C) }],
    ['roshchin', 'cinema', 'Смотрит «Последний вагон»', { roomUrl: `${C}/watch/last-car?room=last-car`, appUrl: app('dalycinema', 'watch/last-car?room=last-car', C) }],
    ['taya', 'wave', 'Слушает «Кухонный джаз»', { roomUrl: `${W}/jam/jazz`, appUrl: app('dalywave', 'jam/jazz', W) }],
    ['kdymov', 'wave', 'Слушает «Кухонный джаз»', { roomUrl: `${W}/jam/jazz`, appUrl: app('dalywave', 'jam/jazz', W) }],
    ['asya', 'cinema', 'Смотрит «Лес Кодама»', {}],
  ],
  notices: [
    ['cinema', { topic: 'episode', title: 'Вышла 8-я серия «Станции Сайто»', text: '«Обратный билет», 24 минуты', imageUrl: pic(220, 400, 225), key: 'saito-208', ...watch('saito', '208') }],
    ['wave', { topic: 'release', title: 'Новый альбом Идриса Вале', text: '«Колодцы и звёзды», 11 треков', imageUrl: pic(1016, 300, 300), key: 'vale-2', appUrl: app('dalywave', 'album/wells', W), webUrl: `${W}/album/wells` }],
    ['cinema', { topic: 'room', title: 'Лев зовёт посмотреть вместе', text: '«Последний вагон», идёт 41-я минута', key: 'room-last-car', urgent: true, appUrl: app('dalycinema', 'watch/last-car?room=last-car', C), webUrl: `${C}/watch/last-car?room=last-car` }],
  ],
  machines: [
    { name: 'Mac Studio дома', os: 'macOS 27', app: 'DalyCinema', followers: ['DalyWave'], home: true },
    { name: 'MacBook Air Миры', os: 'macOS 27', app: 'DalyCinema' },
    { name: 'Игровой компьютер', os: 'Windows 11' },
  ],
  cinema: (id) => ({
    manifest: {
      protocol: 1, kind: 'dalycinema', version: '1.2.0', publicUrl: C,
      builds: [
        build('mac', `${C}/downloads/DalyCinema.dmg`, '1.2.0', 64, 'macOS 15'), build('windows', `${C}/downloads/DalyCinema.exe`, '1.2.0', 82, 'Windows 10'),
        build('ios', 'https://apps.apple.com/app/dalycinema', '1.2.0', null, 'iOS 18', 'App Store'), build('android', `${C}/downloads/DalyCinema.apk`, '1.2.0', 38, 'Android 10'),
        build('appletv', 'https://apps.apple.com/app/dalycinema', '1.2.0', null, null, 'App Store'), build('androidtv', `${C}/downloads/DalyCinema-TV.apk`, '1.2.0', 36),
      ],
      health: [{ id: 'server', name: 'Сервер', state: 'ok' }, { id: 'db', name: 'База', state: 'ok' }, { id: 'video', name: 'Раздача видео', state: 'ok' }],
      load: { cpu: .06, memoryBytes: 1.1 * GB, uptimeMs: 41 * 86400_000 },
      disks: [{ name: 'Медиатека', path: '/srv/media', volume: 'media-1', totalBytes: 16 * TB, freeBytes: 2.1 * TB, ownBytes: 12.6 * TB }],
    },
    news: 'Вышла 8-я серия «Станции Сайто»',
    feed: [
      { id: 'saito-207', titleId: 'saito', kind: 'episode', title: 'Станция Сайто', line: '2 сезон, 7 серия', subtitle: 'Туннель без света', progress: .42, remainingMs: 14 * 60_000, updatedAt: ago(20),
        about: 'Мио идёт по путям в туннель, куда уезжает последний поезд, и впервые видит, где он останавливается.', stillUrl: pic(220), coverUrl: pic(220, 600, 900), ...watch('saito', '207') },
      { id: 'ash', titleId: 'ash', kind: 'movie', title: 'Пустыня Аш', line: 'Фильм, 2024', subtitle: 'Мира Солано', progress: .57, remainingMs: 67 * 60_000, updatedAt: ago(90),
        about: 'Караван переселенцев идёт через пустыню, которая каждую ночь меняет карту.', stillUrl: pic(184), coverUrl: pic(184, 600, 900), ...watch('ash') },
      { id: 'north-104', titleId: 'north', kind: 'episode', title: 'Северный свет', line: '1 сезон, 4 серия', subtitle: 'Тишина в эфире', progress: .38, remainingMs: 32 * 60_000, updatedAt: ago(260),
        about: 'Метеоролог на полярной станции замечает, что сияние каждую ночь повторяет один и тот же рисунок.', stillUrl: pic(1022), coverUrl: pic(1022, 600, 900), ...watch('north', '104') },
    ],
    rooms: [{ id: 'last-car', title: 'Последний вагон', state: 'идёт 41-я минута', people: [id('lev'), id('roshchin')], stillUrl: pic(1033), coverUrl: pic(1033, 600, 900),
      appUrl: app('dalycinema', 'watch/last-car?room=last-car', C), webUrl: `${C}/watch/last-car?room=last-car` }],
    search: (q) => find(titles, q).map((t) => ({ id: t.id, titleId: t.id, kind: t.kind, title: t.title, subtitle: t.subtitle, year: t.year, composer: t.composer,
      stillUrl: pic(t.img, 800, 450), coverUrl: pic(t.img, 300, 450), ...film(t.id) })),
  }),
  wave: (id) => ({
    manifest: {
      protocol: 1, kind: 'dalywave', version: '0.9.4', publicUrl: W,
      builds: [
        build('mac', `${W}/downloads/DalyWave.dmg`, '0.9.4', 48, 'macOS 15'), build('windows', `${W}/downloads/DalyWave.exe`, '0.9.4', 57, 'Windows 10'),
        build('linux', `${W}/downloads/DalyWave.AppImage`, '0.9.4', 61, 'AppImage'), build('ios', 'https://apps.apple.com/app/dalywave', '0.9.4', null, 'iOS 18', 'App Store'),
        build('android', `${W}/downloads/DalyWave.apk`, '0.9.4', 31, 'Android 10'), build('appletv', 'https://apps.apple.com/app/dalywave', '0.9.4', null, null, 'App Store'),
      ],
      health: [{ id: 'server', name: 'Сервер', state: 'ok' }, { id: 'db', name: 'База', state: 'ok' }, { id: 'ml', name: 'Анализ звука', state: 'ok' }],
      load: { cpu: .11, memoryBytes: 2.4 * GB, uptimeMs: 18 * 86400_000 },
      disks: [
        { name: 'Медиатека', path: '/srv/media', volume: 'media-1', totalBytes: 16 * TB, freeBytes: 2.1 * TB, ownBytes: 1.3 * TB },
        { name: 'Резервные копии', path: '/mnt/backup', volume: 'backup-1', totalBytes: 4 * TB, freeBytes: 3.1 * TB, ownBytes: .9 * TB },
      ],
    },
    news: 'Волна подстроилась под вечер',
    feed: [
      { id: 'wave', kind: 'wave', title: 'Моя волна', line: 'Тихий вечер', subtitle: '«Фонари над каналом» — Юки Танабэ', updatedAt: ago(0),
        about: 'Спокойные вещи, которые вы дослушиваете до конца, и немного нового рядом с ними.', stillUrl: pic(249), coverUrl: pic(249, 600, 600), appUrl: app('dalywave', 'wave', W), webUrl: W },
      { id: 'ost-saito', titleId: 'ost-saito', kind: 'album', title: 'Станция Сайто', line: 'Саундтрек, 18 треков', subtitle: 'Юки Танабэ', progress: .33, remaining: '12 треков', updatedAt: ago(110),
        about: 'Музыка к обоим сезонам: фортепиано, радиопомехи и шум ночного перрона.', stillUrl: pic(227), coverUrl: pic(227, 600, 600), ...listen('album', 'ost-saito') },
      { id: 'kitchen', kind: 'playlist', title: 'Воскресная кухня', line: 'Плейлист, 46 треков', subtitle: 'Собрали вы и Тая', progress: .32, remaining: '31 трек', updatedAt: ago(290),
        about: 'Под кофе, блины и долгие разговоры.', stillUrl: pic(766), coverUrl: pic(766, 600, 600), ...listen('playlist', 'kitchen') },
    ],
    rooms: [{ id: 'jazz', title: 'Кухонный джаз', state: 'играет «Медный чайник»', people: [id('taya'), id('kdymov')], stillUrl: pic(453), coverUrl: pic(453, 600, 600),
      appUrl: app('dalywave', 'jam/jazz', W), webUrl: `${W}/jam/jazz` }],
    search: (q) => find(music, q).map((t) => ({ id: t.id, titleId: t.kind === 'album' ? t.id : null, kind: t.kind, title: t.title, subtitle: t.subtitle, durationMs: t.ms,
      coverUrl: pic(t.img, 300, 300), ...listen(t.kind, t.id) })),
    soundtrack: (title, album) => {
      const found = Object.values(soundtracks).find((s) => s.id === album) ?? soundtracks[title]
      if (!found) return null
      const { img, tracks, ...rest } = found
      return { ...rest, coverUrl: pic(img, 600, 600), tracks: tracks.map(([t, s]) => ({ title: t, durationMs: s * 1000 })), ...listen('album', found.id) }
    },
  }),
}
