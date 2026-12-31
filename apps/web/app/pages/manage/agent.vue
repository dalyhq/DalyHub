<script setup lang="ts">
const { t } = useI18n()
useHead({ title: () => t('agent.title') })
</script>
<template>
  <section class="admin__main">
    <div class="admin__head"><h1>{{ $t('agent.title') }}</h1></div><p class="lead">{{ $t('agent.sharedLead') }}</p><Machines shared />
  </section>
</template>
