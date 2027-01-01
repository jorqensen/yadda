<!-- The demo of a feature. -->
<script setup lang="ts">
defineProps<{ id: Feature['id'] }>()
</script>

<template>
  <FeatureSpotlight v-if="id === 'spotlight'" />
  <FeatureHotkey v-else-if="id === 'hotkey'" />
  <BlanksDemo v-else-if="id === 'forms'" />
  <FeatureAutomatic v-else-if="id === 'automatic'" />
  <FeatureConditional v-else-if="id === 'conditional'" />
  <FeatureLanguages v-else-if="id === 'languages'" />
  <FeatureThemes v-else-if="id === 'themes'" />
  <FeatureEdgeTab v-else-if="id === 'edge-tab'" />
  <FeatureMcp v-else />
</template>
