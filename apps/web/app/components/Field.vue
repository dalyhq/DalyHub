<script setup lang="ts">
const value = defineModel<string>({ required: true })
defineProps<{ label: string, hint?: string, error?: string | null }>()
defineOptions({ inheritAttrs: false })
</script>
<template>
  <label class="lab"><span>{{ label }}</span>
    <input v-model="value" class="field" :aria-invalid="!!error" v-bind="$attrs">
    <small v-if="error || hint" :data-bad="!!error">{{ error || hint }}</small></label>
</template>
