<script setup lang="ts">
useSeoMeta({ title: 'Changelog', description: 'What’s new in each version of Yadda, the snippet manager for Windows.' })

const items = RELEASES.map(release => ({
  ...release,
  value: release.version,
  date: release.date ?? 'Coming soon',
  title: release.version,
  icon: 'i-lucide-tag'
}))
</script>

<template>
  <div>
    <PageHero
      title="Changelog"
      description="What’s new in each version."
    />
    <UContainer class="py-12 sm:py-20">
      <UTimeline
        :items="items"
        :default-value="items[0]?.value"
        size="xl"
        class="max-w-3xl"
        :ui="{
          item: 'gap-4 sm:gap-8',
          indicator: 'group-data-[state=active]:bg-yadda group-data-[state=active]:text-ink',
          wrapper: 'pb-16',
          date: 'text-sm text-muted'
        }"
      >
        <template #title="{ item }">
          <h2
            :id="item.version"
            class="headline text-4xl sm:text-5xl mt-1 scroll-mt-24"
          >
            {{ item.title }}
          </h2>
        </template>
        <template #description="{ item }">
          <p class="mt-4 text-lg text-default">
            {{ item.summary }}
          </p>
          <dl class="mt-6 grid sm:grid-cols-2 gap-x-10 gap-y-6 text-base">
            <div
              v-for="change in item.changes"
              :key="change.title"
            >
              <dt class="font-semibold text-default">
                {{ change.title }}
              </dt>
              <dd class="mt-1 text-pretty">
                {{ change.text }}
              </dd>
            </div>
          </dl>
          <ULink
            v-if="item.date !== 'Coming soon'"
            :to="`${GITHUB_URL}/releases/tag/v${item.version}`"
            target="_blank"
            class="inline-block mt-6 text-base font-semibold text-primary underline underline-offset-4"
          >
            Technical details on GitHub
          </ULink>
        </template>
      </UTimeline>
    </UContainer>
  </div>
</template>
