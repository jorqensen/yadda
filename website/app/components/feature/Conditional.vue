<script setup lang="ts">
const tone = ref('Friendly')
const gift = ref(true)
</script>

<template>
  <div class="grid gap-4">
    <p class="min-h-44 rounded-xl bg-panel ring ring-default shadow-panel px-6 py-8 sm:px-8 text-xl/10">
      <mark class="rounded-md bg-yadda text-ink px-2 py-0.5">{{ tone === 'Formal' ? 'Dear customer,' : 'Hi there!' }}</mark> Your order is on its way.
      <mark
        v-if="gift"
        class="rounded-md bg-yadda text-ink px-2 py-0.5 box-decoration-clone"
      >We’ve wrapped it as a gift.</mark>
    </p>
    <div class="flex flex-wrap items-center gap-x-6 gap-y-3">
      <OptionPicker
        v-model="tone"
        label="Tone"
        :options="['Friendly', 'Formal']"
      />
      <UCheckbox
        v-model="gift"
        label="Wrapped as a gift"
        :ui="{ indicator: 'bg-yadda text-ink' }"
      />
    </div>
  </div>
</template>
