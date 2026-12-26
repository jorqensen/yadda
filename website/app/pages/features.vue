<script setup lang="ts">
const description = 'A first outline. Each of these gets its own pictures and details.'

useSeoMeta({ title: 'Features', description: 'What Yadda does.' })

const features = [{
  title: 'Search from anywhere',
  description: 'The hotkey opens a search over whatever you’re working in. Type a few letters, press Enter, and you’re back where you were.'
}, {
  title: 'Blanks',
  description: 'Text, dates, lists, several choices or a checkbox. A small form asks for them and shows the finished text as you go.'
}, {
  title: 'Things that fill themselves in',
  description: 'Today’s date, the time, or whatever you copied last. You can also choose where the cursor ends up.'
}, {
  title: 'More than one language',
  description: 'Keep a snippet in several languages and pick one when you insert it.'
}, {
  title: 'Folders and themes',
  description: 'Sort your snippets into folders, and choose from light and dark themes.'
}, {
  title: 'Your choice of apps',
  description: 'Use the hotkey everywhere, only in some apps, or everywhere except in them.'
}]
</script>

<template>
  <UContainer class="pb-24">
    <UPageHeader
      title="Features"
      :description="description"
    />
    <dl>
      <div
        v-for="feature in features"
        :key="feature.title"
        class="grid md:grid-cols-2 gap-x-12 gap-y-2 py-8 border-t border-default"
      >
        <dt class="text-2xl font-semibold">
          {{ feature.title }}
        </dt>
        <dd class="text-lg text-muted text-pretty">
          {{ feature.description }}
        </dd>
      </div>
    </dl>
  </UContainer>
</template>
