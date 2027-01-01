<script setup lang="ts">
useSeoMeta({ title: 'Theme builder', description: 'Make your own light and dark theme for Yadda, the snippet manager for Windows. Pick the colors, see how they look and download the file.' })

const MODES = { Light: 'light', Dark: 'dark' } as const

const theme = ref({ ...copy(EXAMPLE_THEMES[0]!) as Required<ThemeFile>, name: 'My theme' })
/** A theme can have only one of them. The colors of the other are kept while it's off. */
const included = ref({ light: true, dark: true })
/** To see whether anything was changed since the last theme was opened. */
let opened = state()

const picked = ref<string>('Light')
const mode = computed(() => MODES[picked.value as keyof typeof MODES])
const other = computed(() => mode.value === 'light' ? 'dark' : 'light')
const colors = computed(() => theme.value[mode.value])
const palette = computed(() => toPalette(mode.value, colors.value))
const problems = computed(() => contrastProblems(palette.value))
const fileName = computed(() => themeFileName(theme.value.name))

const examples = EXAMPLE_THEMES.map(theme => ({
  theme,
  versions: [theme.light, theme.dark].filter(version => !!version)
}))

const colorGroups = MORE_COLORS.map(({ title, colors }) => ({ label: title, value: title, colors }))
const openGroups = ref<string[]>([])

const toast = useToast()
const fileInput = useTemplateRef('fileInput')
const downloaded = ref(false)

function copy<T>(value: T): T {
  return JSON.parse(JSON.stringify(value))
}

function state() {
  return JSON.stringify([theme.value, included.value])
}

function setColor(color: ThemeColor, value: string) {
  theme.value[mode.value][color] = value
}

function resetColor(color: ThemeColor) {
  theme.value[mode.value] = Object.fromEntries(Object.entries(colors.value).filter(([key]) => key !== color)) as ThemeColors
}

/** Starts from another theme. Changes to the last one can be brought back. */
function start(from: ThemeFile) {
  const [before, changed] = [state(), state() !== opened]
  theme.value = { ...theme.value, ...copy(from) }
  included.value = { light: !!from.light, dark: !!from.dark }
  if (!included.value[mode.value]) picked.value = from.light ? 'Light' : 'Dark'
  opened = state()
  if (!changed) return
  toast.add({
    title: `Started from ${from.name}`,
    color: 'neutral',
    actions: [{
      label: 'Undo',
      color: 'neutral',
      variant: 'outline',
      onClick: () => {
        [theme.value, included.value] = JSON.parse(before)
      }
    }]
  })
}

async function openFile(event: Event) {
  const input = event.target as HTMLInputElement
  const file = input.files?.[0]
  if (!file) return
  try {
    const read = parseTheme(await file.text())
    start({ ...read, name: read.name || file.name.replace(/\.json$/i, '') })
  } catch (e) {
    toast.add({ title: 'Couldn’t open the theme', description: (e as Error).message, color: 'error' })
  }
  // So the same file can be opened again.
  input.value = ''
}

function download() {
  const { name, light, dark } = theme.value
  const file: ThemeFile = { name: name.trim() || 'My theme' }
  if (included.value.light) file.light = light
  if (included.value.dark) file.dark = dark
  const url = URL.createObjectURL(new Blob([`${JSON.stringify(file, null, 2)}\n`], { type: 'application/json' }))
  const link = document.createElement('a')
  link.href = url
  link.download = fileName.value
  link.click()
  setTimeout(() => URL.revokeObjectURL(url), 1000)
  downloaded.value = true
}

/** Goes to a color that was clicked in the preview. */
async function goTo(color: ThemeColor) {
  const group = colorGroups.find(({ colors }) => colors.includes(color))?.value
  if (group && !openGroups.value.includes(group)) openGroups.value = [...openGroups.value, group]
  // The group's colors are on the page one frame after it opens.
  await nextTick()
  await new Promise(requestAnimationFrame)
  const field = document.getElementById(`color-${color}`)
  const opening = field?.closest('[data-slot=content]')?.getAnimations() ?? []
  await Promise.allSettled(opening.map(({ finished }) => finished))
  field?.scrollIntoView({ block: 'center' })
  field?.focus({ preventScroll: true })
}
</script>

<template>
  <div>
    <PageHero
      title="Theme builder"
      description="Pick the colors, see how they look, and save the file for Yadda."
    >
      <template #links>
        <UButton
          icon="i-lucide-folder-open"
          label="Open a theme"
          color="neutral"
          variant="outline"
          size="lg"
          @click="fileInput?.click()"
        />
        <input
          ref="fileInput"
          type="file"
          accept=".json,application/json"
          aria-label="Theme file"
          class="hidden"
          @change="openFile"
        >
        <UButton
          icon="i-lucide-download"
          label="Save theme"
          color="neutral"
          size="lg"
          @click="download"
        />
      </template>
    </PageHero>

    <UContainer class="pt-8 pb-20 sm:pb-28">
      <section aria-labelledby="examples-title">
        <h2
          id="examples-title"
          class="text-sm font-semibold"
        >
          Start from an example
        </h2>
        <ul class="mt-1 -mx-1.5 flex gap-1 overflow-x-auto">
          <li
            v-for="{ theme: example, versions } in examples"
            :key="example.name"
            class="shrink-0"
          >
            <UButton
              color="neutral"
              variant="ghost"
              class="flex-col items-start gap-1.5 p-1.5"
              @click="start(example)"
            >
              <!-- The background and main color of each version it has. -->
              <span class="flex h-10 w-17 overflow-hidden rounded-md ring ring-accented">
                <span
                  v-for="version in versions"
                  :key="version.background"
                  class="flex flex-1 items-center justify-center"
                  :style="{ backgroundColor: version.background }"
                >
                  <span
                    class="size-3.5 rounded-full"
                    :style="{ backgroundColor: version.primary }"
                  />
                </span>
              </span>
              <span class="text-xs whitespace-nowrap">{{ example.name }}</span>
            </UButton>
          </li>
        </ul>
      </section>

      <div class="mt-5 flex flex-col lg:flex-row lg:items-start gap-4 sm:gap-5">
        <!-- Below the preview on small screens, where that would be out of sight. -->
        <div class="max-lg:order-last lg:w-80 shrink-0 rounded-3xl bg-muted p-5 sm:p-6">
          <UFormField label="Name">
            <UInput
              v-model="theme.name"
              maxlength="40"
              size="lg"
              class="w-full"
            />
          </UFormField>

          <OptionPicker
            v-model="picked"
            label="Version"
            :options="Object.keys(MODES)"
            class="mt-6"
          />
          <!-- A theme needs at least one of them. -->
          <USwitch
            v-model="included[mode]"
            :label="`Include a ${mode} version`"
            :disabled="!included[other]"
            class="mt-4"
          />

          <template v-if="included[mode]">
            <section class="mt-7 grid gap-3">
              <h2 class="font-semibold">
                Main colors
              </h2>
              <ThemeColorField
                v-for="color in MAIN_COLORS"
                :id="`color-${color}`"
                :key="color"
                :label="COLOR_LABELS[color]"
                :color="palette[color]"
                @change="setColor(color, $event)"
              />
            </section>
            <p class="mt-7 text-sm text-muted">
              The other colors are filled in for you. Change the ones you like.
            </p>
            <UAccordion
              v-model="openGroups"
              type="multiple"
              :items="colorGroups"
              class="mt-1"
              :ui="{ trigger: 'py-3.5', body: 'grid gap-3 px-1 pt-1' }"
            >
              <template #body="{ item }">
                <ThemeColorField
                  v-for="color in item.colors"
                  :id="`color-${color}`"
                  :key="color"
                  :label="COLOR_LABELS[color]"
                  :color="palette[color]"
                  :resettable="!!colors[color]"
                  @change="setColor(color, $event)"
                  @reset="resetColor(color)"
                />
              </template>
            </UAccordion>
          </template>
        </div>

        <!-- Tinted with the theme's main color. Stays in view while the colors scroll. -->
        <div
          class="lg:sticky lg:top-20 flex-1 min-w-0 rounded-3xl px-4 py-8 sm:p-10"
          :style="{ backgroundColor: `color-mix(in oklab, ${palette.primary} 30%, var(--ui-bg-muted))` }"
        >
          <div class="w-full max-w-2xl m-auto">
            <ThemePreview
              :palette="palette"
              :class="{ 'opacity-40 pointer-events-none': !included[mode] }"
              @pick="goTo"
            />
            <p class="mt-5 text-center text-sm">
              {{ included[mode] ? 'Click anything in the preview to find its color.' : `This theme has no ${mode} version.` }}
            </p>
            <UAlert
              v-if="included[mode] && problems.length"
              role="status"
              color="neutral"
              variant="outline"
              icon="i-lucide-triangle-alert"
              title="Hard to read"
              class="mt-5 bg-panel"
            >
              <template #description>
                <ul class="list-disc ps-4">
                  <li
                    v-for="problem in problems"
                    :key="problem"
                  >
                    {{ problem }}
                  </li>
                </ul>
              </template>
            </UAlert>
          </div>
        </div>
      </div>
    </UContainer>

    <UModal
      v-model:open="downloaded"
      title="Use it in Yadda"
      :description="`${fileName} is in your downloads.`"
    >
      <template #body>
        <ol class="grid gap-2 list-decimal ps-5">
          <li>In Yadda, go to <b>Settings → Appearance</b> and choose <b>Open folder</b> next to <b>Custom themes</b>.</li>
          <li>Move the file into that folder.</li>
          <li>Go back to Yadda and pick your theme from the list.</li>
        </ol>
      </template>
    </UModal>
  </div>
</template>
