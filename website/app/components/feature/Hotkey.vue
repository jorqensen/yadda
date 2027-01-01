<script setup lang="ts">
const hotkeys = ['Ctrl Shift Alt Space', 'Alt Q', 'F8']
const hotkey = ref(hotkeys[0]!)
</script>

<template>
  <div class="grid gap-6">
    <p
      aria-live="polite"
      class="flex flex-wrap items-center gap-2 min-h-16"
    >
      <AnimatePresence :initial="false">
        <Motion
          v-for="(key, index) in hotkey.split(' ')"
          :key="`${hotkey} ${key}`"
          as="kbd"
          :initial="{ opacity: 0, y: -12 }"
          :animate="{ opacity: 1, y: 0 }"
          :transition="{ type: 'spring', duration: 0.4, bounce: 0.5, delay: index * 0.05 }"
          class="flex items-center h-13 min-w-13 justify-center rounded-lg bg-panel px-4 font-sans font-semibold ring ring-default shadow-key"
        >
          {{ key }}
        </Motion>
      </AnimatePresence>
    </p>
    <OptionPicker
      v-model="hotkey"
      label="Hotkey"
      :options="hotkeys"
    />
  </div>
</template>
