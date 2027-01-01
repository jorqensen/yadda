<!-- A feature on the Features page: what it is, its demo and the details. -->
<script setup lang="ts">
defineProps<{ feature: Feature }>()
</script>

<template>
  <section
    :id="feature.id"
    :aria-labelledby="`${feature.id}-title`"
    class="flex flex-col scroll-mt-20 rounded-3xl bg-muted p-5 sm:p-8"
  >
    <h2
      :id="`${feature.id}-title`"
      class="headline text-2xl"
    >
      {{ feature.title }}
    </h2>
    <p class="mt-2.5 max-w-xl text-pretty">
      {{ feature.summary }}
    </p>
    <div class="my-7">
      <FeatureDemo :id="feature.id" />
    </div>
    <ul class="mt-auto grid gap-1.5 list-disc ps-5 text-sm text-muted marker:text-dimmed">
      <li
        v-for="detail in feature.details"
        :key="detail"
      >
        {{ detail }}
      </li>
    </ul>
    <ULink
      :to="`/docs#${feature.docs}`"
      class="self-start mt-5 text-sm font-semibold text-primary underline underline-offset-4"
    >
      {{ feature.title }} in the docs
    </ULink>
  </section>
</template>
