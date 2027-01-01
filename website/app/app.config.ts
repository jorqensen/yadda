export default defineAppConfig({
  ui: {
    colors: {
      primary: 'brand',
      neutral: 'warm'
    },
    button: {
      slots: {
        base: 'font-semibold'
      },
      compoundVariants: [{
        // Yellow with Ink text in both modes, where Nuxt UI would use Amber with white in light.
        color: 'primary',
        variant: 'solid',
        class: 'bg-yadda text-ink hover:bg-yadda/80 active:bg-yadda/80 disabled:bg-yadda aria-disabled:bg-yadda'
      }]
    },
    pageHeader: {
      slots: {
        root: 'border-b-0 pt-10 pb-0 sm:pt-14',
        title: 'headline text-4xl sm:text-5xl',
        description: 'max-w-2xl text-lg'
      }
    },
    pageCard: {
      slots: {
        root: 'rounded-3xl',
        container: 'lg:flex justify-between gap-y-8 p-5 sm:p-8',
        wrapper: 'flex-none',
        description: 'max-w-lg text-base'
      },
      variants: {
        variant: {
          soft: {
            root: 'bg-muted',
            description: 'text-muted'
          }
        },
        title: {
          true: {
            description: 'mt-2.5'
          }
        }
      }
    },
    accordion: {
      slots: {
        trigger: 'text-base font-semibold py-4.5 cursor-pointer',
        body: 'text-base text-muted max-w-prose pb-5'
      }
    },
    footerColumns: {
      slots: {
        root: 'lg:grid lg:grid-cols-[1fr_2fr] xl:grid-cols-[1fr_2fr]',
        center: 'grid grid-flow-row grid-cols-2 sm:grid-cols-3 xl:col-span-1',
        list: 'mt-3 space-y-2.5',
        linkLabelExternalIcon: 'hidden'
      }
    },
    kbd: {
      slots: {},
      base: 'normal-case'
    }
  }
})
