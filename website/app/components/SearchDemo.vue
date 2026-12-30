<script setup lang="ts">
import type { CommandPaletteItem } from '@nuxt/ui'

const snippets = [
  { label: 'Thanks for reaching out', text: 'Thanks for getting in touch. I’ll look into it and get back to you today.\n\n' },
  { label: 'Order on its way', text: 'Good news: your order left us this morning and should be with you within two working days.\n\n' },
  { label: 'Meeting follow-up', text: 'Thanks for the talk today. As agreed, I’ll send the updated plan by Friday.\n\n' },
  { label: 'Office address', text: '20 Example Street, 3rd floor\n\n' },
  { label: 'Signature', text: 'Best regards,\nSam Carter' }
]

const START = 'Hi Maya,\n\n'

const message = ref(START)
const search = ref('')
const open = ref(false)
/** What the last insert saved. */
const result = ref('')

const hint = computed(() => {
  if (open.value) return 'Type “order” and press Enter.'
  return result.value || 'Try it: answer Maya without typing it all.'
})

const field = useTemplateRef('field')
const popup = useTemplateRef('popup')
// Where the text goes: the caret from before the search took over.
let caret = START.length

const groups = [{
  id: 'snippets',
  items: snippets.map(({ label, text }) => ({
    label,
    description: text,
    icon: 'i-lucide-file-text',
    onSelect: () => {
      insert(text)
      focusMessage()
    }
  })) satisfies CommandPaletteItem[]
}]

function countLetters(text: string) {
  return text.match(/\p{L}/gu)?.length ?? 0
}

function letters(text: string) {
  const count = countLetters(text)
  return `${count} ${count === 1 ? 'letter' : 'letters'}`
}

function insert(text: string) {
  message.value = message.value.slice(0, caret) + text + message.value.slice(caret)
  caret += text.length
  result.value = search.value
    ? `You typed ${letters(search.value)}. Yadda wrote ${countLetters(text)}.`
    : `You typed nothing. Yadda wrote ${letters(text)}.`
  open.value = false
}

function rememberCaret() {
  caret = field.value?.textareaRef?.selectionStart ?? message.value.length
}

async function focusMessage() {
  await nextTick()
  const textarea = field.value?.textareaRef
  textarea?.focus({ preventScroll: true })
  textarea?.setSelectionRange(caret, caret)
}

async function openSearch() {
  if (document.activeElement === field.value?.textareaRef) rememberCaret()
  search.value = ''
  result.value = ''
  open.value = true
  await nextTick()
  popup.value?.querySelector('input')?.focus({ preventScroll: true })
}

async function closeSearch() {
  open.value = false
  await focusMessage()
}

function startOver() {
  message.value = START
  caret = START.length
  result.value = ''
  focusMessage()
}

/** Yadda's own default hotkey works here too. */
function onKeydown(event: KeyboardEvent) {
  if (event.code !== 'Space' || !event.ctrlKey || !event.shiftKey || !event.altKey) return
  event.preventDefault()
  openSearch()
}

onMounted(() => window.addEventListener('keydown', onKeydown))
onBeforeUnmount(() => window.removeEventListener('keydown', onKeydown))
</script>

<template>
  <div class="relative">
    <AppWindow
      title="Re: Has my order been sent?"
      class="h-112 shadow-popup"
    >
      <div class="flex gap-3 px-4 sm:px-6 py-4 border-b border-default text-sm">
        <UAvatar
          text="ML"
          size="md"
          class="shrink-0"
        />
        <div>
          <p class="font-semibold">
            Maya Lopez
          </p>
          <p class="mt-0.5 text-muted">
            Hi, I ordered a lamp on Monday. Has it been sent yet?
          </p>
        </div>
      </div>

      <UTextarea
        ref="field"
        v-model="message"
        aria-label="Your answer"
        variant="none"
        class="grow w-full"
        :ui="{ base: 'h-full px-4 sm:px-6 py-4 text-base resize-none' }"
        @focus="open = false"
        @blur="rememberCaret"
      />

      <div class="flex flex-wrap items-center gap-x-4 gap-y-3 px-4 sm:px-6 py-4 border-t border-default">
        <UButton
          :label="result ? 'Insert another' : 'Open the search'"
          icon="i-lucide-search"
          size="lg"
          @click="openSearch"
        />
        <p
          aria-live="polite"
          class="grow"
        >
          {{ hint }}
        </p>
        <UButton
          v-if="result"
          label="Start over"
          color="neutral"
          variant="ghost"
          size="lg"
          @click="startOver"
        />
      </div>
    </AppWindow>

    <div
      v-if="open"
      ref="popup"
      class="absolute inset-x-4 top-32 sm:mx-auto sm:max-w-lg"
      @keydown.esc.stop="closeSearch"
    >
      <UCommandPalette
        v-model:search-term="search"
        :groups="groups"
        :autofocus="false"
        placeholder="Search snippets…"
        class="rounded-xl ring ring-accented bg-panel shadow-popup"
        :ui="{
          item: 'items-center px-2.5 py-2 data-highlighted:not-data-disabled:text-ink data-highlighted:not-data-disabled:before:bg-yadda transition-none before:transition-none',
          itemLeadingIcon: 'size-4 text-muted group-data-highlighted:not-group-data-disabled:text-ink transition-none',
          itemWrapper: 'flex-row items-baseline gap-3',
          itemLabel: 'shrink-0',
          itemLabelBase: 'text-default group-data-highlighted:text-ink [&>mark]:bg-transparent [&>mark]:text-inherit [&>mark]:font-bold',
          itemDescription: 'text-xs group-data-highlighted:text-ink/75 [&>mark]:bg-transparent [&>mark]:text-inherit',
          footer: 'flex justify-end gap-4 px-3 py-2 text-xs text-muted'
        }"
      >
        <template #footer>
          <span class="flex items-center gap-1.5"><UKbd
            value="enter"
            variant="soft"
          /> Insert</span>
          <span class="flex items-center gap-1.5"><UKbd
            value="Esc"
            variant="soft"
          /> Close</span>
        </template>
      </UCommandPalette>
    </div>
  </div>
</template>
