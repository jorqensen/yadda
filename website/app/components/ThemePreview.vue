<!-- Yadda in the colors of a theme: its window, with the search on top. A click on a part picks its color. -->
<script setup lang="ts">
const { palette } = defineProps<{ palette: Palette }>()
const emit = defineEmits<{ pick: [color: ThemeColor] }>()

const line = computed(() => lineColor(palette))
const onPrimary = computed(() => readableOn(palette.primary, palette))
const onRed = computed(() => readableOn(palette.red, palette))
/** What the form asks for is blue, automatic text green and conditional text purple. */
const pill = (color: string) => ({ color, backgroundColor: `${color}26` })
const accents = ['primary', 'blue', 'cyan', 'green', 'yellow', 'red', 'purple'] as const

function pick(event: MouseEvent) {
  const part = (event.target as Element).closest<HTMLElement>('[data-color]')
  if (part) emit('pick', part.dataset.color as ThemeColor)
}
</script>

<template>
  <div
    aria-hidden="true"
    class="grid text-sm cursor-pointer"
    @click="pick"
  >
    <div
      data-color="window"
      class="col-start-1 row-start-1 mb-24 rounded-xl border shadow-panel overflow-hidden"
      :style="{ backgroundColor: palette.window, borderColor: palette.border, color: palette.text }"
    >
      <p class="px-4 py-2.5 text-xs">
        Yadda
      </p>
      <div class="flex gap-2 p-2 pt-0">
        <div class="hidden sm:grid content-start gap-0.5 w-36 shrink-0 py-2">
          <p
            data-color="selected"
            class="rounded-md px-3 py-1.5"
            :style="{ backgroundColor: palette.selected }"
          >
            Orders
          </p>
          <p
            data-color="hover"
            class="rounded-md px-3 py-1.5"
            :style="{ backgroundColor: palette.hover }"
          >
            Support
          </p>
          <p
            data-color="muted_text"
            class="px-3 py-1.5"
            :style="{ color: palette.muted_text }"
          >
            Private
          </p>
        </div>
        <div
          data-color="background"
          class="min-w-0 flex-1 rounded-lg border p-5 pb-36"
          :style="{ backgroundColor: palette.background, borderColor: palette.border }"
        >
          <p
            data-color="text"
            class="text-lg font-semibold"
          >
            Order shipped
          </p>
          <p
            data-color="muted_text"
            :style="{ color: palette.muted_text }"
          >
            Changed today
          </p>
          <p
            data-color="input_border"
            class="mt-4 rounded-md border px-3 py-2.5 leading-7"
            :style="{ borderColor: palette.input_border }"
          >
            Hi <span
              data-color="blue"
              class="rounded-sm px-1.5 py-0.5"
              :style="pill(palette.blue)"
            >First name</span>, your order ships <span
              data-color="green"
              class="rounded-sm px-1.5 py-0.5"
              :style="pill(palette.green)"
            >Tomorrow</span>. <span
              data-color="purple"
              class="rounded-sm px-1.5 py-0.5"
              :style="pill(palette.purple)"
            >We’ve wrapped it…</span>
          </p>
          <div class="mt-4 flex flex-wrap items-center gap-2">
            <span
              data-color="primary"
              class="rounded-md px-3 py-1.5 font-semibold"
              :style="{ backgroundColor: palette.primary, color: onPrimary }"
            >Save</span>
            <span
              data-color="red"
              class="rounded-md px-3 py-1.5 font-semibold"
              :style="{ backgroundColor: palette.red, color: onRed }"
            >Delete</span>
            <span class="flex gap-1.5 ms-auto">
              <span
                v-for="accent in accents"
                :key="accent"
                :data-color="accent"
                class="size-3.5 rounded-full"
                :style="{ backgroundColor: palette[accent] }"
              />
            </span>
          </div>
        </div>
      </div>
    </div>

    <div
      data-color="popup"
      class="col-start-1 row-start-1 self-end mx-6 sm:ms-24 sm:me-10 rounded-xl border shadow-popup overflow-hidden"
      :style="{ backgroundColor: palette.popup, borderColor: palette.border, color: palette.text }"
    >
      <p
        class="flex items-center gap-3 px-4 h-12 border-b"
        :style="{ borderColor: palette.border }"
      >
        <UIcon
          name="i-lucide-search"
          class="size-4"
          :style="{ color: palette.muted_text }"
        />
        order
      </p>
      <div class="p-1.5">
        <p
          data-color="selected"
          class="rounded-md px-3 py-2"
          :style="{ backgroundColor: palette.selected }"
        >
          <b
            data-color="primary"
            :style="{ color: line }"
          >Order</b> shipped
        </p>
        <p class="px-3 py-2">
          Thanks for your <b
            data-color="primary"
            :style="{ color: line }"
          >order</b>
        </p>
        <p class="px-3 py-2">
          Change an <b
            data-color="primary"
            :style="{ color: line }"
          >order</b>
        </p>
      </div>
    </div>
  </div>
</template>
