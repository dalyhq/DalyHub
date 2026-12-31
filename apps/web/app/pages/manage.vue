<script setup lang="ts">
import type { Storage } from '~/api/types'

const { t } = useI18n()
const { data } = useData<Storage>('/admin/storage', ['services'])
const room = useRoom()
const warn = computed(() => !!data.value && (data.value.disks.some(d => d.warn) || data.value.health.some(h => h.state === 'warn' || h.state === 'down')))
const tabs = computed(() => [
  { to: '/manage/services', name: t('adm.tabs.services') }, { to: '/manage/people', name: t('adm.tabs.people') }, { to: '/manage/agent', name: t('agent.title') },
  { to: '/manage/storage', name: t('adm.tabs.storage'), warn: warn.value }, ...(room.has('wave') && room.has('cinema') ? [{ to: '/manage/ost', name: t('adm.tabs.ost') }] : []),
])
</script>
<template><main class="admin"><Tabs :of="tabs" :label="$t('nav.manage')" /><NuxtPage /></main></template>
