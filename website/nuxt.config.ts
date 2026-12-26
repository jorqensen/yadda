// https://nuxt.com/docs/api/configuration/nuxt-config
export default defineNuxtConfig({
  modules: [
    '@nuxt/eslint',
    '@nuxt/ui'
  ],

  devtools: {
    enabled: true
  },

  app: {
    head: {
      htmlAttrs: { lang: 'en' },
      meta: [
        { name: 'theme-color', content: '#FFC53D' }
      ],
      link: [
        { rel: 'icon', href: '/favicon.ico', sizes: '32x32' },
        { rel: 'icon', href: '/favicon.svg', type: 'image/svg+xml' },
        { rel: 'apple-touch-icon', href: '/apple-touch-icon.png' },
        { rel: 'manifest', href: '/site.webmanifest' },
        { rel: 'preload', href: '/fonts/Outfit-Black.ttf', as: 'font', type: 'font/ttf', crossorigin: '' }
      ]
    }
  },

  css: ['~/assets/css/main.css'],

  ui: {
    // Our two fonts are local, so nothing is fetched from a font service.
    fonts: false,
    eslint: {
      rules: {
        'no-unknown-classes': 'error',
        'no-conflicting-classes': 'error',
        'no-palette-colors': 'error'
      }
    }
  },

  compatibilityDate: '2026-06-30',

  // `bun run build` runs `nuxt generate`: every linked page becomes a static file.
  nitro: {
    prerender: {
      crawlLinks: true,
      failOnError: true,
      routes: ['/']
    }
  },

  eslint: {
    config: {
      stylistic: {
        commaDangle: 'never',
        braceStyle: '1tbs'
      }
    }
  },

  // There's no server to serve icons, so the ones we use ship with the page.
  icon: {
    fallbackToApi: false,
    clientBundle: {
      scan: true
    }
  }
})
