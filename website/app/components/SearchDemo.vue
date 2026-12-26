<script setup lang="ts">
import type { CommandPaletteItem } from '@nuxt/ui'

const snippets = [
  { label: 'Thanks for reaching out', text: 'Thanks for getting in touch. I’ll look into it and get back to you today.' },
  { label: 'Order on its way', text: 'Good news: your order left us this morning and should be with you within two working days.' },
  { label: 'Meeting follow-up', text: 'Thanks for the talk today. As agreed, I’ll send the updated plan by Friday.' },
  { label: 'Office address', text: 'Example Street 1, 1234 Town' },
  { label: 'Signature', text: 'Best regards,\nSam Carter' }
]

const message = ref('Hi Anna,\n\n')
const open = ref(true)
const inserted = ref('')

const field = useTemplateRef('field')
const popup = useTemplateRef('popup')
// Where the text goes: the caret from before the search took over.
let caret = message.value.length

const groups = [{
  id: 'snippets',
  items: snippets.map(({ label, text }) => ({
    label,
    description: text,
    icon: 'i-lucide-file-text',
    onSelect: () => insert(label, text)
  })) satisfies CommandPaletteItem[]
}]

function rememberCaret() {
  caret = field.value?.textareaRef?.selectionStart ?? message.value.length
}

async function focusMessage() {
  await nextTick()
  const textarea = field.value?.textareaRef
  textarea?.focus({ preventScroll: true })
  textarea?.setSelectionRange(caret, caret)
}

async function insert(label: string, text: string) {
  message.value = message.value.slice(0, caret) + text + message.value.slice(caret)
  caret += text.length
  inserted.value = `Inserted "${label}"`
  open.value = false
  await focusMessage()
}

async function openSearch() {
  inserted.value = ''
  open.value = true
  await nextTick()
  popup.value?.querySelector('input')?.focus({ preventScroll: true })
}

async function closeSearch() {
  open.value = false
  await focusMessage()
}
</script>

<template>
  <div class="relative">
    <div class="rounded-xl border-2 border-ink dark:border-accented bg-default overflow-hidden">
      <dl class="px-4 sm:px-6 text-sm">
        <div class="flex gap-4 py-3 border-b border-default">
          <dt class="w-14 text-muted">
            To
          </dt>
          <dd>Anna Berg</dd>
        </div>
        <div class="flex gap-4 py-3 border-b border-default">
          <dt class="w-14 text-muted">
            Subject
          </dt>
          <dd>Re: A question about my order</dd>
        </div>
      </dl>

      <UTextarea
        ref="field"
        v-model="message"
        aria-label="Message"
        variant="none"
        size="xl"
        :rows="14"
        class="w-full"
        :ui="{ base: 'px-4 sm:px-6 py-4 resize-none' }"
        @focus="open = false"
        @blur="rememberCaret"
      />

      <div class="flex items-center justify-between gap-4 px-4 sm:px-6 py-3 border-t border-default">
        <p
          aria-live="polite"
          class="text-sm text-muted"
        >
          {{ inserted || (open ? 'Pick one, or type to search.' : 'Put the cursor where the text should go.') }}
        </p>
        <UButton
          label="Open Yadda"
          :disabled="open"
          @click="openSearch"
        />
      </div>
    </div>

    <div
      v-if="open"
      ref="popup"
      class="absolute inset-x-3 top-40 sm:inset-x-0 sm:mx-auto sm:max-w-xl"
      @keydown.esc.stop="closeSearch"
    >
      <UCommandPalette
        :groups="groups"
        :autofocus="false"
        placeholder="Search snippets…"
        class="rounded-xl border border-accented bg-default dark:bg-muted shadow-xl shadow-ink/20"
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
