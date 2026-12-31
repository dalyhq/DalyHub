<script setup lang="ts">
import type { Invite, Service } from '~/api/types'
import { api } from '~/api/client'

const props = defineProps<{ services: Service[] }>()
const emit = defineEmits<{ close: [] }>()
const open = computed({ get: () => true, set: () => emit('close') })
const { t } = useI18n()
const { act, busy } = useAct()
const role = ref<'member' | 'kid'>('member')
const age = ref(12)
const note = ref('')
const picked = reactive(new Set(props.services.filter(s => s.kind !== 'oidc_only').map(s => s.id)))
const made = shallowRef<Invite | null>(null)
async function make() {
  const r = await act(() => api.post<Invite>('/admin/invites', { role: role.value, maxAgeRating: role.value === 'kid' ? age.value : null, services: [...picked], maxUses: 1, days: 7, note: note.value.trim() || null }))
  if (r) made.value = r
}
const canShare = 'share' in navigator && /iPhone|iPad|Android/.test(navigator.userAgent)
const share = async () => { try { await navigator.share({ url: made.value!.url }) } catch { /* передумали */ } }
const flip = (id: string) => (picked.has(id) ? picked.delete(id) : picked.add(id))
</script>
<template>
  <Modal v-model="open" :title="$t(made ? 'inv.ready' : 'inv.title')">
    <template v-if="made"><p class="lead">{{ $t('inv.readyText') }}</p><Copy :text="made.url" /><div class="btns"><button v-if="canShare" class="btn btn--main" @click="share">{{ $t('friends.share') }}</button><button class="btn" :class="canShare ? '' : 'btn--main btn--wide'" @click="emit('close')">{{ $t('c.done') }}</button></div></template>
    <form v-else @submit.prevent="make">
      <Choice v-model="role" :label="$t('ppl.who')" :of="[{ id: 'member', name: t('ppl.role.member') }, { id: 'kid', name: t('ppl.role.kid') }]" />
      <div v-if="role === 'kid'" class="lab"><span>{{ $t('ppl.age') }}</span><Choice v-model="age" :label="$t('ppl.age')" :of="[0, 6, 12, 16].map(id => ({ id, name: `${id}+` }))" /></div>
      <div class="lab"><span>{{ $t('inv.opens') }}</span><ul class="ticks"><li v-for="s in services" :key="s.id"><AppIcon :kind="s.kind" :size="36" /><b class="cut">{{ s.title }}</b><Toggle :model-value="picked.has(s.id)" :label="s.title" @update:model-value="flip(s.id)" /></li></ul></div>
      <Field v-model="note" :label="$t('inv.note')" :placeholder="$t('inv.noteHint')" maxlength="60" />
      <button class="btn btn--main btn--wide" :disabled="busy">{{ $t('inv.make') }}</button></form>
  </Modal>
</template>
