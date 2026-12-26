// @ts-check
import withNuxt from './.nuxt/eslint.config.mjs'

export default withNuxt({
  files: ['app/**/*.{ts,vue}'],
  rules: {
    // Nuxt UI's own classes: they give a section the light or dark theme.
    'better-tailwindcss/no-unknown-classes': ['error', { ignore: ['light', 'dark'] }]
  }
})
