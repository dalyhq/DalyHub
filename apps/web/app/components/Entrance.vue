<script setup lang="ts">
/** Всё, что видно до входа: кадр и колонка с одним делом */
const hub = useHub()
</script>
<template>
  <main class="login"><img class="login__bg" src="/img/login.webp" alt="">
    <div class="login__box"><Mark class="login__mark" /><slot :home="hub.name" /></div></main>
</template>
