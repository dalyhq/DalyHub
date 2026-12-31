<script setup lang="ts">
import type { HubRole, Person } from '~/api/types'
import { api } from '~/api/client'

const props = defineProps<{ of: Person }>()
const emit = defineEmits<{ close: [], changed: [] }>()
const open = computed({ get: () => true, set: () => emit('close') })
const { t } = useI18n()
const hub = useHub()
const ui = useUi()
const { act, busy } = useAct()
const { ago } = useFmt()
const me = computed(() => props.of.id === hub.me?.id)
const path = `/admin/people/${props.of.id}`
const edit = (patch: { role?: HubRole, maxAgeRating?: number | null, disabled?: boolean }) => act(async () => { await api.patch(path, patch); emit('changed') })
async function role(r: HubRole) {
  if (r === 'admin' && !await ui.ask({ title: t('ppl.adminAsk', { name: props.of.name }), text: t('ppl.adminText'), yes: t('ppl.adminYes') })) return
  await edit({ role: r, ...(r === 'kid' && props.of.maxAgeRating == null && { maxAgeRating: 12 }) })
}
const link = ref('')
async function reset() { const r = await act(() => api.post<{ url: string }>(`${path}/reset`)); if (r) link.value = r.url }
async function remove() {
  if (await ui.ask({ title: t('ppl.removeAsk', { name: props.of.name }), text: t('ppl.removeText'), yes: t('c.remove'), bad: true })) await act(async () => { await api.del(path); emit('changed'); emit('close') })
}
</script>
<template>
  <Modal v-model="open" :title="of.name">
    <div class="who who--me"><Face :of="of" :size="72" /><div><span>@{{ of.handle }}</span><span v-if="of.email" class="cut">{{ of.email }}</span><span v-if="of.lastSeenAt">{{ $t('ppl.seen', { when: ago(of.lastSeenAt) }) }}</span></div></div>
    <div class="lab"><span>{{ $t('ppl.who') }}</span><Choice :model-value="of.role" :label="$t('ppl.who')" :of="(['member', 'kid', 'admin'] as const).map(id => ({ id, name: t(`ppl.role.${id}`) }))" @update:model-value="role" /></div>
    <div v-if="of.role !== 'admin'" class="lab"><span>{{ $t('ppl.age') }}</span><Choice :model-value="of.maxAgeRating ?? -1" :label="$t('ppl.age')" :of="[...(of.role === 'kid' ? [] : [{ id: -1, name: t('ppl.anyAge') }]), ...[0, 6, 12, 16].map(id => ({ id, name: `${id}+` }))]" @update:model-value="v => edit({ maxAgeRating: v < 0 ? null : v })" /></div>
    <div v-if="link" class="lab"><span>{{ $t('ppl.resetText') }}</span><Copy :text="link" /></div>
    <div class="btns"><button v-if="!link" class="btn btn--s" :disabled="busy" @click="reset">{{ $t('ppl.reset') }}</button>
      <template v-if="!me"><button class="btn btn--s" :disabled="busy" @click="edit({ disabled: !of.disabled })">{{ $t(of.disabled ? 'ppl.enable' : 'ppl.disable') }}</button><button class="btn btn--s btn--drop" :disabled="busy" @click="remove">{{ $t('c.remove') }}</button></template></div>
  </Modal>
</template>
