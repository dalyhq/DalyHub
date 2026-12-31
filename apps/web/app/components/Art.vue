<script setup lang="ts">
import type { CardKind } from '~/api/types'

/** Музыка — обложка на своём же размытом фоне, кино — кадр: разницу видно до чтения подписи */
const props = defineProps<{ of: { kind: CardKind, coverUrl?: string | null, stillUrl?: string | null } }>()
const still = computed(() => props.of.stillUrl ?? props.of.coverUrl)
</script>
<template>
  <template v-if="of.kind === 'wave'"><img v-if="still" class="art art--dim" :src="still" alt="" loading="lazy"><span class="wavemark"><Glyph of="wave" /></span></template>
  <template v-else-if="isMusic(of.kind) && of.coverUrl"><img class="art art--blur" :src="of.coverUrl" alt="" loading="lazy"><img class="cover" :src="of.coverUrl" alt="" loading="lazy"></template>
  <img v-else-if="still" class="art" :src="still" alt="" loading="lazy">
  <span v-else class="art art--none"><Ic :n="isMusic(of.kind) ? 'ph:music-notes' : isFilm(of.kind) ? 'ph:film-slate' : 'ph:image'" /></span>
</template>
