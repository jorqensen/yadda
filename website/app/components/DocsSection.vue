<!-- A topic on the docs page. Its text is styled by the `guide` utility. -->
<script setup lang="ts">
defineProps<{ id: string, title: string }>()
</script>

<template>
  <section
    :id="id"
    :aria-labelledby="`${id}-title`"
    class="scroll-mt-20 not-first:pt-12 pb-12 not-last:border-b border-default"
  >
    <h2
      :id="`${id}-title`"
      class="headline text-3xl sm:text-4xl"
    >
      <a
        :href="`#${id}`"
        class="hover:underline decoration-yadda decoration-[0.08em] underline-offset-4"
      >{{ title }}</a>
    </h2>
    <div class="guide mt-5">
      <slot />
    </div>
  </section>
</template>
