<script setup lang="ts">
import type { ResumeCard } from '~/api/types'
import { firstName, nb } from '~/utils/text'

const hub = useHub()
const room = useRoom()
const opener = useOpener()
const { t, locale } = useI18n()
const { act, busy } = useAct()
const { span, ago } = useFmt()
useHead({ title: () => t('nav.home') })

// Сервиса ещё нет — та же сцена, но честно пустая: блок с классом home--photos
const all = computed(() => room.only === 'all')
/** Сервис выбранной вкладки */
const mine = computed(() => (all.value ? null : room.home?.services.find(s => room.mine(s.id))))
const list = computed(() => room.home?.resume.filter(x => room.mine(x.serviceId)) ?? [])
const rooms = computed(() => room.home?.rooms.filter(x => room.mine(x.serviceId)) ?? [])
/** Сначала те, кто сейчас здесь */
const pals = computed(() => (room.home?.friends ?? []).filter(f => all.value || room.mine(f.presence?.serviceId)).sort((a, b) => Number(!!b.presence) - Number(!!a.presence)))
const key = (x: ResumeCard) => `${x.serviceId}/${x.id}`

// ─── Большой кадр ───
const focus = ref('')
const now = computed(() => list.value.find(x => key(x) === focus.value) ?? list.value[0] ?? null)
/** Кадр меняется, только когда новый уже загрузился: пустого фона между ними нет */
const seen = ref<string[]>([])
const shown = ref('')
watch(now, (x) => { if (x && !seen.value.includes(key(x))) seen.value.push(key(x)); if (x && loaded.has(key(x))) shown.value = key(x) }, { immediate: true })
const loaded = new Set<string>()
function came(x: ResumeCard) { loaded.add(key(x)); if (now.value && key(now.value) === key(x)) shown.value = key(x) }
const wide = (x: ResumeCard) => x.stillUrl ?? x.coverUrl
const square = (x: ResumeCard) => isMusic(x.kind) && !x.stillUrl

/** Длинное название — мельче: иначе оно занимает весь кадр */
const size = (title: string) => (title.length > 48 ? 's' : title.length > 22 ? 'm' : 'l')

const verb = (x: ResumeCard) => t(isMusic(x.kind) ? 'home.listen' : x.kind === 'memory' || x.kind === 'shared_album' ? 'home.look' : x.progress ? 'home.resume' : 'home.watch')
const left = (x: ResumeCard) => (x.remainingMs ? t('home.left', { n: span(x.remainingMs) }) : x.remaining ? t('home.more', { n: x.remaining }) : '')
const play = (x: ResumeCard) => opener.open(x)
const names = (people: { name: string }[], others: number) => {
  const who = people.map(p => firstName(p.name))
  return nb(new Intl.ListFormat(locale.value).format(others ? [...who, t('home.others', { n: others }, others)] : who))
}

// На телефоне полку листают пальцем, на компьютере — стрелками, как пультом
const row = useTemplateRef<HTMLElement>('row')
useEventListener(window, 'keydown', (e: KeyboardEvent) => {
  const at = document.activeElement
  if (!['ArrowLeft', 'ArrowRight', 'Enter'].includes(e.key) || e.metaKey || e.altKey || !(at === document.body || at?.closest('.card')) || !now.value) return
  if (e.key === 'Enter') { if (at === document.body) play(now.value); return }
  e.preventDefault()
  const i = list.value.indexOf(now.value) + (e.key === 'ArrowRight' ? 1 : -1)
  const next = list.value[Math.max(0, Math.min(list.value.length - 1, i))]!
  focus.value = key(next)
  const card = row.value?.children[list.value.indexOf(next)] as HTMLElement | undefined
  if (at !== document.body) card?.focus({ preventScroll: true })
  card?.scrollIntoView({ inline: 'center', block: 'nearest', behavior: 'smooth' })
})
const hide = (on: boolean) => act(() => hub.hide(on), t(on ? 'me.hiddenOn' : 'me.hiddenOff'))
const news = (s: { news: string | null, late: boolean, status: string }) => (s.status === 'down' || s.late ? t('home.silent') : s.news ? nb(s.news) : t('home.open'))
</script>
<template>
  <main v-if="room.only === 'photos' && !room.has('photos')" class="home home--photos">
    <section class="hero" aria-label="DalyPhotos">
      <div class="hero__art"><img src="/img/photos.webp" data-on="true" alt=""></div>
      <div class="hero__text"><p class="from from--photos"><Glyph of="photos" /><span>{{ $t('home.soon') }}</span></p><h1>DalyPhotos</h1><p class="hero__about">{{ $t('home.photos') }}</p>
        <div v-if="hub.isAdmin" class="hero__go"><NuxtLink class="btn btn--main" to="/manage/services?connect=dalyphotos">{{ $t('home.prepare') }}</NuxtLink></div></div>
    </section>
  </main>
  <main v-else-if="!room.home" class="home"><Trouble v-if="room.error" class="note" :of="room.error" @again="room.reload" /><div v-else class="hero hero--wait" aria-busy="true" /></main>
  <main v-else class="home" :data-bare="!now">
    <section v-if="now" class="hero" :aria-label="$t('home.resumeShelf')">
      <div class="hero__art"><template v-for="x in list" :key="key(x)"><img v-if="seen.includes(key(x)) && wide(x)" :src="wide(x)!" :data-on="shown === key(x)" :class="{ 'hero--blur': square(x) }" alt="" @load="came(x)"></template></div>
      <img v-if="square(now) && now.coverUrl" class="hero__cover" :src="now.coverUrl" alt="">
      <div :key="key(now)" class="hero__text">
        <p :class="`from from--${room.brand(now.serviceId)}`"><Glyph :of="room.brand(now.serviceId)" /><span>{{ opener.service(now.serviceId)?.title ?? room.home.services.find(s => s.id === now!.serviceId)?.title }}</span></p>
        <h1 :data-size="size(now.title)">{{ nb(now.title) }}</h1>
        <p class="hero__line"><Dots :of="[now.line, now.subtitle]" /></p>
        <p v-if="now.about" class="hero__about">{{ nb(now.about) }}</p>
        <div class="hero__go">
          <button class="btn btn--main" @click="play(now)"><Ic n="ph:play-fill" /><span>{{ verb(now) }}</span></button>
          <button v-if="now.ost" class="btn" @click="opener.open(now.ost)"><Ic n="ph:music-notes" /><span>{{ $t('home.ost') }}</span></button>
          <button v-else-if="now.film" class="btn" @click="opener.open(now.film)"><Ic n="ph:film-slate" /><span>{{ $t('home.film') }}</span></button>
          <span v-if="left(now)" class="hero__left">{{ left(now) }}</span>
        </div>
      </div>
    </section>
    <section v-else class="shelf shelf--hello">
      <h1>{{ $t('home.hello', { name: firstName(hub.me!.name) }) }}</h1>
      <p class="lead">{{ $t(room.only === 'photos' ? 'home.nothingPhotos' : room.home.services.length ? 'home.nothing' : hub.isAdmin ? 'home.noServices' : 'home.noAccess') }}</p>
      <NuxtLink v-if="!room.home.services.length && hub.isAdmin" class="btn btn--main" to="/manage/services?connect=code"><Ic n="ph:plus" /><span>{{ $t('home.connect') }}</span></NuxtLink>
      <a v-else-if="mine" class="btn btn--main" :href="mine.url" target="_blank" rel="noopener"><span>{{ $t('home.openService', { name: mine.title }) }}</span><Ic n="ph:arrow-up-right" /></a>
    </section>

    <section v-if="list.length" class="shelf shelf--resume">
      <div class="shelf__head"><h2>{{ $t('home.resumeShelf') }}</h2>
        <a v-if="mine" class="link" :href="mine.url" target="_blank" rel="noopener">{{ $t('home.openService', { name: mine.title }) }}<Ic n="ph:arrow-up-right" /></a></div>
      <div ref="row" class="row">
        <button v-for="x in list" :key="key(x)" class="card" :aria-pressed="x === now" @click="x === now ? play(x) : (focus = key(x))">
          <span :class="`card__art card__art--${room.brand(x.serviceId)}`"><Art :of="x" /><i v-if="x.progress" :class="`prog prog--${room.brand(x.serviceId)}`"><b :style="{ width: `${x.progress * 100}%` }" /></i></span>
          <b class="cut">{{ nb(x.title) }}</b><span class="cut">{{ x.line || x.subtitle || '\u00a0' }}</span></button>
      </div>
    </section>

    <section v-if="rooms.length" class="shelf">
      <h2>{{ $t('home.together') }}</h2>
      <div class="rooms" :data-n="rooms.length">
        <article v-for="x in rooms" :key="x.serviceId + x.id" class="room">
          <img v-if="x.stillUrl ?? x.coverUrl" class="room__art" :src="(x.stillUrl ?? x.coverUrl)!" alt="" loading="lazy">
          <div class="room__body"><div class="faces"><Face v-for="p in x.people" :key="p.id" :of="p" /></div><h3>{{ nb(x.title) }}</h3>
            <p><Dots :of="[$t(room.brand(x.serviceId) === 'wave' ? 'home.listening' : 'home.watching', { who: names(x.people, x.others) }, x.people.length + x.others), x.state]" /></p></div>
          <button class="btn" @click="opener.open(x)">{{ $t(room.brand(x.serviceId) === 'wave' ? 'home.listenWith' : 'home.watchWith') }}</button>
        </article>
      </div>
    </section>

    <section class="shelf">
      <div class="shelf__head"><h2><NuxtLink to="/friends">{{ $t('friends.title') }}</NuxtLink></h2>
        <label class="priv"><span>{{ $t(hub.hidden ? 'me.hidden' : 'me.private') }}</span><Toggle :model-value="hub.hidden" :label="$t('me.private')" :disabled="busy" @update:model-value="hide" /></label></div>
      <div v-if="pals.length" class="row row--friends" :data-few="pals.length < 6">
        <component
          :is="f.presence?.roomUrl ? 'button' : 'div'" v-for="f in pals" :key="f.id" class="friend" :data-off="!f.presence"
          @click="f.presence?.roomUrl && opener.open({ serviceId: f.presence.serviceId, appUrl: f.presence.appUrl, webUrl: f.presence.roomUrl })">
          <span class="friend__face"><Face :of="f" :size="104" /><i v-if="f.presence" :class="`badge badge--${room.brand(f.presence.serviceId)}`"><Glyph :of="room.brand(f.presence.serviceId)" /></i></span>
          <b class="cut">{{ firstName(f.name) }}</b><span>{{ f.presence ? nb(f.presence.label) : f.lastSeenAt ? ago(f.lastSeenAt) : $t('home.unseen') }}</span></component>
      </div>
      <div v-else class="blank"><p>{{ $t(room.home.friends.length ? 'home.quiet' : 'home.alone') }}</p><NuxtLink v-if="!room.home.friends.length" class="btn btn--s" to="/friends">{{ $t('friends.call') }}</NuxtLink></div>
    </section>

    <section v-if="all && room.home.services.length" class="shelf">
      <h2>{{ $t('home.house') }}</h2>
      <div class="tiles">
        <a v-for="s in room.home.services" :key="s.id" class="tile" :href="s.url" target="_blank" rel="noopener"><span :class="`tile__art tile__art--${brandOf(s.kind)}`"><Glyph :of="brandOf(s.kind)" /></span><b class="cut">{{ s.title }}</b><span>{{ news(s) }}</span></a>
        <button v-if="!room.has('photos')" class="tile" @click="room.only = 'photos'"><span class="tile__art tile__art--photos"><Glyph of="photos" /></span><b>DalyPhotos</b><span>{{ $t('home.soon') }}</span></button>
      </div>
    </section>
  </main>
</template>
