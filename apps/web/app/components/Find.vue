<script setup lang="ts">
import { DialogContent, DialogOverlay, DialogPortal, DialogRoot, DialogTitle } from 'reka-ui'
import type { FilmHit, Found, Hit } from '~/api/types'
import { api } from '~/api/client'
import { nb } from '~/utils/text'

type Media = Hit & { serviceId: string }
interface Command { id: string, title: string, sub: string, alt: string, icon: string, run: () => unknown }
type Row = { media: Media } | { command: Command }

const ui = useUi()
const hub = useHub()
const room = useRoom()
const opener = useOpener()
const { t } = useI18n()
const { act } = useAct()

// ─── Действия ───
const go = (to: string) => () => navigateTo(to)
const commands = computed<Command[]>(() => [
  { id: 'private', icon: hub.hidden ? 'ph:eye' : 'ph:eye-slash', run: () => act(() => hub.hide(!hub.hidden), t(hub.hidden ? 'me.hiddenOff' : 'me.hiddenOn')) },
  { id: 'tv', icon: 'ph:television-simple', run: go('/tv') },
  { id: 'apps', icon: 'ph:devices', run: go('/apps') },
  { id: 'friends', icon: 'ph:users', run: go('/friends') },
  { id: 'notes', icon: 'ph:bell', run: go('/notifications') },
  { id: 'me', icon: 'ph:user', run: go('/profile') },
  ...(hub.isAdmin
    ? [{ id: 'invite', icon: 'ph:user-plus', run: go('/manage/people?invite=1') }, { id: 'connect', icon: 'ph:plus', run: go('/manage/services?connect=code') },
        { id: 'services', icon: 'ph:stack', run: go('/manage/services') }, { id: 'agent', icon: 'ph:desktop-tower', run: go('/manage/agent') }, { id: 'storage', icon: 'ph:hard-drives', run: go('/manage/storage') }]
    : []),
].map(c => ({ ...c, title: t(`cmd.${c.id}.title`), sub: t(`cmd.${c.id}.sub`), alt: t(`cmd.${c.id}.alt`) })))

// ─── Ответ сервисов ───
const q = ref('')
const found = shallowRef<Found | null>(null)
const failed = ref(false)
let ask: AbortController | null = null
const search = useDebounceFn(async (text: string) => {
  ask?.abort()
  if (!text) { found.value = null; failed.value = false; return }
  const own = ask = new AbortController()
  try { found.value = await api.get<Found>(`/search?q=${encodeURIComponent(text)}`, own.signal); failed.value = false }
  catch { if (!own.signal.aborted) { found.value = null; failed.value = true } }
}, 160)
watch(() => q.value.trim(), (text) => { at.value = 0; void search(text) })

const recent = useLocalStorage<Media[]>('dh_recent', [])
const words = (s: string) => s.toLowerCase().replaceAll('ё', 'е')
const groups = computed<{ id: string, title: string, rows: Row[] }[]>(() => {
  const n = words(q.value.trim())
  const cmds = commands.value.filter(c => n.split(/\s+/).every(w => words(`${c.title} ${c.sub} ${c.alt}`).includes(w))).map(command => ({ command }))
  if (!n) {
    const known = recent.value.filter(x => room.home?.services.some(s => s.id === x.serviceId))
    return [{ id: 'recent', title: t('find.recent'), rows: known.map(media => ({ media })) }, { id: 'cmd', title: t('find.actions'), rows: cmds.slice(0, 5) }].filter(g => g.rows.length)
  }
  return [
    ...(found.value?.services ?? []).map(s => ({ id: s.serviceId, title: s.title, rows: s.items.slice(0, 5).map(x => ({ media: { ...x, serviceId: s.serviceId } })) })),
    { id: 'cmd', title: t('find.actions'), rows: cmds.slice(0, 5) },
  ].filter(g => g.rows.length)
})
const flat = computed(() => groups.value.flatMap(g => g.rows))
const at = ref(0)
const now = computed(() => flat.value[at.value] ?? null)
const order = (row: Row) => flat.value.indexOf(row)
/** Связка фильма и саундтрека — видна с обеих сторон */
const duet = (row: Row | null) => {
  const d = found.value?.duet
  if (!d || !row || !('media' in row)) return null
  const x = row.media
  return [d.film, d.ost].some(y => y.serviceId === x.serviceId && y.id === x.id) ? d : null
}

const phone = useMediaQuery('(max-width: 759px)')
const sheet = ref(false)
const pinning = shallowRef<FilmHit | null>(null)
function remember(x: Media) { recent.value = [x, ...recent.value.filter(y => y.id !== x.id || y.serviceId !== x.serviceId)].slice(0, 5) }
function run(row: Row | null) {
  if (!row) return
  ui.search = false
  if ('command' in row) return row.command.run()
  remember(row.media)
  opener.open(row.media)
}
function pick(row: Row) {
  at.value = order(row)
  if (!phone.value) return
  if (duet(row)) sheet.value = true
  else run(row)
}
function keys(e: KeyboardEvent) {
  const n = flat.value.length
  if (e.key === 'Enter') { e.preventDefault(); run(now.value) }
  else if (n && (e.key === 'ArrowDown' || e.key === 'ArrowUp')) {
    e.preventDefault()
    at.value = (at.value + (e.key === 'ArrowDown' ? 1 : n - 1)) % n
    nextTick(() => document.getElementById(`hit-${at.value}`)?.scrollIntoView({ block: 'nearest' }))
  }
}
const close = () => { ui.search = false }
</script>
<template>
  <DialogRoot :open="true" @update:open="close">
    <DialogPortal>
      <DialogOverlay class="veil veil--find">
        <DialogContent class="find" :aria-describedby="undefined">
          <DialogTitle class="sr-only">{{ $t('find.title') }}</DialogTitle>
          <div class="find__in"><Ic n="ph:magnifying-glass" />
            <input v-model="q" role="combobox" aria-expanded="true" aria-controls="hits" :aria-activedescendant="now ? `hit-${at}` : undefined" :placeholder="$t('find.hint')" :aria-label="$t('find.title')" autocomplete="off" spellcheck="false" maxlength="100" @keydown="keys">
            <button class="link" @click="close">{{ $t('c.cancel') }}</button></div>
          <div class="find__body">
            <div id="hits" class="hits" role="listbox" :aria-label="$t('find.title')">
              <div v-for="g in groups" :key="g.id" role="group" :aria-label="g.title"><h3>{{ g.title }}</h3>
                <button v-for="r in g.rows" :id="`hit-${order(r)}`" :key="'media' in r ? r.media.id : r.command.id" class="hit" role="option" :aria-selected="order(r) === at" tabindex="-1" @click="pick(r)" @dblclick="run(r)">
                  <template v-if="'command' in r"><span class="ghosticon"><Ic :n="r.command.icon" /></span><span class="line__t"><b class="cut">{{ r.command.title }}</b><span class="cut">{{ r.command.sub }}</span></span></template>
                  <template v-else><img v-if="r.media.stillUrl ?? r.media.coverUrl" :class="{ sq: isMusic(r.media.kind) }" :src="((isMusic(r.media.kind) ? r.media.coverUrl : r.media.stillUrl) ?? r.media.coverUrl ?? r.media.stillUrl)!" alt="">
                    <span v-else class="ghosticon"><Ic :n="isMusic(r.media.kind) ? 'ph:music-notes' : 'ph:film-slate'" /></span>
                    <span class="line__t"><b class="cut">{{ nb(r.media.title) }}</b><span class="cut">{{ r.media.subtitle }}</span></span>
                    <em v-if="duet(r)" class="tag"><Ic :n="isMusic(r.media.kind) ? 'ph:film-slate' : 'ph:music-notes'" /></em></template>
                </button></div>
              <p v-if="!groups.length" class="empty">{{ failed ? $t('err.offline') : found || !q.trim() ? $t('find.nothing', { q: q.trim() }) : '' }}</p>
              <p v-if="found?.late.length" class="empty">{{ $t('find.late', { who: found.late.map(id => room.home?.services.find(s => s.id === id)?.title ?? '').filter(Boolean).join(', ') }) }}</p>
            </div>
            <aside class="look">
              <Duo v-if="duet(now)" v-bind="duet(now)!" @open="close" @pin="pinning = duet(now)!.film" />
              <div v-else-if="now && 'command' in now" class="solo"><span class="ghosticon ghosticon--xl"><Ic :n="now.command.icon" /></span><h3>{{ now.command.title }}</h3><p>{{ now.command.sub }}</p><button class="btn btn--main" @click="run(now)">{{ $t(now.command.id !== 'private' ? 'find.run' : hub.hidden ? 'find.off' : 'find.on') }}</button></div>
              <div v-else-if="now" class="solo"><img v-if="now.media.stillUrl ?? now.media.coverUrl" :class="{ sq: isMusic(now.media.kind) }" :src="((isMusic(now.media.kind) ? now.media.coverUrl : now.media.stillUrl) ?? now.media.coverUrl ?? now.media.stillUrl)!" alt=""><h3>{{ nb(now.media.title) }}</h3><p>{{ now.media.subtitle }}</p>
                <button class="btn btn--main" @click="run(now)"><Ic n="ph:play-fill" /><span>{{ $t(isMusic(now.media.kind) ? 'home.listen' : isFilm(now.media.kind) ? 'home.watch' : 'home.look') }}</span></button>
                <button v-if="hub.isAdmin && isFilm(now.media.kind) && room.has('wave')" class="link" @click="pinning = now.media">{{ $t('ost.link') }}</button></div>
            </aside>
          </div>
          <div v-if="sheet && duet(now)" class="sheet" @click.self="sheet = false"><div class="sheet__in"><Duo v-bind="duet(now)!" @open="close" @pin="pinning = duet(now)!.film" /></div></div>
          <OstPicker v-if="pinning" :service-id="pinning.serviceId" :title-id="pinning.titleId ?? pinning.id" :title="pinning.title" @close="pinning = null" @done="search(q.trim())" />
        </DialogContent>
      </DialogOverlay>
    </DialogPortal>
  </DialogRoot>
</template>
