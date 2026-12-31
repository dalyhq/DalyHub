<script setup lang="ts">
import { nb } from '~/utils/text'

/** Перечисление через точку. При переносе строки точка не повисает ни в конце, ни в начале */
const props = defineProps<{ of: (string | number | null | undefined | false)[] }>()
const items = computed(() => props.of.filter(x => !!x).map(String))
</script>
<template><span class="bits"><span v-for="(x, i) in items" :key="i" class="bit">{{ nb(x) }}</span></span></template>
