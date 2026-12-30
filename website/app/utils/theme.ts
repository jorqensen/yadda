// The format of Yadda's theme files, and how it fills in the colors that are left out.
// The same as `crates/app/src/themes.rs` and `palette.rs`: change them together.

export type ThemeMode = 'light' | 'dark'

export const COLOR_LABELS = {
  background: 'Background',
  text: 'Text',
  primary: 'Main color',
  window: 'Window frame',
  popup: 'Search and menus',
  border: 'Lines',
  input_border: 'Lines around inputs',
  selected: 'Selected row',
  hover: 'Row under the mouse',
  muted_text: 'Secondary text',
  red: 'Red',
  yellow: 'Yellow',
  green: 'Green',
  cyan: 'Cyan',
  blue: 'Blue',
  purple: 'Purple'
}
export type ThemeColor = keyof typeof COLOR_LABELS

/** A theme needs these. The others are filled in. */
export const MAIN_COLORS = ['background', 'text', 'primary'] as const
export const MORE_COLORS: { title: string, colors: ThemeColor[] }[] = [
  { title: 'Window', colors: ['window', 'popup', 'border', 'input_border'] },
  { title: 'Rows and text', colors: ['selected', 'hover', 'muted_text'] },
  { title: 'Accent colors', colors: ['red', 'yellow', 'green', 'cyan', 'blue', 'purple'] }
]

type MainColor = typeof MAIN_COLORS[number]
/** Every color of one mode, as `#rrggbb`. */
export type Palette = Record<ThemeColor, string>
/** The colors that are in the file. */
export type ThemeColors = Pick<Palette, MainColor> & Partial<Palette>
export type ThemeFile = { name: string } & Partial<Record<ThemeMode, ThemeColors>>

const COLOR_NAMES = Object.keys(COLOR_LABELS) as ThemeColor[]

// Yadda's own, which themes get unless they have others.
const DEFAULT_COLORS = {
  light: { red: '#dc2626', yellow: '#ca8a04', green: '#16a34a', cyan: '#0891b2', blue: '#2563eb', purple: '#9333ea' },
  dark: { red: '#f87171', yellow: '#facc15', green: '#4ade80', cyan: '#22d3ee', blue: '#60a5fa', purple: '#c084fc' }
}

function channels(color: string) {
  return [1, 3, 5].map(at => parseInt(color.slice(at, at + 2), 16))
}

/** `a` with `percent` of `b` in it. */
function mix(a: string, b: string, percent: number) {
  const others = channels(b)
  const mixed = channels(a).map((value, i) => Math.floor((value * (100 - percent) + others[i]! * percent + 50) / 100))
  return `#${mixed.map(value => value.toString(16).padStart(2, '0')).join('')}`
}

export function toPalette(mode: ThemeMode, colors: ThemeColors): Palette {
  const { background, text } = colors
  const step = (percent: number) => mix(background, text, percent)
  return {
    ...DEFAULT_COLORS[mode],
    window: mode === 'dark' ? mix(background, '#000000', 20) : step(5),
    popup: mode === 'dark' ? step(3) : mix(background, '#ffffff', 40),
    hover: step(6),
    selected: step(13),
    border: step(12),
    input_border: step(25),
    muted_text: step(70),
    ...colors
  }
}

/** The WCAG contrast ratio, from 1 to 21. */
function contrast(a: string, b: string) {
  const luminance = (color: string) => {
    const [r, g, b] = channels(color).map((value) => {
      const c = value / 255
      return c <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4
    }) as [number, number, number]
    return 0.2126 * r + 0.7152 * g + 0.0722 * b
  }
  const [x, y] = [luminance(a), luminance(b)]
  return (Math.max(x, y) + 0.05) / (Math.min(x, y) + 0.05)
}

/** The color of text on `fill`, such as on a button. */
export function readableOn(fill: string, palette: Palette) {
  const best = (a: string, b: string) => contrast(a, fill) >= contrast(b, fill) ? a : b
  const own = best(palette.window, palette.text)
  return contrast(own, fill) >= 4.5 ? own : best('#000000', '#ffffff')
}

/** The main color for text and thin lines. */
export function lineColor({ primary, background }: Palette) {
  return primary === '#ffc53d' && contrast(primary, background) < 3 ? '#8a5a00' : primary
}

/** What's hard to read. */
export function contrastProblems(palette: Palette) {
  return [
    { what: 'Text on the background', color: palette.text, on: palette.background, least: 4.5 },
    { what: 'Text on the window frame', color: palette.text, on: palette.window, least: 4.5 },
    { what: 'Text in the search and menus', color: palette.text, on: palette.popup, least: 4.5 },
    { what: 'Text on the selected row', color: palette.text, on: palette.selected, least: 4.5 },
    { what: 'Secondary text', color: palette.muted_text, on: palette.background, least: 3.5 },
    { what: 'The main color in the search', color: lineColor(palette), on: palette.popup, least: 3 }
  ].filter(({ color, on, least }) => contrast(color, on) < least).map(({ what }) => what)
}

/** `text` as a `#rrggbb` color, if it is one. */
export function parseColor(text: unknown) {
  const hex = typeof text === 'string' && /^\s*#?([\da-f]{6})\s*$/i.exec(text)?.[1]
  return hex ? `#${hex.toLowerCase()}` : undefined
}

/** Reads a theme file. Throws an error to show if it isn't one. */
export function parseTheme(json: string): ThemeFile {
  let file
  try {
    // Some editors put a byte order mark first.
    file = JSON.parse(json.replace(/^\uFEFF/, ''))
  } catch {
    throw new Error('This isn’t a JSON file.')
  }
  const theme: ThemeFile = { name: typeof file?.name === 'string' ? file.name : '' }
  for (const mode of ['light', 'dark'] as const) {
    if (!file?.[mode]) continue
    const colors: Partial<Palette> = {}
    for (const name of COLOR_NAMES) {
      const value = file[mode][name]
      if (value === undefined || value === null) {
        if (MAIN_COLORS.some(main => main === name)) throw new Error(`“${name}” is missing from the ${mode} version.`)
        continue
      }
      const color = parseColor(value)
      if (!color) throw new Error(`“${name}” in the ${mode} version isn’t a color like #1a2b3c.`)
      colors[name] = color
    }
    theme[mode] = colors as ThemeColors
  }
  if (!theme.light && !theme.dark) throw new Error('This isn’t a Yadda theme.')
  return theme
}

export function themeFileName(name: string) {
  const words = name.toLowerCase().match(/[\p{L}\p{N}]+/gu)
  return `${words?.join('-') ?? 'my-theme'}.json`
}
