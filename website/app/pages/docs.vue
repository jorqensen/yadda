<script setup lang="ts">
useSeoMeta({ title: 'Docs', description: 'How to use Yadda.' })

const topics = [{
  id: 'first-snippet',
  title: 'Your first snippet',
  description: 'Install Yadda, write a snippet and insert it.'
}, {
  id: 'forms',
  title: 'Forms and input',
  description: 'Add names, dates and choices that Yadda asks for.'
}, {
  id: 'automatic',
  title: 'Automatic text',
  description: 'Insert today’s date, the time or what you copied.'
}, {
  id: 'settings',
  title: 'Settings',
  description: 'Change the hotkey, the theme and how text is inserted.'
}, {
  id: 'your-data',
  title: 'Your data',
  description: 'Where snippets are stored, and how to back them up.'
}]

const links = topics.map(({ id, title }) => ({ label: title, to: `#${id}` }))
</script>

<template>
  <div>
    <PageHero
      title="Docs"
      description="These are the planned topics. The guides are written along with the first release."
    />
    <UContainer class="py-16 sm:py-20">
      <div class="grid lg:grid-cols-[14rem_1fr] gap-12">
        <UNavigationMenu
          :items="links"
          orientation="vertical"
          aria-label="Topics"
          class="hidden lg:block sticky top-24 self-start -ms-2.5"
        />
        <div>
          <section
            v-for="topic in topics"
            :id="topic.id"
            :key="topic.id"
            class="scroll-mt-20 not-first:pt-8 pb-8 not-last:border-b border-default"
          >
            <h2 class="text-2xl font-semibold">
              {{ topic.title }}
            </h2>
            <p class="mt-2 text-lg text-muted">
              {{ topic.description }}
            </p>
          </section>
        </div>
      </div>
    </UContainer>
  </div>
</template>
