<!-- A few choices side by side, for the demos. -->
<script setup lang="ts">
defineProps<{ label: string, options: string[] }>()
const picked = defineModel<string>({ required: true })
const id = useId()
</script>

<template>
  <URadioGroup
    v-model="picked"
    :items="options.map(option => ({ label: option, value: option }))"
    :aria-label="label"
    orientation="horizontal"
    variant="card"
    indicator="hidden"
    :ui="{
      fieldset: 'w-fit min-w-0 gap-1 rounded-lg bg-inverted/10 p-1',
      item: 'relative isolate min-h-9 items-center rounded-md border-0 px-3 py-0 cursor-pointer has-data-[state=checked]:*:*:text-inverted has-focus-visible:outline-2 has-focus-visible:outline-offset-2 has-focus-visible:outline-primary',
      container: 'h-auto',
      label: 'font-semibold'
    }"
  >
    <template #label="{ item }">
      <!-- Slides to the one that's picked. -->
      <Motion
        v-if="item.value === picked"
        as="span"
        :layout-id="id"
        :transition="{ type: 'spring', duration: 0.35, bounce: 0.15 }"
        class="absolute inset-0 -z-1 rounded-md bg-inverted"
      />
      {{ item.label }}
    </template>
  </URadioGroup>
</template>
