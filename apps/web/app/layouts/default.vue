<script setup lang="ts">
import { DropdownMenuCheckboxItem, DropdownMenuContent, DropdownMenuItem, DropdownMenuPortal, DropdownMenuRoot, DropdownMenuTrigger } from 'reka-ui'

const hub = useHub()
const ui = useUi()
const live = useLive()
const route = useRoute()
const { t } = useI18n()
const { act } = useAct()
const room = useRoom()
live.connect()
const { y } = useWindowScroll()

// Непрочитанное и своё имя меняются и на других устройствах
onScopeDispose(live.bus.on((what) => { if (['me', 'notifications', 'all'].includes(what)) void hub.load() }))
let away = 0
useEventListener(document, 'visibilitychange', () => {
  if (document.hidden) away = Date.now()
  else if (away && Date.now() - away > 60_000) live.bus.emit('all')
})
useEventListener(window, 'keydown', (e: KeyboardEvent) => {
  if ((e.metaKey || e.ctrlKey) && e.code === 'KeyK') { e.preventDefault(); ui.search = !ui.search }
  else if (e.key === '/' && !(e.target as HTMLElement).closest('input, textarea, [role=dialog]')) { e.preventDefault(); ui.search = true }
})

const sections = computed(() => [
  { to: '/', name: t('nav.home'), icon: 'ph:house', on: 'ph:house-fill', now: route.path === '/' },
  { to: '/apps', name: t('nav.apps'), icon: 'ph:devices', on: 'ph:devices-fill', now: route.path === '/apps' },
  ...(hub.isAdmin ? [{ to: '/manage/services', name: t('nav.manage'), icon: 'ph:sliders-horizontal', on: 'ph:sliders-horizontal-fill', now: route.path.startsWith('/manage') }] : []),
])
const strip = useTemplateRef<HTMLElement>('strip')
async function pick(id: typeof room.only) {
  room.only = id
  if (route.path !== '/') return navigateTo('/')
  scrollTo(0, 0)
  await nextTick()
  // Узкий телефон: выбранный сервис виден целиком
  const on = strip.value?.querySelector<HTMLElement>('[aria-pressed=true]')
  if (strip.value && on && strip.value.scrollWidth > strip.value.clientWidth) strip.value.scrollLeft = on.offsetLeft - 60
}
const hide = (on: boolean) => act(() => hub.hide(on), t(on ? 'me.hiddenOn' : 'me.hiddenOff'))
const mac = /Mac|iPhone|iPad/.test(navigator.userAgent)
</script>
<template>
  <div>
    <header class="top" :data-over="y > 8">
      <NuxtLink class="brand" to="/" :aria-label="`DalyHub, ${$t('nav.home')}`" @click="room.only = 'all'"><Mark /><span>DalyHub</span></NuxtLink>
      <div v-if="room.brands.length > 1" ref="strip" class="only" role="group" :aria-label="$t('nav.service')">
        <button v-for="b in (['all', ...room.brands] as const)" :key="b" :class="`only--${b}`" :aria-pressed="route.path === '/' && room.only === b" @click="pick(b)"><Glyph v-if="b !== 'all'" :of="b" /><span>{{ $t(`only.${b}`) }}</span></button>
      </div>
      <span v-else />
      <div class="top__end">
        <button class="round" :aria-label="$t('find.title')" @click="ui.search = true"><Ic n="ph:magnifying-glass" /><kbd>{{ mac ? '⌘K' : 'Ctrl K' }}</kbd></button>
        <DropdownMenuRoot v-if="hub.me" :modal="false">
          <DropdownMenuTrigger class="me" :aria-label="$t('nav.me')"><Face :of="hub.me" :size="40" />
            <span v-if="hub.hidden" class="me__off"><Ic n="ph:eye-slash-fill" /></span><i v-else-if="hub.boot!.unread" class="me__new" /></DropdownMenuTrigger>
          <DropdownMenuPortal>
            <DropdownMenuContent class="menu" align="end" :side-offset="8" :collision-padding="12">
              <DropdownMenuItem as-child><NuxtLink class="menu__me" to="/profile"><Face :of="hub.me" :size="44" /><span><b>{{ hub.me.name }}</b><small>{{ $t('me.open') }}</small></span></NuxtLink></DropdownMenuItem>
              <DropdownMenuItem as-child><NuxtLink to="/notifications"><Ic n="ph:bell" /><span>{{ $t('notes.title') }}</span><em v-if="hub.boot!.unread" class="count tn">{{ hub.boot!.unread }}</em></NuxtLink></DropdownMenuItem>
              <DropdownMenuItem as-child><NuxtLink to="/friends"><Ic n="ph:users" /><span>{{ $t('friends.title') }}</span></NuxtLink></DropdownMenuItem>
              <DropdownMenuCheckboxItem :model-value="hub.hidden" @select.prevent @update:model-value="v => hide(v === true)"><Ic n="ph:eye-slash" /><span>{{ $t('me.private') }}</span><i class="switch" :aria-checked="hub.hidden"><i /></i></DropdownMenuCheckboxItem>
              <DropdownMenuItem as-child><NuxtLink to="/tv"><Ic n="ph:television-simple" /><span>{{ $t('tv.enter') }}</span></NuxtLink></DropdownMenuItem>
              <DropdownMenuItem v-if="hub.me.role === 'admin'" @select="hub.asMember = !hub.asMember; if (route.path.startsWith('/manage')) navigateTo('/')"><Ic n="ph:mask-happy" /><span>{{ $t(hub.asMember ? 'nav.asAdmin' : 'nav.asMember') }}</span></DropdownMenuItem>
              <DropdownMenuItem @select="hub.logout()"><Ic n="ph:sign-out" /><span>{{ $t('nav.logout') }}</span></DropdownMenuItem>
            </DropdownMenuContent>
          </DropdownMenuPortal>
        </DropdownMenuRoot>
      </div>
    </header>
    <nav class="rail" :aria-label="$t('nav.sections')">
      <NuxtLink v-for="s in sections" :key="s.to" :to="s.to" :aria-current="s.now ? 'page' : 'false'" @click="s.to === '/' && (room.only = 'all')"><Ic :n="s.now ? s.on : s.icon" /><span>{{ s.name }}</span></NuxtLink>
    </nav>
    <slot />
    <Find v-if="ui.search" />
  </div>
</template>
