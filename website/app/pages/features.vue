<script setup lang="ts">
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
    <UContainer class="py-16 sm:py-24">
      <div class="grid gap-20 sm:gap-28">
        <section
          v-for="feature in FEATURES"
          :id="feature.id"
          :key="feature.id"
          class="grid lg:grid-cols-[24rem_minmax(0,1fr)] gap-x-14 gap-y-8 items-center scroll-mt-24"
        >
          <div>
            <h2 class="headline text-3xl sm:text-4xl">
              {{ feature.title }}
            </h2>
            <p class="mt-4 text-lg text-pretty">
              {{ feature.summary }}
            </p>
            <ul class="mt-4 grid gap-2 list-disc ps-5 text-muted marker:text-dimmed">
              <li
                v-for="detail in feature.details"
                :key="detail"
              >
                {{ detail }}
              </li>
            </ul>
            <ULink
              :to="`/docs#${feature.docs}`"
              class="inline-block mt-5 font-semibold text-primary underline underline-offset-4"
            >
              {{ feature.title }} in the docs
            </ULink>
          </div>
          <FeatureDemo :id="feature.id" />
        </section>
      </div>

      <section class="mt-20 sm:mt-28">
        <h2 class="headline text-3xl sm:text-4xl">
          And the rest
        </h2>
        <dl class="mt-8 grid sm:grid-cols-2 lg:grid-cols-3 gap-x-12 gap-y-8">
          <div
            v-for="other in others"
            :key="other.title"
          >
            <dt class="text-lg font-semibold">
              <ULink
                :to="`/docs#${other.docs}`"
                class="text-primary underline underline-offset-4"
              >
                {{ other.title }}
              </ULink>
            </dt>
            <dd class="mt-1 text-muted text-pretty">
              {{ other.text }}
            </dd>
          </div>
        </dl>
      </section>
    </UContainer>
  </div>
</template>
