<script setup lang="ts">
import type { CommandPaletteItem } from '@nuxt/ui'

const snippets = [
  { label: 'Thanks for reaching out', text: 'Thanks for getting in touch. I’ll look into it and get back to you today.\n\n' },
  { label: 'Order on its way', text: 'Good news: your order left us this morning and should be with you within two working days.\n\n' },
  { label: 'Meeting follow-up', text: 'Thanks for the talk today. As agreed, I’ll send the updated plan by Friday.\n\n' },
  { label: 'Office address', text: 'Example Street 1, 1234 Town\n\n' },
  { label: 'Signature', text: 'Best regards,\nSam Carter' }
]

const START = 'Hi Anna,\n\n'
/** What the steps suggest typing. */
const SUGGESTED = 'order'

const message = ref(START)
const search = ref('')
const open = ref(false)
/** What the bird says after an insert. */
const result = ref('')

/** The step to do next. The last one stays once it's done. */
const step = computed(() => {
  if (open.value) return search.value ? 2 : 1
  return result.value ? 2 : 0
})

const prompt = computed(() => {
  if (open.value) return `Type “${SUGGESTED}” and press Enter.`
  return result.value || 'Your turn. Answer Anna without typing it all.'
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
</script>

<template>
  <div>
    <ol class="flex flex-col sm:flex-row sm:flex-wrap gap-x-10 gap-y-4 text-ink">
      <li :aria-current="step === 0 ? 'step' : undefined">
        <button
          type="button"
          class="flex items-center gap-3 cursor-pointer"
          @click="openSearch"
        >
          <KeyCap :pressed="open">
            Hotkey
          </KeyCap>
          <span :class="{ 'font-bold': step === 0 }">Open the search</span>
        </button>
      </li>
      <li
        class="flex items-center gap-3"
        :aria-current="step === 1 ? 'step' : undefined"
      >
        <span
          aria-hidden="true"
          class="flex gap-1.5"
        >
          <KeyCap
            v-for="(letter, index) in SUGGESTED"
            :key="index"
            :pressed="open && search.toLowerCase().startsWith(SUGGESTED.slice(0, index + 1))"
          >
            {{ letter }}
          </KeyCap>
        </span>
        <span :class="{ 'font-bold': step === 1 }">Type a little</span>
      </li>
      <li
        class="flex items-center gap-3"
        :aria-current="step === 2 ? 'step' : undefined"
      >
        <KeyCap>
          Enter
        </KeyCap>
        <span :class="{ 'font-bold': step === 2 }">It’s in your email</span>
      </li>
    </ol>

    <!-- A Windows desktop, with an email being answered. -->
    <div class="relative mt-7 h-144 rounded-2xl bg-ink ring ring-ink dark:ring-accented overflow-hidden">
      <!-- Beside the email, or below it on a small screen. -->
      <div class="dark absolute inset-x-0 bottom-12 h-32 lg:left-auto lg:top-0 lg:h-auto lg:w-[36%] flex flex-col items-center justify-center lg:justify-start gap-3 lg:gap-6 lg:pt-20 px-4 lg:px-8 text-center">
        <AppSymbol
          :talking="!!result"
          class="hidden lg:block size-52 shrink-0 lg:mb-4"
        />
        <p
          aria-live="polite"
          class="headline text-lg lg:text-2xl/7 text-default"
        >
          {{ prompt }}
        </p>
        <div
          v-if="!open"
          class="flex flex-wrap justify-center gap-2"
        >
          <UButton
            :label="result ? 'Insert another' : 'Press the hotkey'"
            size="lg"
            @click="openSearch"
          />
          <UButton
            v-if="result"
            label="Start over"
            color="neutral"
            variant="ghost"
            size="lg"
            @click="startOver"
          />
        </div>
      </div>

      <AppWindow
        title="Re: Has my order been sent?"
        class="absolute inset-x-3 top-3 bottom-44 sm:inset-x-6 sm:top-6 lg:bottom-18 lg:right-auto lg:w-[62%]"
      >
        <div class="flex gap-3 px-4 sm:px-6 py-4 border-b border-default text-sm">
          <UAvatar
            text="AB"
            size="md"
            class="shrink-0"
          />
          <div>
            <p class="font-semibold">
              Anna Berg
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
      </AppWindow>

      <div
        v-if="open"
        ref="popup"
        class="absolute inset-x-5 top-52 sm:top-44 sm:inset-x-0 sm:mx-auto sm:w-lg lg:right-auto lg:left-[32%] lg:-translate-x-1/2"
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

      <div
        aria-hidden="true"
        class="absolute inset-x-0 bottom-0 flex items-center justify-center gap-5 h-12 dark bg-elevated text-toned"
      >
        <span class="grid grid-cols-2 gap-0.5 *:size-2 *:bg-current">
          <span /><span /><span /><span />
        </span>
        <UIcon
          name="i-lucide-folder"
          class="size-5"
        />
        <UIcon
          name="i-lucide-globe"
          class="size-5"
        />
        <span class="relative flex text-white">
          <UIcon
            name="i-lucide-mail"
            class="size-5"
          />
          <span class="absolute inset-x-0.5 -bottom-2 h-0.5 rounded-full bg-yadda" />
        </span>
        <span class="absolute right-4 flex items-center gap-3 text-xs">
          <!-- branding/kit/logo/yadda-symbol-small-on-dark -->
          <svg
            viewBox="0 0 160 160"
            class="size-4 fill-yadda"
          >
            <path
              fill-rule="evenodd"
              d="M70 0V160H35A35 35 0 0 1 0 125V70A70 70 0 0 1 70 0ZM20 55a15 15 0 1 0 30 0a15 15 0 1 0 -30 0ZM90 0A70 70 0 0 1 160 70H90ZM90 90H130A40 40 0 0 1 90 130Z"
            />
          </svg>
          14:32
        </span>
      </div>
    </div>
  </div>
</template>
