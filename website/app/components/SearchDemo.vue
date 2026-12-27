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
const SHOWN = snippets[1]!
const SHOWN_SEARCH = 'order'

const message = ref(START)
const search = ref('')
const open = ref(false)
/** What the bird says after an insert. */
const result = ref('')

/** True until the visitor takes over. Until then the message is a picture of a text box. */
const watching = ref(true)
const playing = ref(false)
/** The key held down in the playback. */
const pressed = ref<'hotkey' | 'enter' | number>()
/** The text the playback has just inserted. */
const fresh = ref('')

const step = computed(() => {
  if (!open.value) return 0
  return search.value && pressed.value !== SHOWN_SEARCH.length - 1 ? 2 : 1
})

const scene = useTemplateRef('scene')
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
  takeOver()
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

// The playback. It never takes focus, and stops as soon as the visitor does something.
let run = 0

function takeOver() {
  run++
  watching.value = false
  playing.value = false
  pressed.value = undefined
  fresh.value = ''
}

async function play() {
  takeOver()
  const id = run
  const pause = async (ms: number) => {
    await new Promise(resolve => setTimeout(resolve, ms))
    return id === run
  }

  watching.value = true
  playing.value = true
  message.value = START
  caret = START.length
  search.value = ''
  result.value = ''
  open.value = false
  if (!await pause(1100)) return

  pressed.value = 'hotkey'
  if (!await pause(260)) return
  open.value = true
  if (!await pause(240)) return
  pressed.value = undefined
  if (!await pause(900)) return

  for (let i = 0; i < SHOWN_SEARCH.length; i++) {
    pressed.value = i
    search.value = SHOWN_SEARCH.slice(0, i + 1)
    if (!await pause(110)) return
    pressed.value = undefined
    if (!await pause(90)) return
  }
  if (!await pause(1100)) return

  pressed.value = 'enter'
  if (!await pause(220)) return
  insert(SHOWN.text)
  fresh.value = SHOWN.text
  if (!await pause(200)) return
  pressed.value = undefined
  playing.value = false
}

let observer: IntersectionObserver | undefined

onMounted(() => {
  let started = matchMedia('(prefers-reduced-motion: reduce)').matches
  observer = new IntersectionObserver(([entry]) => {
    if (entry!.isIntersecting && !started && watching.value) {
      started = true
      play()
    }
  }, { threshold: 0.5 })
  observer.observe(scene.value!)
})

onBeforeUnmount(() => {
  run++
  observer?.disconnect()
})
</script>

<template>
  <div>
    <ol class="flex flex-col sm:flex-row sm:flex-wrap gap-x-10 gap-y-4 text-ink">
      <li
        class="flex items-center gap-3"
        :aria-current="step === 0 ? 'step' : undefined"
      >
        <KeyCap :pressed="pressed === 'hotkey'">
          Hotkey
        </KeyCap>
        <span :class="{ 'font-bold': step === 0 }">Open the search</span>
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
            v-for="(letter, index) in SHOWN_SEARCH"
            :key="index"
            :pressed="pressed === index"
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
        <KeyCap :pressed="pressed === 'enter'">
          Enter
        </KeyCap>
        <span :class="{ 'font-bold': step === 2 }">It’s in your email</span>
      </li>
    </ol>

    <!-- A Windows desktop, with an email being answered. -->
    <div
      ref="scene"
      class="relative mt-7 h-144 rounded-2xl bg-ink ring ring-ink dark:ring-accented overflow-hidden"
      @pointerdown="watching && takeOver()"
      @focusin="watching && takeOver()"
    >
      <div class="dark hidden lg:flex flex-col items-center absolute right-0 top-0 bottom-12 w-[36%] pt-20 px-8 text-center">
        <AppSymbol
          :talking="!!result"
          class="size-52 shrink-0"
        />
        <p
          :aria-live="watching ? 'off' : 'polite'"
          class="headline mt-12 text-2xl/7 text-default"
        >
          {{ result }}
        </p>
      </div>

      <AppWindow
        title="Re: Has my order been sent?"
        class="absolute inset-x-3 top-3 bottom-15 sm:inset-x-6 sm:top-6 sm:bottom-18 lg:right-auto lg:w-[62%]"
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

        <p
          v-if="watching"
          class="grow px-4 sm:px-6 py-4 text-base whitespace-pre-wrap cursor-text"
        >
          {{ fresh ? message.slice(0, caret - fresh.length) : message }}<span
            v-if="fresh"
            class="rounded-sm bg-yadda text-ink box-decoration-clone"
          >{{ fresh.trimEnd() }}</span>{{ fresh ? '\n\n' : '' }}<span
            v-show="!open"
            class="inline-block w-px h-[1.2em] -mb-1 bg-inverted motion-safe:animate-caret"
          />
        </p>
        <UTextarea
          v-else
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
        class="absolute inset-x-5 top-52 sm:top-44 sm:inset-x-0 sm:mx-auto sm:w-lg"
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

    <div class="mt-4 flex flex-wrap items-center justify-between gap-x-6 gap-y-2 min-h-8">
      <p
        v-show="result"
        :aria-live="watching ? 'off' : 'polite'"
        class="lg:hidden font-semibold"
      >
        {{ result }}
      </p>
      <UButton
        label="Try it yourself"
        size="lg"
        @click="openSearch"
      />
      <UButton
        label="Play it again"
        icon="i-lucide-rotate-ccw"
        color="neutral"
        variant="ghost"
        :disabled="playing"
        @click="play"
      />
    </div>
  </div>
</template>
