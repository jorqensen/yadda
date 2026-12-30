export interface Release {
  version: string
  /** Such as "14 March 2027". Left out until it's released. */
  date?: string
  summary: string
  /** What people notice, in their words. The technical details are on GitHub. */
  changes: { title: string, text: string }[]
}

/** The newest first. */
export const RELEASES: Release[] = [{
  version: '0.2.0',
  date: '30 December 2026',
  summary: 'Make Yadda look the way you like.',
  changes: [
    { title: 'Custom themes', text: 'Add your own themes, for light mode, dark mode or both. A theme is one small file, so it’s easy to share.' },
    { title: 'Theme builder', text: 'Pick the colors on this website and see how they look, or start from a theme you know. Then download the file.' }
  ]
}, {
  version: '0.1.0',
  date: '30 December 2026',
  summary: 'The first release. Everything here is new.',
  changes: [
    { title: 'Search from any app', text: 'Press a hotkey, type a few letters and press Enter. Your text is inserted where you were writing.' },
    { title: 'Forms', text: 'Leave fields for names, dates and choices. Yadda asks for them before it inserts the text.' },
    { title: 'Text that fills itself in', text: 'Today’s date, the time and what you copied last.' },
    { title: 'Text that depends on something', text: 'Only include a sentence when a box is ticked, or change it with a dropdown.' },
    { title: 'Several languages', text: 'Keep translations in the same snippet, and pick one when you insert it.' },
    { title: 'Folders and sharing', text: 'Sort your snippets, and send them to others as a file.' },
    { title: 'Backups', text: 'Yadda can save a copy to another drive or your cloud storage each time something changes.' },
    { title: 'Themes', text: 'Light and dark themes, with your own accent color and font.' },
    { title: 'Edge tab', text: 'Open the search with the mouse, from a small tab at the edge of the screen.' },
    { title: 'AI apps', text: 'Let apps such as Claude find and write snippets. It’s off until you turn it on.' }
  ]
}]
