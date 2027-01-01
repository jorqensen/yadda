<script setup lang="ts">
const name = ref('Maya')
const order = ref('1042')
const day = ref('Friday')
const carrier = ref('DHL')
const gift = ref(false)

const days = ['Monday', 'Tuesday', 'Wednesday', 'Thursday', 'Friday']
const carriers = ['DHL', 'FedEx', 'UPS']

/** The message in pieces. The ones with a label come from the form. */
const pieces = computed(() => [
  { text: 'Hi ' },
  { text: name.value, label: 'First name' },
  { text: ',\n\nThanks for order ' },
  { text: order.value, label: 'Order number' },
  { text: '. It ships on ' },
  { text: day.value, label: 'Ship day' },
  { text: ' with ' },
  { text: carrier.value, label: 'Carrier' },
  { text: '.' },
  ...(gift.value ? [{ text: ' ' }, { text: 'We’ve wrapped it as a gift.', label: 'Gift' }] : []),
  { text: '\n\nBest regards,\nSam Carter' }
])
</script>

<template>
  <div class="grid grid-cols-1 gap-5 lg:grid-cols-2">
    <AppWindow title="Order shipped">
      <form
        class="grid gap-4 p-5 sm:p-6"
        @submit.prevent
      >
        <UFormField label="First name">
          <UInput
            v-model="name"
            size="lg"
            class="w-full"
          />
        </UFormField>
        <UFormField label="Order number">
          <UInput
            v-model="order"
            size="lg"
            inputmode="numeric"
            class="w-full"
          />
        </UFormField>
        <div class="grid grid-cols-2 gap-4">
          <UFormField label="Ship day">
            <USelect
              v-model="day"
              :items="days"
              size="lg"
              class="w-full"
            />
          </UFormField>
          <UFormField label="Carrier">
            <USelect
              v-model="carrier"
              :items="carriers"
              size="lg"
              class="w-full"
            />
          </UFormField>
        </div>
        <UCheckbox
          v-model="gift"
          label="Wrapped as a gift"
          :ui="{ indicator: 'bg-yadda text-ink' }"
        />
      </form>
    </AppWindow>

    <p
      aria-live="polite"
      class="rounded-lg bg-panel ring ring-default shadow-panel p-6 sm:p-8 text-lg/8 whitespace-pre-wrap"
    >
      <template
        v-for="(piece, index) in pieces"
        :key="index"
      >
        <mark
          v-if="piece.label"
          class="rounded-md px-1.5 py-0.5 bg-yadda text-ink"
        >{{ piece.text || piece.label }}</mark><template v-else>
          {{ piece.text }}
        </template>
      </template>
    </p>
  </div>
</template>
