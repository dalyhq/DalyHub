/** Контракт с сервером. Полное описание — /api/openapi.json; меняется вместе с crates/server */
export type Kind = 'dalycinema' | 'dalywave' | 'dalyphotos' | 'oidc_only'
export type Platform = 'mac' | 'windows' | 'linux' | 'ios' | 'android' | 'appletv' | 'androidtv' | 'web'
export type CardKind = 'movie' | 'series' | 'episode' | 'anime' | 'book' | 'track' | 'album' | 'artist' | 'playlist' | 'wave' | 'memory' | 'shared_album' | 'other'
export type What = 'home' | 'friends' | 'notifications' | 'me' | 'agent' | 'services' | 'people' | 'all'
export type HubRole = 'admin' | 'member' | 'kid'
export type State = 'ok' | 'warn' | 'down' | 'off'
type Maybe<T> = T | null

export interface Quiet { from: string, to: string, zone?: string, offset?: number }
export interface Me {
  id: string, handle: string, name: string, email: Maybe<string>, emailVerified: boolean, avatarUrl: Maybe<string>, role: HubRole, lang: string
  maxAgeRating: Maybe<number>, hasPassword: boolean, notifyOff: string[], quietHours: Maybe<Quiet>, privateUntil: Maybe<string>, createdAt: string
}
export type Provider = 'google' | 'apple' | 'discord' | 'telegram' | 'twitch'
export interface Bootstrap {
  me: Maybe<Me>, home: Maybe<string>, setup: boolean, setupCode: boolean, openRegistration: boolean
  providers: Provider[], passkeys: boolean, unread: number, url: string, version: string
}
export interface Join { name: string, handle: string, email?: string, password?: string, invite?: string, lang?: string, setup?: { code?: string, home?: string } }
export interface Challenge { challengeId: string, options: unknown }

// ─── Гостиная ───
export interface Links { appUrl: Maybe<string>, webUrl: string }
export interface Track { title: string, durationMs: Maybe<number> }
export interface Ost extends Links {
  serviceId: string, id: string, title: string, artist: Maybe<string>, coverUrl: Maybe<string>, year: Maybe<number>, trackCount: Maybe<number>, durationMs: Maybe<number>
  tracks?: Track[], playlist?: boolean, confidence: number, pinned: boolean
}
export interface ResumeCard extends Links {
  serviceId: string, id: string, titleId: Maybe<string>, kind: CardKind, title: string, line: Maybe<string>, subtitle: Maybe<string>, about: Maybe<string>
  coverUrl: Maybe<string>, stillUrl: Maybe<string>, progress: Maybe<number>, remaining: Maybe<string>, remainingMs: Maybe<number>, updatedAt: string
  ost?: Maybe<Ost>, film?: Maybe<Links & { serviceId: string, title: string }>
}
export interface Face { id: string, name: string, avatarUrl: Maybe<string> }
export interface RoomCard extends Links { serviceId: string, id: string, title: string, state: Maybe<string>, people: Face[], others: number, coverUrl: Maybe<string>, stillUrl: Maybe<string> }
export interface Doing { serviceId: string, service: string, label: string, appUrl: Maybe<string>, roomUrl: Maybe<string> }
export interface Friend extends Face { handle: string, since: string, lastSeenAt: Maybe<string>, presence?: Maybe<Doing> }
export interface Friends { friends: Friend[], incoming: Friend[], outgoing: Friend[] }
export interface Tile { id: string, kind: Kind, title: string, accent: string, url: string, status: string, news: Maybe<string>, late: boolean }
export interface Home { resume: ResumeCard[], rooms: RoomCard[], friends: Friend[], services: Tile[] }

export interface Hit extends Links {
  id: string, kind: CardKind, title: string, subtitle: Maybe<string>, coverUrl: Maybe<string>, stillUrl: Maybe<string>, durationMs: Maybe<number>, titleId?: Maybe<string>
}
export type FilmHit = Hit & { serviceId: string }
export interface Found { services: { serviceId: string, kind: Kind, title: string, items: Hit[] }[], duet?: Maybe<{ film: FilmHit, ost: Ost }>, late: string[] }

export interface Build { platform: Platform, url: string, version: Maybe<string>, sizeBytes: Maybe<number>, store: Maybe<string>, needs: Maybe<string> }
export interface Apps { services: { serviceId: string, kind: Kind, title: string, accent: string, url: string, builds: Build[] }[], updatedAt: string }

// ─── Человек ───
export interface Security {
  hasPassword: boolean
  passkeys: { id: string, label: string, createdAt: string, lastUsedAt: Maybe<string> }[]
  identities: { id: string, provider: Provider, name: Maybe<string>, createdAt: string }[]
  sessions: { id: string, kind: 'web' | 'tv' | 'app', deviceName: Maybe<string>, platform: Maybe<string>, ipHint: Maybe<string>, createdAt: string, lastSeenAt: string, current: boolean }[]
}
export interface Notice extends Omit<Links, 'webUrl'> { webUrl: Maybe<string>, id: string, topic: string, title: string, text: string, service: Maybe<Kind>, serviceId: Maybe<string>, imageUrl: Maybe<string>, read: boolean, createdAt: string }
export interface Notices { items: Notice[], nextCursor: Maybe<string>, unread: number }
export interface Topic { topic: string, service: Maybe<Kind>, title: Maybe<string> }
export interface PushState { vapidKey: Maybe<string>, telegram: boolean, apns: boolean, devices: { id: string, kind: 'web' | 'telegram' | 'apns', label: string, current: boolean, lastError: Maybe<string>, createdAt: string }[] }
export interface MyApp { id: string, name: string, kind: string, url: Maybe<string>, scopes: string[], lastUsedAt: Maybe<string> }
export interface Machine {
  id: string, name: string, os: string, primary: boolean, shared: boolean, online: boolean, pingMs: Maybe<number>, hostApp: Maybe<string>, followers: string[], version: Maybe<string>
  homeNetwork: boolean, thisComputer: boolean, lastConnectedAt: Maybe<string>
}
export interface Agent { machines: Machine[], shared: Maybe<{ id: string, name: string, owner: string, online: boolean }> }
export interface Invited { name: string, avatarUrl: Maybe<string>, role: HubRole, maxAgeRating: Maybe<number>, services: { kind: Kind, title: string }[] }
export interface TvAsk { deviceName: string, platform: Maybe<string>, ipHint: Maybe<string>, expiresAt: string, services: { id: string, kind: Kind, title: string }[] }

// ─── Управление ───
export type Action = 'install' | 'update' | 'restart' | 'backup' | 'start' | 'stop'
export interface Task { kind?: Action | 'pair', step: Maybe<string>, error: Maybe<string>, message: Maybe<string>, startedAt: Maybe<string>, done?: boolean }
export interface Service {
  id: string, slug: string, kind: Kind, mode: 'managed' | 'paired' | 'external_oidc', title: string, accent: string, url: string, pendingUrl: Maybe<string>, internalUrl: Maybe<string>
  version: Maybe<string>, latestVersion: Maybe<string>, releaseNote: Maybe<string>, status: 'unknown' | 'ok' | 'warn' | 'down' | 'stopped' | 'installing', autoUpdate: boolean, task: Maybe<Task>
  health: { id: string, name: string, state: State, note: Maybe<string> }[], load: Maybe<{ cpu: Maybe<number>, memoryBytes: Maybe<number>, uptimeMs: Maybe<number> }>
  lastBackupAt: Maybe<string>, lastBackupBytes: Maybe<number>, lastSeenAt: Maybe<string>, createdAt: string, clientId: Maybe<string>, redirectUris: string[], mediaDir: Maybe<string>, port: Maybe<number>
}
export interface Services { items: Service[], docker: boolean, photosSlot: Maybe<{ publicUrl: string, mediaDir: string }> }
export interface Containers { parts: { role: string, running: boolean, healthy: Maybe<boolean>, startedAt: Maybe<string> }[], cpu: number, memoryBytes: number }
export interface DockerAbout { ready: boolean, trouble: Maybe<{ code: string, message: string }>, mediaDir: Maybe<string>, domain: Maybe<string>, host: string }
export interface PairCode { code: string, expiresAt: string, hubUrl: string }
export interface PairState { code: string, expiresAt: string, expired: boolean, service: Maybe<Service> }
export interface NewSite { id: string, issuer: string, clientId: string, clientSecret: string }
export interface Person extends Face { handle: string, email: Maybe<string>, role: HubRole, maxAgeRating: Maybe<number>, disabled: boolean, lastSeenAt: Maybe<string>, createdAt: string, grants: Record<string, 'member' | 'admin'> }
export interface Invite {
  id: string, code: string, url: string, assignRole: HubRole, maxAgeRating: Maybe<number>, allowedServices: string[], maxUses: number, usedCount: number, note: Maybe<string>
  createdAt: string, expiresAt: Maybe<string>
}
export interface Storage {
  disks: { id: string, name: string, path: Maybe<string>, totalBytes: number, freeBytes: number, warn: boolean, weeksLeft: Maybe<number>, parts: { serviceId: Maybe<string>, kind: string, name: string, bytes: number }[] }[]
  health: { id: 'login' | 'bridge' | 'backup' | 'cert' | 'disk', state: State, ms?: number, online?: number, total?: number, at?: Maybe<string>, name?: string, used?: number, freeBytes?: number, days?: Maybe<number> }[]
  version: string
}
export interface OstLink { serviceId: string, titleId: string, title: string, album: Maybe<string>, pinned: boolean, confidence: number }
