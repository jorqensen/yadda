<!-- Yadda in the theme builder's examples. -->
<script setup lang="ts">
const name = ref('Kanagawa')
const items = EXAMPLE_THEMES.map(theme => ({
  label: theme.name,
  value: theme.name,
  versions: [theme.light, theme.dark].filter(version => !!version)
}))

// Both are on the page, so it's right from the start in light and dark mode. Some themes have only one.
const versions = computed(() => {
  const { light, dark } = EXAMPLE_THEMES.find(theme => theme.name === name.value)!
  const palettes = [light && toPalette('light', light), dark && toPalette('dark', dark)]
  return [
    { mode: 'dark:hidden', palette: (palettes[0] ?? palettes[1])! },
    { mode: 'hidden dark:flex', palette: (palettes[1] ?? palettes[0])! }
  ]
})
</script>

<template>
  <div class="grid grid-cols-1 gap-6 lg:grid-cols-[14rem_minmax(0,1fr)] lg:gap-8">
    <URadioGroup
      v-model="name"
      :items="items"
      aria-label="Theme"
      variant="card"
      indicator="hidden"
      class="max-lg:order-last"
      :ui="{
        fieldset: 'grid grid-cols-[repeat(auto-fill,minmax(9rem,1fr))] gap-1 lg:grid-cols-1',
        item: 'items-center rounded-lg border-0 px-3 py-2 cursor-pointer has-data-[state=checked]:bg-elevated has-focus-visible:outline-2 has-focus-visible:outline-primary',
        container: 'h-auto',
        wrapper: 'items-start text-start',
        label: 'text-sm font-semibold'
      }"
    >
      <template #label="{ item }">
        <span class="flex items-center gap-3">
          <!-- The background and main color of each version it has. -->
          <span class="flex h-6 w-11 shrink-0 overflow-hidden rounded-sm ring ring-accented">
            <span
              v-for="version in item.versions"
              :key="version.background"
              class="flex flex-1 items-center justify-center"
              :style="{ backgroundColor: version.background }"
            >
              <span
                class="size-2.5 rounded-full"
                :style="{ backgroundColor: version.primary }"
              />
            </span>
          </span>
          {{ item.label }}
        </span>
      </template>
    </URadioGroup>

    <div
      v-for="version in versions"
      :key="version.mode"
      class="flex items-center rounded-3xl px-4 py-8 sm:p-10 motion-safe:transition-colors motion-safe:duration-300"
      :class="version.mode"
      :style="{ backgroundColor: version.palette.primary }"
    >
      <ThemePreview
        :palette="version.palette"
        class="pointer-events-none mx-auto w-full max-w-xl"
      />
    </div>
  </div>
</template>
