<!-- The main features, one open at a time. Its demo is beside the list, or below its name on a small screen. -->
<script setup lang="ts">
const features = FEATURES.filter(feature => !feature.more)
const current = ref<Feature['id']>('forms')
const id = useId()
</script>

<template>
  <!-- The last row takes the height that's left, so the list stays together at the top. -->
  <div class="grid lg:grid-cols-[21rem_minmax(0,1fr)] lg:grid-rows-[repeat(7,auto)_1fr] gap-x-14 lg:min-h-128">
    <template
      v-for="feature in features"
      :key="feature.id"
    >
      <div
        class="lg:col-start-1 border-b border-default"
        :class="{ 'max-lg:border-b-0': feature.id === current }"
      >
        <h3>
          <button
            type="button"
            :aria-expanded="feature.id === current"
            :aria-controls="`${id}-${feature.id}`"
            class="flex items-center justify-between w-full py-3.5 text-start text-lg font-semibold cursor-pointer hover:text-primary"
            @click="current = feature.id"
          >
            {{ feature.title }}
            <UIcon
              name="i-lucide-chevron-down"
              class="size-5 text-muted lg:-rotate-90"
              :class="{ 'max-lg:rotate-180 lg:text-primary': feature.id === current }"
            />
          </button>
        </h3>
        <div
          v-show="feature.id === current"
          class="pb-5"
        >
          <p class="text-muted text-pretty">
            {{ feature.summary }}
          </p>
          <ULink
            :to="`/features#${feature.id}`"
            class="inline-block mt-2 font-semibold text-primary underline underline-offset-4"
          >
            More about {{ feature.id === 'mcp' ? 'AI apps' : feature.title.toLowerCase() }}
          </ULink>
        </div>
      </div>
      <div
        v-show="feature.id === current"
        :id="`${id}-${feature.id}`"
        class="max-lg:pb-8 lg:col-start-2 lg:row-start-1 lg:row-span-8"
      >
        <FeatureDemo :id="feature.id" />
      </div>
    </template>
  </div>
</template>
