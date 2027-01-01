<!-- Yadda's search over an email. What you pick lands in the answer, like in any app. -->
<script setup lang="ts">
import type { CommandPaletteItem } from '@nuxt/ui'

const snippets = [
  { label: 'Order on its way', text: 'Good news: your order left us this morning and should be with you within two working days.' },
  { label: 'Sorry about the delay', text: 'I’m sorry, but your order is delayed. I’ll write to you as soon as it’s on its way.' },
  { label: 'Thanks for reaching out', text: 'Thanks for getting in touch. I’ll look into it and get back to you today.' },
  { label: 'Ask for the receipt', text: 'Could you send me a photo of your receipt?' },
  { label: 'Opening hours', text: 'We’re open Monday to Friday, from 9 to 17.' },
  { label: 'Signature', text: 'Best regards,\nSam Carter' }
]
/** What fits in the window. */
const MOST = 3

const search = ref('')
const open = ref(true)
const inserted = ref<string[]>([])
const result = ref('')
/** The snippet that Enter inserts. */
const highlighted = ref<string>()

const panel = useTemplateRef('panel')
const popup = useTemplateRef('popup')
const button = useTemplateRef('button')

const groups = [{
  id: 'snippets',
  items: snippets.map(({ label, text }) => ({
    label,
    description: text,
    onSelect: () => insert(text)
  })) satisfies CommandPaletteItem[]
}]

function letters(text: string) {
  return text.match(/\p{L}/gu)?.length ?? 0
}

function insert(text: string) {
  const typed = letters(search.value)
  inserted.value.push(text)
  result.value = typed
    ? `You typed ${typed} ${typed === 1 ? 'letter' : 'letters'}. Yadda wrote ${letters(text)}.`
    : `You typed nothing. Yadda wrote ${letters(text)} letters.`
  closeSearch()
}

function insertHighlighted() {
  const snippet = snippets.find(({ label }) => label === highlighted.value)
  if (snippet) insert(snippet.text)
}

async function closeSearch() {
  open.value = false
  await nextTick()
  button.value?.$el.focus({ preventScroll: true })
}

async function openSearch() {
  if (inserted.value.length >= MOST) inserted.value = []
  search.value = ''
  result.value = ''
  open.value = true
  await nextTick()
  popup.value?.querySelector('input')?.focus({ preventScroll: true })
}

// Types a search by itself once it's in view, unless someone is quicker.
const inView = useInView(panel, { once: true, amount: 0.5 })
const reducedMotion = useReducedMotion()
let taken = false

function take() {
  taken = true
}

watch(inView, async (visible) => {
  if (!visible) return
  for (const end of reducedMotion.value ? [5] : [1, 2, 3, 4, 5]) {
    if (!reducedMotion.value) await new Promise(resolve => setTimeout(resolve, end === 1 ? 700 : 130))
    if (taken) return
    search.value = 'order'.slice(0, end)
  }
})
onBeforeUnmount(take)
</script>

<template>
  <div
    ref="panel"
    class="light rounded-3xl bg-yadda text-ink p-3 sm:p-10"
    @pointerdown.capture="take"
    @keydown.capture="take"
  >
    <div class="relative mx-auto max-w-3xl">
      <AppWindow
        title="Re: Has my order been sent?"
        class="h-116"
      >
        <div class="px-5 sm:px-7 py-4 border-b border-default">
          <p class="font-semibold">
            Maya Lopez
          </p>
          <p class="text-muted">
            Hi, I ordered a lamp on Monday. Has it been sent yet?
          </p>
        </div>
        <div
          aria-live="polite"
          class="grow overflow-y-auto px-5 sm:px-7 py-5 space-y-4 text-pretty"
        >
          <p>Hi Maya,</p>
          <p
            v-for="(text, index) in inserted"
            :key="index"
            class="whitespace-pre-line"
          >
            <Motion
              as="span"
              :initial="{ backgroundColor: 'rgb(255 197 61 / 1)' }"
              :animate="{ backgroundColor: 'rgb(255 197 61 / 0)' }"
              :transition="{ duration: 1.2, delay: 0.5 }"
              class="rounded-sm box-decoration-clone py-0.5"
            >
              {{ text }}
            </Motion>
          </p>
        </div>
      </AppWindow>

      <AnimatePresence :initial="false">
        <Motion
          v-if="open"
          :initial="{ opacity: 0, scale: 0.96, y: 10 }"
          :animate="{ opacity: 1, scale: 1, y: 0 }"
          :exit="{ opacity: 0, scale: 0.98, y: 6, transition: { duration: 0.12 } }"
          :transition="{ type: 'spring', duration: 0.35, bounce: 0.25 }"
          class="absolute inset-x-3 top-47 sm:top-42 mx-auto max-w-lg"
        >
          <!-- The list would drop its selection when the mouse or focus leaves it, and then Enter does nothing. -->
          <div
            ref="popup"
            @keydown.esc.stop="closeSearch"
            @pointerleave.capture.stop
            @focusout.capture.stop
          >
            <UCommandPalette
              v-model:search-term="search"
              :groups="groups"
              :autofocus="false"
              placeholder="Search snippets…"
              class="max-h-68 rounded-xl bg-panel ring ring-accented shadow-popup"
              :ui="{
                item: 'items-center px-3 py-2 cursor-pointer data-highlighted:not-data-disabled:text-ink data-highlighted:not-data-disabled:before:bg-yadda transition-none before:transition-none',
                itemWrapper: 'flex-row items-baseline gap-3',
                itemLabel: 'shrink-0',
                itemLabelBase: 'text-default [&>mark]:bg-transparent [&>mark]:text-inherit [&>mark]:font-bold',
                itemDescription: 'text-xs group-data-highlighted:text-ink/75 [&>mark]:bg-transparent [&>mark]:text-inherit'
              }"
              @highlight="highlighted = ($event?.value as CommandPaletteItem | undefined)?.label"
            />
          </div>
        </Motion>
      </AnimatePresence>

      <div class="mt-4 flex flex-wrap items-center justify-between gap-3 min-h-9 px-1">
        <p
          aria-live="polite"
          class="font-semibold"
        >
          {{ result || 'Pick a snippet to answer Maya.' }}
        </p>
        <UButton
          ref="button"
          :label="open ? 'Insert it' : inserted.length >= MOST ? 'Start over' : 'Insert another'"
          :icon="open ? 'i-lucide-corner-down-left' : 'i-lucide-search'"
          :disabled="open && !highlighted"
          color="neutral"
          size="lg"
          @click="open ? insertHighlighted() : openSearch()"
        />
      </div>
    </div>
  </div>
</template>
