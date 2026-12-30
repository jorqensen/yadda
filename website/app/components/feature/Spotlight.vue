<script setup lang="ts">
const spots = {
  'Center': 'left-1/2 top-[22%] -translate-x-1/2',
  'Text cursor': 'left-[42%] top-[52%]',
  'Mouse': 'left-[55%] top-[24%]'
}
const spot = ref('Center')
</script>

<template>
  <div class="grid gap-4">
    <MiniScreen>
      <MiniSearch
        class="absolute motion-safe:transition-all motion-safe:duration-200"
        :class="spots[spot as keyof typeof spots]"
      />
      <UIcon
        name="i-lucide-mouse-pointer-2"
        class="absolute left-[52%] top-[17%] size-5 text-highlighted"
      />
    </MiniScreen>
    <OptionPicker
      v-model="spot"
      label="Where the search opens"
      :options="Object.keys(spots)"
    />
  </div>
</template>
