export const SITE_URL = 'https://yadda.jorqensen.cloud'
export const GITHUB_URL = 'https://github.com/jorqensen/yadda'

// GitHub sends these to the newest release, so the site doesn't change with each one.
export const INSTALLER_URL = `${GITHUB_URL}/releases/latest/download/yadda-setup.exe`
export const PORTABLE_URL = `${GITHUB_URL}/releases/latest/download/yadda-portable.zip`

export const NAV_LINKS = [
  { label: 'Features', to: '/features' },
  { label: 'Docs', to: '/docs' },
  { label: 'Changelog', to: '/changelog' }
]

/** A tool, not a page to read, so the header sets it apart from the others. */
export const THEME_BUILDER_LINK = { label: 'Theme builder', to: '/theme-builder' }
export const NEW_BADGE = { label: 'New', color: 'neutral' as const, variant: 'solid' as const }
