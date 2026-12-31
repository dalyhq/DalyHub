<script setup lang="ts">
import type { Invite, Person, Services } from '~/api/types'
import { api } from '~/api/client'
import { firstName } from '~/utils/text'

const route = useRoute()
const { t } = useI18n()
const ui = useUi()
const { act, busy } = useAct()
const { date, ago } = useFmt()
const { copy } = useCopy()
useHead({ title: () => t('adm.tabs.people') })
const { data, error, reload } = useData<{ items: Person[] }>('/admin/people', ['people'])
const { data: invites, reload: reloadInvites } = useData<{ items: Invite[] }>('/admin/invites', ['people'])
const services = useData<Services>('/admin/services', ['services']).data
const list = computed(() => services.value?.items ?? [])
const inviting = ref(false)
const opened = ref<string | null>(null)
const person = computed(() => data.value?.items.find(p => p.id === opened.value))
onMounted(() => { if (route.query.invite) { inviting.value = true; void navigateTo(route.path, { replace: true }) } })

type Level = 'none' | 'member' | 'admin'
const level = (p: Person, s: string): Level => (p.role === 'admin' ? 'admin' : p.grants[s] ?? 'none')
async function turn(p: Person, s: { id: string, title: string }) {
  if (p.role === 'admin') return ui.say(t('ppl.adminAll'))
  const order: Level[] = p.role === 'kid' ? ['none', 'member'] : ['none', 'member', 'admin']
  const now = order[(order.indexOf(level(p, s.id)) + 1) % order.length]!
  await act(async () => { await api.put(`/admin/people/${p.id}/grants/${s.id}`, { role: now === 'none' ? null : now }); await reload() }, `${firstName(p.name)}, ${s.title}: ${t(`ppl.said.${now}`)}`)
}
const role = (p: Person) => [p.disabled ? t('ppl.disabled') : t(`ppl.role.${p.role}`), p.maxAgeRating != null && `${p.maxAgeRating}+`]
const live = computed(() => invites.value?.items.filter(i => i.usedCount < i.maxUses && (!i.expiresAt || new Date(i.expiresAt) > new Date())) ?? [])
const drop = (i: Invite) => act(async () => { await api.del(`/admin/invites/${i.id}`); await reloadInvites() })
</script>
<template>
  <section class="admin__main">
    <div class="admin__head"><h1>{{ $t('adm.tabs.people') }}</h1><button class="btn btn--main" @click="inviting = true"><Ic n="ph:user-plus" /><span>{{ $t('ppl.invite') }}</span></button></div>
    <Trouble v-if="error && !data" :of="error" @again="reload" />
    <template v-else-if="data">
      <div class="group matrix" :style="{ '--n': list.length }"><div class="mrow mrow--head"><span /><span v-for="s in list" :key="s.id"><AppIcon :kind="s.kind" :size="28" /><em class="cut">{{ s.title.replace(/^Daly(?=.)/, '') }}</em></span></div>
        <div v-for="p in data.items" :key="p.id" class="mrow" :data-off="p.disabled"><button class="who" @click="opened = p.id"><Face :of="p" :size="44" /><span><b class="cut">{{ p.name }}</b><small class="cut"><Dots :of="role(p)" /></small></span></button>
          <button v-for="s in list" :key="s.id" class="grant" :data-g="level(p, s.id)" :disabled="busy" :aria-label="`${p.name}, ${s.title}: ${$t(`ppl.level.${level(p, s.id)}`)}`" @click="turn(p, s)"><Ic v-if="level(p, s.id) !== 'admin'" :n="level(p, s.id) === 'none' ? 'ph:minus' : 'ph:check'" /><span>{{ $t(`ppl.level.${level(p, s.id)}`) }}</span></button></div></div>
      <p class="foot">{{ $t('ppl.hint') }}</p>
      <template v-if="live.length"><h2 class="sub">{{ $t('ppl.invites') }}</h2>
        <div class="group"><div v-for="i in live" :key="i.id" class="line"><span class="line__t"><b class="cut">{{ i.note || $t(`ppl.role.${i.assignRole}`) }}</b><span><Dots :of="[i.maxUses > 1 && $t('ppl.uses', { n: i.usedCount, of: i.maxUses }), i.expiresAt ? $t('ppl.until', { when: date(i.expiresAt) }) : ago(i.createdAt)]" /></span></span><button class="btn btn--s" @click="copy(i.url)">{{ $t('ppl.link') }}</button><button class="round round--s" :aria-label="$t('c.remove')" :disabled="busy" @click="drop(i)"><Ic n="ph:trash" /></button></div></div></template>
      <InviteDialog v-if="inviting" :services="list" @close="inviting = false; reloadInvites()" />
      <PersonDialog v-if="person" :key="person.id" :of="person" @close="opened = null" @changed="reload" />
    </template>
  </section>
</template>
