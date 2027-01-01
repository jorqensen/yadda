/** What Yadda can do, for the front page and the Features page. */
export interface Feature {
  id: 'spotlight' | 'hotkey' | 'forms' | 'automatic' | 'conditional' | 'languages' | 'themes' | 'edge-tab' | 'mcp'
  title: string
  summary: string
  /** More about it, on the Features page. */
  details: string[]
  /** Its topic in the docs. */
  docs: string
}

export const FEATURES: Feature[] = [{
  id: 'spotlight',
  title: 'Spotlight',
  summary: 'One hotkey opens the search over any app. Type a few letters, press Enter, and you’re back where you were.',
  details: [
    'Finds snippets by name and by what’s in them.',
    'Opens in the center of the screen, at the text cursor or at the mouse.',
    'Works in all apps, only in some, or in all except some.'
  ],
  docs: 'search'
}, {
  id: 'hotkey',
  title: 'Your own hotkey',
  summary: 'Open the search with the keys that suit you. A function key can do it alone.',
  details: [
    'Click the hotkey in the settings and press the keys you want.',
    'Other keys go together with Ctrl, Alt or Win.'
  ],
  docs: 'settings'
}, {
  id: 'forms',
  title: 'Forms and input',
  summary: 'Add fields for the parts that change. A small form asks for them and shows the finished text as you type.',
  details: [
    'Text, long text, dates, dropdowns, multiple choice and checkboxes.',
    'Use an answer in several places, and only fill it in once.',
    'Change how an answer is written, such as the date format or capital letters.'
  ],
  docs: 'forms'
}, {
  id: 'automatic',
  title: 'Automatic text',
  summary: 'Dates, the time and what you copied last fill themselves in.',
  details: [
    'Write dates in the format you want, today or some days from now.',
    'Tidy up copied text on the way in, for example into a bullet list.',
    'Choose where the cursor ends up, so you can keep writing there.'
  ],
  docs: 'automatic'
}, {
  id: 'conditional',
  title: 'Conditional text',
  summary: 'Some of the text is only inserted when it fits, so one snippet can do the work of several.',
  details: [
    'Highlight the text and choose what it depends on.',
    'Write a text for each choice in a dropdown.'
  ],
  docs: 'conditional'
}, {
  id: 'languages',
  title: 'Languages',
  summary: 'Keep the same message in several languages, and pick one when you insert it.',
  details: [
    'Each language has its own text and fields.',
    'Yadda remembers the language you picked last.'
  ],
  docs: 'languages'
}, {
  id: 'themes',
  title: 'Themes',
  summary: 'Pick a theme for light and dark mode, and your own accent color, font and text size.',
  details: [
    'Switches between light and dark along with Windows.',
    'Any font you have installed works.'
  ],
  docs: 'settings'
}, {
  id: 'edge-tab',
  title: 'Edge tab',
  summary: 'Prefer the mouse? A small tab at the edge of the screen opens the search with a click.',
  details: [
    'Drag it to where you want it, on any screen.',
    'Opens the search where you’ve chosen, just like the hotkey.',
    'Hides while an app is fullscreen.',
    'Off until you turn it on.'
  ],
  docs: 'search'
}, {
  id: 'mcp',
  title: 'AI apps (MCP)',
  summary: 'Let AI apps such as Claude and Cursor find and write snippets for you. You decide what they’re allowed to do.',
  details: [
    'Off until you turn it on, and you allow each tool on its own.',
    'No tool can delete a snippet or insert text into your apps.',
    'What an AI app reads is sent to the company behind it.'
  ],
  docs: 'mcp'
}]
