<script setup lang="ts">
defineProps<{ n: string }>()
</script>
<template><Icon :name="n" class="ic" aria-hidden="true" /></template>
