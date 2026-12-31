<script setup lang="ts">
/** Вкладки раздела: слева уже разделы Хаба, поэтому свои лежат сверху */
const props = defineProps<{ of: { to: string, name: string, warn?: boolean }[], label: string }>()
const route = useRoute()
const box = useTemplateRef<HTMLElement>('box')
// Узкая полоса: текущая вкладка видна целиком
function show() {
  const tab = box.value?.querySelector<HTMLElement>('[aria-current=page]')
  if (box.value && tab && box.value.scrollWidth > box.value.clientWidth) box.value.scrollLeft = tab.offsetLeft - box.value.offsetLeft - 20
}
onMounted(show)
watch(() => [route.path, props.of.length], () => nextTick(show))
</script>
<template><nav ref="box" class="side" :aria-label="label"><NuxtLink v-for="x in of" :key="x.to" :to="x.to" :aria-current="route.path === x.to ? 'page' : 'false'"><span>{{ x.name }}</span><i v-if="x.warn" class="warn" :aria-label="$t('c.warn')" role="img" /></NuxtLink></nav></template>
