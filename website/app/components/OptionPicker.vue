<!-- A few choices side by side, for the demos. -->
<script setup lang="ts">
defineProps<{ label: string, options: string[] }>()
const picked = defineModel<string>({ required: true })
const name = useId()
</script>

<template>
  <fieldset class="flex flex-wrap gap-2">
    <legend class="sr-only">
      {{ label }}
    </legend>
    <label
      v-for="option in options"
      :key="option"
      class="rounded-md px-3 py-1.5 text-sm font-semibold ring ring-accented cursor-pointer hover:bg-elevated has-checked:bg-yadda has-checked:text-ink has-checked:ring-yadda has-focus-visible:outline-2 has-focus-visible:outline-offset-2 has-focus-visible:outline-primary"
    >
      <input
        v-model="picked"
        type="radio"
        :name="name"
        :value="option"
        class="sr-only"
      >
      {{ option }}
    </label>
  </fieldset>
</template>
