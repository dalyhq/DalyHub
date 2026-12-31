<script setup lang="ts">
import type { Notice } from '~/api/types'
import { api } from '~/api/client'
import { nb } from '~/utils/text'

/** Сюда ведёт уведомление: открыть приложение без нажатия браузер не даст, поэтому здесь одна кнопка */
const { t } = useI18n()
const opener = useOpener()
const n = shallowRef<Notice | null>(null)
useHead({ title: () => n.value?.title ?? t('notes.title') })
api.get<Notice>(`/notifications/${encodeURIComponent(String((useRoute().params as { id: string }).id))}`).then((r) => {
  n.value = r
  void api.post('/notifications/read', { ids: [r.id] })
}, () => navigateTo('/notifications', { replace: true }))
</script>
<template>
  <main class="note"><template v-if="n"><img v-if="n.imageUrl" class="note__art" :src="n.imageUrl" alt=""><h1>{{ nb(n.title) }}</h1><p class="lead">{{ nb(n.text) }}</p>
    <button v-if="n.serviceId && n.webUrl" class="btn btn--main" @click="opener.open({ serviceId: n.serviceId, appUrl: n.appUrl, webUrl: n.webUrl })">{{ $t('home.look') }}</button>
    <NuxtLink class="link" to="/notifications">{{ $t('notes.all') }}</NuxtLink></template></main>
</template>
