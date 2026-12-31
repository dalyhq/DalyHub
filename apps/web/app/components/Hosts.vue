<script setup lang="ts">
import { AlertDialogCancel, AlertDialogContent, AlertDialogDescription, AlertDialogOverlay, AlertDialogPortal, AlertDialogRoot, AlertDialogTitle } from 'reka-ui'

/** Поверх любой страницы: сообщение внизу, «точно?» и вопрос, где открывать */
const ui = useUi()
const opener = useOpener()
const asking = computed({ get: () => !!opener.asking, set: (v) => { if (!v) opener.asking = null } })
const app = computed(() => opener.asking && opener.service(opener.asking.serviceId))
</script>
<template>
  <Modal v-if="opener.asking" v-model="asking" :title="$t('open.title', { app: app?.title ?? 'Daly' })">
    <p class="lead">{{ $t('open.lead') }}</p>
    <div class="ways">
      <button class="way" @click="opener.choose('app')"><AppIcon :kind="app?.kind ?? ''" :size="44" /><b>{{ $t('open.app') }}</b></button>
      <button class="way" @click="opener.choose('site')"><span class="ghosticon"><Ic n="ph:browser" /></span><b>{{ $t('open.site') }}</b></button>
    </div>
    <NuxtLink class="link" to="/apps" @click="asking = false">{{ $t('open.none') }}</NuxtLink>
  </Modal>
  <AlertDialogRoot :open="!!ui.question" @update:open="v => { if (!v) ui.reply(false) }">
    <AlertDialogPortal>
      <AlertDialogOverlay class="veil veil--ask">
        <AlertDialogContent class="dialog dialog--ask">
          <AlertDialogTitle as="h2">{{ ui.question?.title }}</AlertDialogTitle>
          <AlertDialogDescription as="p" class="lead">{{ ui.question?.text }}</AlertDialogDescription>
          <div class="btns">
            <!-- Не AlertDialogAction: он сначала закрывает окно, и вопрос получает «нет» раньше нажатия -->
            <button class="btn" :class="ui.question?.bad ? 'btn--bad' : 'btn--main'" @click="ui.reply(true)">{{ ui.question?.yes }}</button>
            <AlertDialogCancel class="btn" @click="ui.reply(false)">{{ $t('c.cancel') }}</AlertDialogCancel>
          </div>
        </AlertDialogContent>
      </AlertDialogOverlay>
    </AlertDialogPortal>
  </AlertDialogRoot>
  <div class="toast" role="status" :data-on="!!ui.toast"><span v-if="ui.toast">{{ ui.toast.text }}</span><button v-if="ui.toast?.action" @click="() => { ui.toast?.run?.(); ui.toast = null }">{{ ui.toast.action }}</button></div>
</template>
