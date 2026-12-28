<!-- A topic on the docs page. Its text is styled by the `guide` utility. -->
<script setup lang="ts">
defineProps<{ title: string }>()
</script>

<template>
  <section class="scroll-mt-20 not-first:pt-12 pb-12 not-last:border-b border-default">
    <h2 class="headline text-3xl sm:text-4xl">
      {{ title }}
    </h2>
    <div class="guide mt-5">
      <slot />
    </div>
  </section>
</template>
