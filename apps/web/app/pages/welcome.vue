<script setup lang="ts">
import type { DockerAbout, Service, Services } from '~/api/types'
import { api } from '~/api/client'
// Хозяин уже есть: осталось подключить сервисы. Любой шаг можно пропустить, всё это есть и в «Управлении»
definePageMeta({ layout: 'bare' })
const { t } = useI18n()
const step = ref<'services' | 'ready'>('services')
useHead({ title: () => t(`first.${step.value}.title`) })
const { data, error, reload } = useData<Services>('/admin/services', ['services'])
useIntervalFn(() => { if (!document.hidden) void reload() }, 5000)
const list = computed(() => data.value?.items ?? [])
const connect = ref<'code' | 'docker' | null>(null)
const docker = shallowRef<DockerAbout | null>(null)
// Нет доступа к Docker — сервис можно только подключить кодом
onMounted(async () => { try { docker.value = await api.get<DockerAbout>('/admin/docker') } catch { /* останется код */ } })
const state = (s: Service) => s.task?.error ? t(`svc.failed.${s.task.kind}`) : s.task && !s.task.done && s.task.kind !== 'pair' ? t(`svc.doing.${s.task.kind}`) : t(`svc.st.${s.status === 'warn' && !s.version ? 'old' : s.status}`)
</script>
<template>
  <Entrance>
    <p class="login__step">{{ $t('first.step', { n: step === 'services' ? 2 : 3, of: 3 }) }}</p>
    <h1>{{ $t(`first.${step}.title`) }}</h1>
    <template v-if="step === 'services'">
      <p>{{ $t('first.services.text') }}</p>
      <div class="login__form">
        <Trouble v-if="error && !data" :of="error" @again="reload" />
        <ul v-if="list.length" class="group login__list"><li v-for="s in list" :key="s.id" class="line"><AppIcon :kind="s.kind" :size="40" /><span class="line__t"><b class="cut">{{ s.title }}</b><span>{{ state(s) }}</span></span></li></ul>
        <button class="btn btn--wide" :class="{ 'btn--main': !list.length }" @click="connect = docker?.ready ? 'docker' : 'code'"><Ic n="ph:plus" /><span>{{ $t(list.length ? 'first.services.more' : 'svc.connectTitle') }}</span></button>
        <button v-if="list.length" class="btn btn--main btn--wide" @click="step = 'ready'">{{ $t('first.next') }}</button>
        <button v-else class="link" @click="step = 'ready'">{{ $t('first.later') }}</button>
      </div>
      <ConnectDialog v-if="connect" :tab="connect" :slot-photos="data?.photosSlot" @close="connect = null; reload()" />
    </template>
    <template v-else>
      <p>{{ $t(list.length ? 'first.ready.text' : 'first.ready.empty') }}</p>
      <div class="login__form">
        <NuxtLink class="btn btn--main btn--wide" to="/">{{ $t('first.ready.open') }}</NuxtLink>
        <NuxtLink class="btn btn--wide" to="/manage/people?invite=1"><Ic n="ph:user-plus" /><span>{{ $t('first.ready.invite') }}</span></NuxtLink>
        <button class="link" @click="step = 'services'">{{ $t('first.back') }}</button>
      </div>
    </template>
  </Entrance>
</template>
