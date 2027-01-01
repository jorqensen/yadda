<!-- Slides its content into place the first time it's in view. Without JavaScript it's just there: see app.vue. -->
<script setup lang="ts">
const { delay = 0 } = defineProps<{ delay?: number }>()
</script>

<template>
  <Motion
    data-reveal
    :initial="{ opacity: 0, y: 28 }"
    :while-in-view="{ opacity: 1, y: 0 }"
    :in-view-options="{ once: true, amount: 0.15 }"
    :transition="{ duration: 0.5, delay, ease: [0.2, 0.8, 0.2, 1] }"
  >
    <slot />
  </Motion>
</template>
