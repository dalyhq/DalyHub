<script setup lang="ts">
import type { FilmHit, Ost } from '~/api/types'
import { clock, nb } from '~/utils/text'

/** Кадр и обложка — одна пара: фильм и его саундтрек */
const props = defineProps<{ film: FilmHit, ost: Ost }>()
const emit = defineEmits<{ open: [], pin: [] }>()
const hub = useHub()
const opener = useOpener()
const { t } = useI18n()
const { span } = useFmt()
function go(x: FilmHit | Ost) { emit('open'); opener.open(x) }
const facts = computed(() => [props.ost.artist, props.ost.trackCount && t('find.tracks', { n: props.ost.trackCount }, props.ost.trackCount), props.ost.durationMs && span(props.ost.durationMs)])
</script>
<template>
  <div class="duo">
    <div class="duo__film"><img v-if="film.stillUrl ?? film.coverUrl" :src="(film.stillUrl ?? film.coverUrl)!" alt=""></div>
    <img v-if="ost.coverUrl" class="duo__ost" :src="ost.coverUrl" alt="">
    <div class="duo__t"><h3>{{ nb(film.title) }}</h3><p>{{ film.subtitle }}</p></div>
    <div class="btns"><button class="btn btn--main" @click="go(film)"><Ic n="ph:play-fill" /><span>{{ $t('home.watch') }}</span></button><button class="btn" @click="go(ost)"><Ic n="ph:music-notes" /><span>{{ $t('home.ost') }}</span></button></div>
    <ol v-if="ost.tracks?.length" class="tracks"><li v-for="(x, i) in ost.tracks.slice(0, 4)" :key="i"><button @click="go(ost)"><i class="tn">{{ i + 1 }}</i><span class="cut">{{ nb(x.title) }}</span><em v-if="x.durationMs" class="tn">{{ clock(x.durationMs) }}</em></button></li></ol>
    <p class="hint"><Dots :of="facts" /></p>
    <button v-if="hub.isAdmin" class="link" @click="$emit('pin')">{{ $t('ost.other') }}</button>
  </div>
</template>
