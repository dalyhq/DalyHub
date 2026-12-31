// Пробный дом для разработки и снимков: `make demo` при запущенном `make server`.
// Поднимает поддельные DalyCinema и DalyWave с настоящим мостом, заводит вымышленных людей и подключает сервисы кодом.
// Повторный запуск безопасен: люди остаются, сервисы подключаются заново. Состояние меняется на ходу:
//   curl -X PUT localhost:8591/demo -d '{"manifest":{"publicUrl":"https://kino.lesnaya.example"}}'
import { mkdir } from 'node:fs/promises'
import { existsSync } from 'node:fs'
import { data } from './demo/home.mjs'

const HUB = process.env.HUB ?? 'http://127.0.0.1:8300'
const PASSWORD = 'лесная-гостиная'
const SHELF = new URL('../artifacts/demo/', import.meta.url).pathname
await mkdir(SHELF, { recursive: true })

// ─── Картинки: фотографии Lorem Picsum, один раз скачиваются в artifacts/ ───
async function picture(name) {
  const file = `${SHELF}${name}`
  if (!existsSync(file)) {
    const [, id, w, h] = name.match(/^(\d+)-(\d+)x(\d+)\.jpg$/) ?? []
    if (!id || +w > 2000 || +h > 2000) return null
    const res = await fetch(`https://picsum.photos/id/${id}/${w}/${h}`)
    if (!res.ok) return null
    await Bun.write(file, await res.arrayBuffer())
  }
  return Bun.file(file)
}

// ─── Хаб ───
const origin = (await (await fetch(`${HUB}/api/bootstrap`)).json()).url
async function api(cookie, method, path, body) {
  const raw = body instanceof Blob
  const res = await fetch(HUB + path, {
    method,
    headers: { origin, ...(cookie && { cookie }), ...(body && !raw && { 'content-type': 'application/json' }) },
    body: raw ? body : body && JSON.stringify(body),
    redirect: 'manual',
  })
  const text = await res.text()
  if (res.status >= 400) throw new Error(`${method} ${path}: ${res.status} ${text}`)
  return { json: text.startsWith('{') ? JSON.parse(text) : null, cookie: res.headers.get('set-cookie')?.split(';')[0], location: res.headers.get('location') }
}
async function person(p, invite) {
  try {
    return (await api(null, 'POST', '/api/auth/login', { login: p.handle, password: PASSWORD })).cookie
  } catch {
    const how = invite ? { invite: (await invite()).code } : { setup: { home: data.home, code: process.env.DALYHUB_SETUP_CODE } }
    const { cookie } = await api(null, 'POST', '/api/auth/register', { ...how, name: p.name, handle: p.handle, password: PASSWORD, lang: 'ru' })
    await api(cookie, 'PUT', '/api/me/avatar', await picture(`${p.img}-600x600.jpg`))
    return cookie
  }
}
const cookies = {}
const [mira, ...others] = data.people
cookies.mira = await person(mira)
for (const p of others) {
  cookies[p.handle] = await person(p, async () => (await api(cookies.mira, 'POST', '/api/admin/invites', { role: p.role, maxAgeRating: p.age, services: [] })).json)
}
const everyone = (await api(cookies.mira, 'GET', '/api/admin/people')).json.items
const id = (handle) => everyone.find((p) => p.handle === handle)?.id

// ─── Поддельные сервисы ───
const answers = { cinema: data.cinema(id), wave: data.wave(id) }
const tokens = {}
const serve = (name, port) => Bun.serve({
  port, hostname: '127.0.0.1',
  async fetch(req) {
    const { pathname, searchParams } = new URL(req.url)
    const own = answers[name]
    if (pathname.startsWith('/pictures/')) {
      const file = await picture(pathname.split('/').pop())
      return file ? new Response(file) : new Response(null, { status: 404 })
    }
    if (pathname === '/demo' && req.method === 'PUT') {
      for (const [k, v] of Object.entries(await req.json())) own[k] = Array.isArray(v) || typeof v !== 'object' ? v : { ...own[k], ...v }
      return Response.json(own.manifest)
    }
    if (own.sleep) await Bun.sleep(own.sleep)
    if (req.headers.get('authorization') !== `Bearer ${tokens[name]}`) return new Response(null, { status: 401 })
    const sub = searchParams.get('sub')
    switch (pathname.replace('/api/hub/v1/', '')) {
      case 'manifest': return Response.json(own.manifest)
      case 'feed': return Response.json({ news: own.news, items: sub === id('mira') ? own.feed : own.feed.slice(1, 3) })
      case 'rooms': return Response.json({ items: own.rooms })
      case 'search': return Response.json({ items: own.search(searchParams.get('q') ?? '') })
      case 'ost-lookup': return Response.json(own.soundtrack?.(searchParams.get('title') ?? '', searchParams.get('albumId')) ?? null)
      case 'people': return new Response(null, { status: 204 })
      default: return new Response(null, { status: 404 })
    }
  },
})
const ports = { cinema: 8591, wave: 8491 }
const clients = {}
for (const [name, port] of Object.entries(ports)) {
  serve(name, port)
  const { json: made } = await api(cookies.mira, 'POST', '/api/admin/services/pair-codes', {})
  const { json: r } = await api(null, 'POST', '/api/services/pair', { code: made.code, manifest: answers[name].manifest })
  tokens[name] = r.bridgeToken
  clients[name] = { id: r.serviceId, basic: `Basic ${btoa(`${r.oidcClientId}:${r.oidcClientSecret}`)}` }
  // Люди видят сервис по вымышленному домену, а живёт он здесь
  await api(cookies.mira, 'PATCH', `/api/admin/services/${r.serviceId}`, { internalUrl: `http://127.0.0.1:${port}` })
}
for (const p of others) {
  for (const [name, role] of Object.entries(p.grants)) {
    await api(cookies.mira, 'PUT', `/api/admin/people/${id(p.handle)}/grants/${clients[name].id}`, { role })
  }
}
const { json: list } = await api(cookies.mira, 'GET', '/api/admin/services')
if (!list.items.some((s) => s.kind === 'oidc_only')) {
  await api(cookies.mira, 'POST', '/api/admin/services/apps', data.site)
}

// ─── Живое: кто чем занят, уведомления, домашний агент ───
const bridge = (name, path, body) => fetch(`${HUB}/api/bridge/${path}`, {
  method: 'POST', headers: { authorization: `Bearer ${tokens[name]}`, 'content-type': 'application/json' }, body: JSON.stringify(body),
}).then(async (r) => { if (!r.ok) console.error(path, r.status, await r.text()); return r })
const presence = async () => {
  for (const [handle, name, label, room] of data.doing) await bridge(name, 'presence', { sub: id(handle), activity: { label, ...room } })
}
await presence()
setInterval(presence, 60_000)
for (const [name, note] of data.notices) await bridge(name, 'notify', { to: [id('mira')], ...note })

for (const m of data.machines) {
  const { json: r } = await api(cookies.mira, 'POST', '/api/agent/machines', { fingerprint: `демо-${m.name}`, name: m.name, os: m.os })
  if (!m.app) continue
  const ws = new WebSocket(`${HUB.replace('http', 'ws')}/api/agent/tunnel`, { headers: { authorization: `Bearer ${r.token}` } })
  ws.onopen = () => ws.send(JSON.stringify({ type: 'hello', protocol: 1, version: '0.1.0', hostApp: m.app, followers: m.followers ?? [], name: m.name, os: m.os,
    homeNetwork: !!m.home, thisComputer: false, atOnce: 8 }))
  ws.onclose = (e) => console.log(`агент «${m.name}»: соединение закрыто, ${e.code}`)
}
await Bun.write(`${SHELF}cookies.json`, JSON.stringify(cookies))
console.log(`Пробный дом готов: ${origin}\nВойти: mira (администратор), lev, taya, nika… Пароль у всех: ${PASSWORD}\nCookie для снимков — artifacts/demo/cookies.json. Остановить — Ctrl+C.`)
