<!-- A color in the theme builder, to pick or type. -->
<script setup lang="ts">
const { label, color } = defineProps<{
  id: string
  label: string
  color: string
  /** Whether it was picked, and can go back to the automatic one. */
  resettable?: boolean
}>()
const emit = defineEmits<{ change: [color: string], reset: [] }>()

function type(event: Event) {
  const input = event.target as HTMLInputElement
  const typed = parseColor(input.value)
  if (typed) emit('change', typed)
  // Also puts back the last color if this isn't one.
  input.value = typed ?? color
}
</script>

<template>
  <div class="flex items-center gap-3">
    <input
      :id="id"
      type="color"
      :value="color"
      class="size-9 shrink-0 cursor-pointer rounded-md ring ring-accented overflow-hidden [&::-webkit-color-swatch-wrapper]:p-0 [&::-webkit-color-swatch]:border-0 [&::-moz-color-swatch]:border-0 focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-primary"
      @input="emit('change', ($event.target as HTMLInputElement).value)"
    >
    <label
      :for="id"
      class="min-w-0 flex-1 text-sm"
    >{{ label }}</label>
    <UButton
      v-if="resettable"
      icon="i-lucide-undo-2"
      :aria-label="`Reset ${label.toLowerCase()}`"
      title="Reset"
      color="neutral"
      variant="ghost"
      size="sm"
      @click="emit('reset')"
    />
    <UInput
      :model-value="color"
      :aria-label="`${label} as a hex code`"
      spellcheck="false"
      class="w-24 shrink-0 font-mono"
      @change="type"
    />
  </div>
</template>
