<script setup lang="ts">
const { t } = useI18n()
const tabs = computed(() => [
  { to: '/profile', name: t('me.tabs.me') }, { to: '/profile/security', name: t('me.tabs.security') }, { to: '/profile/notifications', name: t('me.tabs.notifications') },
  { to: '/profile/privacy', name: t('me.tabs.privacy') }, { to: '/profile/agent', name: t('me.tabs.agent') },
])
</script>
<template><main class="admin"><Tabs :of="tabs" :label="$t('me.title')" /><NuxtPage /></main></template>
