<script setup lang="ts">
const name = ref('Anna')
const order = ref('1042')
const day = ref('Friday')
const carrier = ref('GLS')
const gift = ref(false)

const days = ['Monday', 'Tuesday', 'Wednesday', 'Thursday', 'Friday']
const carriers = ['PostNord', 'GLS', 'DAO', 'UPS']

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
  <!-- The form sits on top of the text it fills in. -->
  <div class="grid lg:grid-cols-12">
    <AppWindow
      title="Order shipped"
      class="relative z-10 mx-4 sm:mx-8 lg:mx-0 lg:col-start-1 lg:col-end-6 lg:row-start-1 lg:mt-14 self-start"
    >
      <form
        class="grid gap-5 p-5 sm:p-7"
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
        <div class="grid grid-cols-2 gap-5">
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
      class="-mt-6 lg:mt-0 lg:col-start-5 lg:col-end-13 lg:row-start-1 rounded-2xl bg-yadda text-ink px-5 pt-14 pb-8 sm:px-10 lg:py-14 lg:ps-[calc(12.5%+3rem)] lg:pe-12 lg:min-h-120 text-xl/9 sm:text-2xl/11 whitespace-pre-wrap"
    >
      <template
        v-for="(piece, index) in pieces"
        :key="index"
      >
        <mark
          v-if="piece.label"
          class="rounded-md px-2 py-0.5 bg-white text-ink"
        >{{ piece.text || piece.label }}</mark><template v-else>
          {{ piece.text }}
        </template>
      </template>
    </p>
  </div>
</template>
