<!-- A page of its own, without the site's header and footer: the colors on the left and Yadda on the right. -->
<script setup lang="ts">
definePageMeta({ layout: false })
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

const examples = EXAMPLE_THEMES.map(example => ({
  label: example.name,
  versions: [example.light, example.dark].filter(version => !!version),
  onSelect: () => start(example)
}))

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
function goTo(color: ThemeColor) {
  const field = document.getElementById(`color-${color}`)
  field?.scrollIntoView({ block: 'center' })
  field?.focus({ preventScroll: true })
}
</script>

<template>
  <div class="flex flex-col min-h-dvh lg:h-dvh">
    <header class="flex flex-wrap items-center gap-x-4 gap-y-3 border-b border-default bg-panel px-4 py-3">
      <UButton
        to="/"
        icon="i-lucide-arrow-left"
        label="Back to website"
        color="neutral"
        variant="ghost"
        class="-ms-2"
      />
      <AppSymbol class="size-8 max-sm:hidden" />
      <h1 class="headline text-xl">
        Theme builder
      </h1>
      <div class="flex items-center gap-2 ms-auto">
        <UColorModeButton />
        <UButton
          icon="i-lucide-folder-open"
          label="Open"
          color="neutral"
          variant="outline"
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
          label="Download"
          @click="download"
        />
      </div>
    </header>

    <main class="flex flex-col lg:flex-row flex-1 min-h-0">
      <!-- Below the preview on small screens, where that would be out of sight. -->
      <div class="max-lg:order-last grid content-start gap-8 lg:w-96 shrink-0 lg:overflow-y-auto border-default lg:border-e p-5">
        <section class="grid gap-4">
          <UFormField label="Name">
            <UInput
              v-model="theme.name"
              maxlength="40"
              class="w-full"
            />
          </UFormField>
          <UDropdownMenu
            :items="examples"
            :content="{ align: 'start' }"
            :ui="{ content: 'w-(--reka-dropdown-menu-trigger-width) max-h-96' }"
          >
            <UButton
              label="Start from an example"
              trailing-icon="i-lucide-chevron-down"
              color="neutral"
              variant="outline"
              block
              class="justify-between"
            />
            <!-- The background and main color of each version it has. -->
            <template #item-leading="{ item }">
              <span class="flex w-12 h-6 shrink-0 rounded-sm ring ring-accented overflow-hidden">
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
            </template>
          </UDropdownMenu>
        </section>

        <section class="grid gap-4 border-t border-default pt-6">
          <OptionPicker
            v-model="picked"
            label="Version"
            :options="Object.keys(MODES)"
          />
          <!-- A theme needs at least one of them. -->
          <USwitch
            v-model="included[mode]"
            :label="`Include a ${mode} version`"
            :disabled="!included[other]"
          />
        </section>

        <template v-if="included[mode]">
          <section class="grid gap-3">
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
            <p class="text-sm text-muted">
              The colors below are filled in for you. Change the ones you like.
            </p>
          </section>
          <section
            v-for="group in MORE_COLORS"
            :key="group.title"
            class="grid gap-3"
          >
            <h2 class="font-semibold">
              {{ group.title }}
            </h2>
            <ThemeColorField
              v-for="color in group.colors"
              :id="`color-${color}`"
              :key="color"
              :label="COLOR_LABELS[color]"
              :color="palette[color]"
              :resettable="!!colors[color]"
              @change="setColor(color, $event)"
              @reset="resetColor(color)"
            />
          </section>
        </template>
      </div>

      <div class="flex flex-1 min-w-0 lg:overflow-y-auto bg-muted p-5 sm:p-10">
        <div class="w-full max-w-3xl m-auto">
          <ThemePreview
            :palette="palette"
            :class="{ 'opacity-40 pointer-events-none': !included[mode] }"
            @pick="goTo"
          />
          <p class="mt-6 text-center text-sm text-muted">
            {{ included[mode] ? 'Click anything in the preview to find its color.' : `This theme has no ${mode} version.` }}
          </p>
          <div
            v-if="included[mode] && problems.length"
            role="status"
            class="mt-6 rounded-lg bg-panel ring ring-default p-4 text-sm"
          >
            <p class="flex items-center gap-2 font-semibold">
              <UIcon
                name="i-lucide-triangle-alert"
                class="size-4"
              />
              Hard to read
            </p>
            <ul class="mt-1 list-disc ps-6 text-muted">
              <li
                v-for="problem in problems"
                :key="problem"
              >
                {{ problem }}
              </li>
            </ul>
          </div>
        </div>
      </div>
    </main>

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
