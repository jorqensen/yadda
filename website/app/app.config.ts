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
    header: {
      slots: {
        root: 'light bg-yadda text-ink backdrop-blur-none border-b-0'
      }
    },
    pageHeader: {
      slots: {
        root: 'border-b-0 py-12 sm:py-16',
        title: 'headline text-5xl sm:text-7xl',
        description: 'max-w-xl text-ink'
      }
    },
    accordion: {
      slots: {
        trigger: 'text-lg py-5',
        body: 'text-base text-muted max-w-prose pb-6'
      }
    },
    kbd: {
      slots: {},
      base: 'normal-case'
    }
  }
})
