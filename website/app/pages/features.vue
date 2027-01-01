<script setup lang="ts">
// Forms take the whole width, and the rest are in pairs of about the same height.
const ORDER: Feature['id'][] = ['forms', 'spotlight', 'edge-tab', 'hotkey', 'automatic', 'conditional', 'languages', 'themes', 'mcp']
const features = ORDER.map(id => FEATURES.find(feature => feature.id === id)!)

useSeoMeta({ title: 'Features', description: 'Search from any app, fill in forms, keep snippets in several languages, and connect AI apps. See and try what Yadda does.' })

const others = [{
  title: 'Folders',
  text: 'Sort your snippets into folders. The search looks in all of them at once.',
  docs: 'organizing'
}, {
  title: 'Sharing',
  text: 'Save a snippet, a folder or everything as a file, and send it to someone else who uses Yadda.',
  docs: 'organizing'
}, {
  title: 'Backup',
  text: 'Yadda backs up to the folders you choose each time your snippets change, and keeps the last 14 days.',
  docs: 'your-data'
}, {
  title: 'Portable',
  text: 'Run it from a USB stick or a locked-down PC, with everything in one folder.',
  docs: 'install'
}, {
  title: 'Paste or type',
  text: 'If an app blocks pasting, Yadda can type the text instead.',
  docs: 'settings'
}, {
  title: 'Private',
  text: 'No account and no tracking. Your snippets are in a plain file on your own PC.',
  docs: 'privacy'
}]
</script>

<template>
  <div>
    <PageHero
      title="Features"
      description="What Yadda does, and how it works. Try the demos."
    />
    <UContainer class="pb-20 sm:pb-28">
      <div class="mt-10 sm:mt-12 grid grid-cols-1 lg:grid-cols-2 gap-4 sm:gap-5">
        <RevealIn
          v-for="feature in features"
          :key="feature.id"
          :class="{ 'lg:col-span-2': feature.id === 'forms' }"
        >
          <FeatureBlock
            :feature="feature"
            class="h-full"
          />
        </RevealIn>
      </div>

      <section class="mt-16 sm:mt-24">
        <h2 class="headline text-3xl">
          And the rest
        </h2>
        <dl class="mt-8 grid sm:grid-cols-2 lg:grid-cols-3 gap-x-12 gap-y-8">
          <div
            v-for="other in others"
            :key="other.title"
          >
            <dt class="font-semibold">
              <ULink
                :to="`/docs#${other.docs}`"
                class="text-primary underline underline-offset-4"
              >
                {{ other.title }}
              </ULink>
            </dt>
            <dd class="mt-1 text-sm text-muted text-pretty">
              {{ other.text }}
            </dd>
          </div>
        </dl>
      </section>
    </UContainer>
  </div>
</template>
