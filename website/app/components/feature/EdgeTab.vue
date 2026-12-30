<script setup lang="ts">
const sides = {
  Left: 'left-0 top-1/2 -translate-y-1/2 h-14 w-7 rounded-r-lg',
  Top: 'top-0 left-1/2 -translate-x-1/2 h-7 w-14 rounded-b-lg',
  Right: 'right-0 top-1/2 -translate-y-1/2 h-14 w-7 rounded-l-lg'
}
const side = ref('Right')
const open = ref(false)
</script>

<template>
  <div class="grid gap-4">
    <MiniScreen>
      <button
        type="button"
        aria-label="Open the search"
        :aria-expanded="open"
        class="absolute flex items-center justify-center bg-yadda text-ink cursor-pointer hover:bg-primary-300 focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-primary"
        :class="sides[side as keyof typeof sides]"
        @click="open = !open"
      >
        <UIcon
          name="i-lucide-search"
          class="size-4"
        />
      </button>
      <MiniSearch
        v-if="open"
        class="absolute left-1/2 top-[22%] -translate-x-1/2"
      />
    </MiniScreen>
    <div class="flex flex-wrap items-center gap-x-4 gap-y-2">
      <OptionPicker
        v-model="side"
        label="Where the tab is"
        :options="Object.keys(sides)"
      />
      <span class="text-sm text-muted">Click the yellow tab.</span>
    </div>
  </div>
</template>
