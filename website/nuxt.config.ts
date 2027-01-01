// https://nuxt.com/docs/api/configuration/nuxt-config
export default defineNuxtConfig({
  modules: [
    '@nuxt/eslint',
    '@nuxt/ui',
    '@nuxtjs/seo',
    'motion-v/nuxt'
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

  // For the sitemap, robots.txt and the addresses search engines are told about.
  site: {
    url: 'https://yadda.jorqensen.cloud',
    name: 'Yadda',
    description: 'A snippet manager for Windows. Save the text you write often, and insert it in any app with a hotkey. Free and open source.',
    defaultLocale: 'en',
    // GitHub Pages sends /docs to /docs/.
    trailingSlash: true
  },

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
  aiReady: {
    enabled: false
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
  },

  // The parts of Nuxt SEO that a small static site has no use for. Every page shares one picture.
  ogImage: {
    enabled: false
  },
  seo: {
    // Deprecated: the Open Graph tags cover it.
    automaticTwitterTags: false
  },
  skewProtection: {
    enabled: false
  }
})
