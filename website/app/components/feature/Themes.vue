<script setup lang="ts">
// Some of the app's themes that have both a light and a dark version. From crates/app/src/ui/palette.rs.
const themes = {
  'Yadda': {
    light: { background: '#FFFCF7', text: '#211A14', accent: '#FFC53D', selected: '#FFC53D' },
    dark: { background: '#2A221B', text: '#FBF6EE', accent: '#FFC53D', selected: '#FFC53D' }
  },
  'Catppuccin': {
    light: { background: '#F3F5F8', text: '#4C4F69', accent: '#8839EF', selected: '#D3D7E0' },
    dark: { background: '#232335', text: '#CDD6F4', accent: '#CBA6F7', selected: '#363749' }
  },
  'Gruvbox': {
    light: { background: '#FCF4D2', text: '#3C3836', accent: '#AF3A03', selected: '#E6D6AB' },
    dark: { background: '#2C2B2A', text: '#EBDBB2', accent: '#FE8019', selected: '#45403D' }
  },
  'Rosé Pine': {
    light: { background: '#FFFCF8', text: '#464261', accent: '#D7827E', selected: '#E8E0DB' },
    dark: { background: '#24213A', text: '#E0DEF4', accent: '#EBBCBA', selected: '#38344F' }
  },
  'Solarized': {
    light: { background: '#FEF9EC', text: '#3F5259', accent: '#268BD2', selected: '#E6DFCA' },
    dark: { background: '#05323E', text: '#BAC5C3', accent: '#268BD2', selected: '#144653' }
  },
  'Tokyo Night': {
    light: { background: '#E9E9ED', text: '#343B58', accent: '#2E7DE9', selected: '#C8CBDA' },
    dark: { background: '#1F2130', text: '#C0CAF5', accent: '#7AA2F7', selected: '#2F3549' }
  }
}
const theme = ref('Yadda')
// Both are on the page, so it's right from the start in light and dark mode.
const versions = computed(() => {
  const { light, dark } = themes[theme.value as keyof typeof themes]
  const isYadda = theme.value === 'Yadda'
  return [
    { ...light, mode: 'dark:hidden', selectedText: light.text, match: isYadda ? light.text : light.accent },
    // Yadda's own selection is yellow, which needs dark text.
    { ...dark, mode: 'hidden dark:block', selectedText: isYadda ? light.text : dark.text, match: isYadda ? light.text : dark.accent }
  ]
})
</script>

<template>
  <div class="grid gap-4">
    <div
      v-for="version in versions"
      :key="version.mode"
      aria-hidden="true"
      class="rounded-xl ring ring-default shadow-panel overflow-hidden"
      :class="version.mode"
      :style="{ backgroundColor: version.background, color: version.text }"
    >
      <p class="flex items-center gap-3 px-5 h-14 border-b border-current/20">
        <UIcon
          name="i-lucide-search"
          class="size-5"
        />
        order
      </p>
      <div class="p-2">
        <p
          class="rounded-md px-3 py-2.5"
          :style="{ backgroundColor: version.selected, color: version.selectedText }"
        >
          <b :style="{ color: version.match }">Order</b> on its way
        </p>
        <p class="px-3 py-2.5">
          Thanks for your <b>order</b>
        </p>
        <p class="px-3 py-2.5">
          Change an <b>order</b>
        </p>
      </div>
    </div>
    <OptionPicker
      v-model="theme"
      label="Theme"
      :options="Object.keys(themes)"
    />
    <ULink
      to="/theme-builder"
      class="justify-self-start font-semibold text-primary underline underline-offset-4"
    >
      Make your own theme
    </ULink>
  </div>
</template>
