<script setup lang="ts">
useSeoMeta({ title: 'Docs', description: 'How to install Yadda on Windows, write snippets with forms and automatic text, insert them in any app, and back them up.' })

const titles = {
  'install': 'Install Yadda',
  'first-snippet': 'Your first snippet',
  'search': 'Searching and inserting',
  'forms': 'Forms and input',
  'automatic': 'Automatic text',
  'conditional': 'Conditional text',
  'languages': 'Languages',
  'organizing': 'Folders and sharing',
  'your-data': 'Storage and backup',
  'settings': 'Settings',
  'mcp': 'AI apps (MCP)',
  'updates': 'Update and uninstall',
  'privacy': 'Privacy',
  'shortcuts': 'Keyboard shortcuts',
  'troubleshooting': 'Troubleshooting'
}

const groups: { label: string, topics: (keyof typeof titles)[] }[] = [
  { label: 'Get started', topics: ['install', 'first-snippet', 'search'] },
  { label: 'Write snippets', topics: ['forms', 'automatic', 'conditional', 'languages'] },
  { label: 'Your snippets', topics: ['organizing', 'your-data'] },
  { label: 'Yadda itself', topics: ['settings', 'mcp', 'updates', 'privacy'] },
  { label: 'Help', topics: ['shortcuts', 'troubleshooting'] }
]

const current = ref(Object.keys(titles)[0])
const links = computed(() => groups.map(({ label, topics }) => [
  { label, type: 'label' as const },
  ...topics.map(id => ({
    label: titles[id],
    to: `#${id}`,
    active: id === current.value
  }))
]))

const topics = useTemplateRef('topics')
let observer: IntersectionObserver | undefined

onMounted(() => {
  // The current topic is the first one in a band just below the header.
  const inBand = new Set<string>()
  observer = new IntersectionObserver((entries) => {
    for (const { target, isIntersecting } of entries) {
      if (isIntersecting) inBand.add(target.id)
      else inBand.delete(target.id)
    }
    current.value = Object.keys(titles).find(id => inBand.has(id)) ?? current.value
  }, { rootMargin: '-100px 0px -60% 0px' })
  for (const topic of topics.value!.children) observer.observe(topic)
})

onBeforeUnmount(() => observer?.disconnect())
</script>

<template>
  <div>
    <PageHero
      title="Docs"
      description="How to use Yadda, from your first snippet to forms and backups."
    />
    <UContainer class="pt-10 pb-20 sm:pt-12 sm:pb-28">
      <div class="grid lg:grid-cols-[14rem_minmax(0,1fr)] gap-12">
        <!-- Folded on small screens, where the list would push the text far down. -->
        <details class="lg:hidden rounded-xl bg-panel ring ring-default px-4">
          <summary class="cursor-pointer py-3 font-semibold">
            Topics
          </summary>
          <UNavigationMenu
            :items="links"
            orientation="vertical"
            aria-label="Topics"
            class="pb-3"
          />
        </details>
        <UNavigationMenu
          :items="links"
          orientation="vertical"
          aria-label="Topics"
          class="hidden lg:flex lg:sticky lg:top-24 self-start -ms-2.5 max-h-[calc(100vh-7rem)] overflow-y-auto"
        />
        <div ref="topics">
          <DocsSection
            id="install"
            :title="titles['install']"
          >
            <p>
              Yadda works on Windows 10 and 11, 64-bit. Get it from the <NuxtLink to="/download">download page</NuxtLink>.
            </p>
            <h3>Installer</h3>
            <ol>
              <li>Run <code>yadda-setup.exe</code>. It installs for your own Windows account, so you don’t need to be an administrator.</li>
              <li>If Windows says that it protected your PC, choose <b>More info</b>, then <b>Run anyway</b>. <a href="#unknown-publisher">Why does it say that?</a></li>
              <li>Yadda opens with a few example snippets.</li>
            </ol>
            <h3>Portable</h3>
            <p>
              Unzip <code>yadda-portable.zip</code> where you want to keep it, such as on a USB stick, and run <code>yadda.exe</code>. Your snippets and settings stay in that folder.
            </p>
          </DocsSection>

          <DocsSection
            id="first-snippet"
            :title="titles['first-snippet']"
          >
            <p>
              Yadda runs in the background, with an icon next to the clock in the taskbar. If you don’t see the icon, click the small arrow there.
            </p>
            <h3>Try an example</h3>
            <ol>
              <li>Click where you can type, in any app.</li>
              <li>Press <UKbd value="Ctrl" /> <UKbd value="Shift" /> <UKbd value="Alt" /> <UKbd value="Space" />.</li>
              <li>Type “shrug”, and press <UKbd value="Enter" />.</li>
            </ol>
            <p>
              That key combination is the hotkey. You can choose another one under <b>Settings → Spotlight</b>.
            </p>
            <h3>Write your own</h3>
            <ol>
              <li>Click the Yadda icon to open your snippets.</li>
              <li>Choose <b>New</b>, then <b>New snippet</b>.</li>
              <li>Give it a name you’ll think of when you need it, such as “Office address”.</li>
              <li>Write the text, and press <UKbd value="Ctrl" /> <UKbd value="S" /> to save.</li>
            </ol>
            <h3>Insert it</h3>
            <ol>
              <li>Click where you want the text, in any app.</li>
              <li>Press the hotkey.</li>
              <li>Type a few letters of the name, and press <UKbd value="Enter" />.</li>
            </ol>
          </DocsSection>

          <DocsSection
            id="search"
            :title="titles.search"
          >
            <p>
              The search is called Spotlight in the settings. It looks at names first, then at the text itself. The letters only have to come in the right order, so “ofad” finds “Office address”.
            </p>
            <p>
              Move between the results with <UKbd value="↑" /> and <UKbd value="↓" />, and press <UKbd value="Enter" /> to insert one. If the snippet has fields, its form opens first. <UKbd value="Esc" /> closes the search and takes you back to where you were.
            </p>
            <h3>Without the keyboard</h3>
            <p>
              Turn on <b>Show edge tab</b> under <b>Settings → Spotlight</b> to get a small tab at the edge of the screen. Click it to open the search. You can drag it along the edges, and it hides while an app is fullscreen.
            </p>
          </DocsSection>

          <DocsSection
            id="forms"
            :title="titles.forms"
          >
            <p>
              Add a field for each part of a snippet that changes. When you insert the snippet, a form asks for them and shows the finished text as you type.
            </p>
            <h3>Add a field</h3>
            <p>
              Type <UKbd value="/" /> where the field should go, or use the <b>Add</b> button. If you’ve already written an example, highlight it and choose <b>Turn into</b>.
            </p>
            <table>
              <thead>
                <tr>
                  <th scope="col">
                    Field
                  </th>
                  <th scope="col">
                    What the form shows
                  </th>
                </tr>
              </thead>
              <tbody>
                <tr>
                  <th scope="row">
                    Text
                  </th>
                  <td>A single line, for a name or an order number</td>
                </tr>
                <tr>
                  <th scope="row">
                    Long text
                  </th>
                  <td>Several lines, for a message or notes</td>
                </tr>
                <tr>
                  <th scope="row">
                    Date
                  </th>
                  <td>A date with a calendar, starting at today</td>
                </tr>
                <tr>
                  <th scope="row">
                    Dropdown
                  </th>
                  <td>A list to pick one choice from</td>
                </tr>
                <tr>
                  <th scope="row">
                    Multiple choice
                  </th>
                  <td>A list to pick several choices from</td>
                </tr>
                <tr>
                  <th scope="row">
                    Checkbox
                  </th>
                  <td>A box that decides whether some text is included. See <a href="#conditional">Conditional text</a></td>
                </tr>
              </tbody>
            </table>
            <h3>Change a field</h3>
            <p>
              Fields are blue in the text. Click one to see its settings in the side panel: its name, type, default value and choices. Under <b>Transform</b> you can change how the answer is written, such as the date format or capital letters.
            </p>
            <p>
              To use the same answer in several places, type <UKbd value="/" /> and pick the field under <b>Use again</b>. The form only asks once.
            </p>
            <h3>Fill in the form</h3>
            <p>
              Go to the next field with <UKbd value="Tab" />, and press <UKbd value="Enter" /> to insert. In long text, <UKbd value="Enter" /> starts a new line, so press <UKbd value="Ctrl" /> <UKbd value="Enter" /> there. See <a href="#shortcuts">all the shortcuts</a>.
            </p>
            <p>
              The form stays open if you switch to another app, so you can go and copy something for it. Press the hotkey to get back to it.
            </p>
          </DocsSection>

          <DocsSection
            id="automatic"
            :title="titles.automatic"
          >
            <p>
              Some text can fill itself in when you insert the snippet. Add it like a field, with <UKbd value="/" /> or <b>Add</b>. It’s green in the text.
            </p>
            <ul>
              <li><b>Today’s date</b>, in the format you choose. It can also be moved, for example to 7 days from now.</li>
              <li><b>Current time</b>.</li>
              <li><b>Clipboard</b>, which is the text you copied last. It can be tidied up on the way in, for example into a single line or a bullet list.</li>
            </ul>
            <h3>Where the cursor ends up</h3>
            <p>
              The cursor normally lands after the inserted text. Add a <b>Cursor position</b> to put it somewhere else, so you can keep writing there. A snippet can have one.
            </p>
          </DocsSection>

          <DocsSection
            id="conditional"
            :title="titles.conditional"
          >
            <p>
              Conditional text is only inserted sometimes, such as a P.S. or a line about gift wrapping. One snippet can then do the work of several.
            </p>
            <ol>
              <li>Highlight the text in the snippet.</li>
              <li>Choose <b>Only if</b>.</li>
              <li>Pick a field that’s already there, or a new checkbox or dropdown.</li>
            </ol>
            <p>
              Conditional text is purple. Click it to edit the text and when it’s inserted. Choose <b>Otherwise</b> to write what should be inserted instead.
            </p>
            <p>
              With a dropdown, you can write a text for each choice. A “Tone” dropdown with Formal and Friendly could switch between two greetings.
            </p>
          </DocsSection>

          <DocsSection
            id="languages"
            :title="titles.languages"
          >
            <p>
              A snippet can hold the same message in several languages. Open it and choose <b>Add language</b>. You can start with a copy of the text you have, or with an empty one.
            </p>
            <p>
              When you insert the snippet, Yadda asks which language to use. The one you picked last is selected, so <UKbd value="Enter" /> is usually enough.
            </p>
            <p>
              Each language has its own text and fields. If you add a field to one of them, add it to the others too.
            </p>
          </DocsSection>

          <DocsSection
            id="organizing"
            :title="titles.organizing"
          >
            <h3>Folders</h3>
            <p>
              Choose <b>New</b>, then <b>New folder</b>. To move a snippet, open its menu and choose <b>Move to</b>. The hotkey searches all folders at once.
            </p>
            <h3>Share snippets</h3>
            <p>
              Choose <b>Export</b> in the menu of a snippet or folder to save it as a <code>.yadda</code> file. You can export everything under <b>Settings → Storage</b>.
            </p>
            <p>
              To add snippets from a file, choose <b>New</b>, then <b>Import</b>. Importing never changes the snippets you have, and it skips those you already have.
            </p>
          </DocsSection>

          <DocsSection
            id="your-data"
            :title="titles['your-data']"
          >
            <p>
              Your snippets are stored on your own PC, in <code>%APPDATA%\Yadda</code>. To see the folder, go to <b>Settings → Storage</b> and choose <b>Open</b> next to <b>Data folder</b>. The snippets are in <code>snippets.json</code>, and the settings in <code>settings.json</code>.
            </p>
            <p>
              The portable version keeps them in a folder named <code>data</code> next to the program instead. The file <code>portable.txt</code> tells it to, so leave that there.
            </p>
            <p>
              These files aren’t encrypted, so don’t keep passwords in your snippets.
            </p>
            <h3>Back up</h3>
            <p>
              Under <b>Settings → Storage</b>, choose <b>Add folder</b> and pick one on another drive or in cloud storage such as OneDrive. Yadda then backs up your snippets there each time they change, and keeps the last 14 days of backups. You can add several folders.
            </p>
            <p>
              Backups only go one way. They don’t keep two PCs in sync.
            </p>
            <h3>Restore</h3>
            <p>
              Choose <b>Restore</b> next to the backup folder, and pick a backup.
            </p>
            <ul>
              <li><b>Add as copies</b> adds the snippets from the backup and leaves yours as they are.</li>
              <li><b>Replace all</b> goes back to how everything was in the backup. What you have now is saved first.</li>
            </ul>
            <p>
              On a new PC, add the same backup folder there, and restore from it.
            </p>
          </DocsSection>

          <DocsSection
            id="settings"
            :title="titles.settings"
          >
            <p>
              Right-click the icon next to the clock and choose <b>Settings</b>. Changes apply right away.
            </p>
            <h3>General</h3>
            <ul>
              <li><b>Start with Windows</b> has Yadda ready after you sign in.</li>
              <li>
                <b>Insert method</b> is how text gets into your apps. <b>Paste</b> is the fastest, and restores your clipboard afterwards. <b>Type</b> works in apps that block pasting. <b>Auto</b> types short snippets and pastes long ones.
              </li>
              <li><b>Forms</b> can open where you’re writing, and stay on top of other windows.</li>
            </ul>
            <h3>Appearance</h3>
            <p>
              Pick a theme for light and dark mode, an accent color, a font and a text size.
            </p>
            <p>
              You can also make your own in the <NuxtLink to="/theme-builder">theme builder</NuxtLink>, or use one that someone sent you. Choose <b>Open folder</b> next to <b>Custom themes</b>, put the file in that folder and go back to Yadda. It’s in the list with the other themes.
            </p>
            <h3>Spotlight</h3>
            <ul>
              <li><b>Open Spotlight</b> is the hotkey. Click it and press the keys you want. They need to include <UKbd value="Ctrl" />, <UKbd value="Alt" /> or <UKbd value="Win" />, unless you use a function key.</li>
              <li><b>Active in</b> limits the hotkey to some apps, or turns it off in some.</li>
              <li><b>Position</b> is where the search opens: in the center of the screen, at the text cursor or at the mouse.</li>
            </ul>
          </DocsSection>

          <DocsSection
            id="mcp"
            :title="titles.mcp"
          >
            <p>
              AI apps such as Claude and Cursor can find, write and edit your snippets, through a standard called MCP. It’s optional, and off until you turn it on.
            </p>
            <ol>
              <li>Go to <b>Settings → MCP</b> and turn on <b>Enable MCP server</b>.</li>
              <li>Next to <b>Client configuration</b>, choose <b>Copy</b> and pick the kind your app uses.</li>
              <li>Add it to the MCP settings of the AI app, and restart that app. For Claude Code, run the copied command in a terminal.</li>
            </ol>
            <p>
              Yadda has to be running for the AI app to reach it.
            </p>
            <h3>What it can do</h3>
            <p>
              You allow each tool on its own, under <b>Tools</b>. To begin with, AI apps can only search and read. No tool can delete a snippet or folder, or insert text into your apps, but editing a snippet or removing one of its languages can’t be undone.
            </p>
            <p>
              What an AI app reads is sent to the company behind it, so think about what’s in your snippets before you turn this on.
            </p>
          </DocsSection>

          <DocsSection
            id="updates"
            :title="titles['updates']"
          >
            <h3>Update</h3>
            <p>
              Yadda looks for a new version once a day and tells you when there is one. It’s only installed when you choose to: right-click the icon next to the clock and choose <b>Update to…</b>, or go to <b>Settings → About</b> and choose <b>Update and restart</b>. Your snippets and settings are kept.
            </p>
            <p>
              To look for one yourself, choose <b>Check</b> in the same place. You can turn off <b>Check for updates automatically</b> there too.
            </p>
            <h3>Update the portable version</h3>
            <ol>
              <li>Download the new <code>yadda-portable.zip</code>.</li>
              <li>Right-click the icon next to the clock and choose <b>Quit</b>.</li>
              <li>Unzip it to the same place as before, and replace the files that are there. Your snippets are in the <code>data</code> folder, which isn’t touched.</li>
            </ol>
            <h3>Uninstall</h3>
            <p>
              Uninstall Yadda like any other app, under <b>Installed apps</b> in the Windows settings. Your snippets are kept in case you come back. To remove them too, delete the folder <code>%APPDATA%\Yadda</code>.
            </p>
            <p>
              For the portable version, turn off <b>Start with Windows</b> if you use it, quit Yadda and delete its folder.
            </p>
          </DocsSection>

          <DocsSection
            id="privacy"
            :title="titles['privacy']"
          >
            <p>
              Your snippets stay on your PC. There’s no account, no tracking and no usage statistics, and Yadda doesn’t watch what you type.
            </p>
            <p>
              Two things can go online:
            </p>
            <ul>
              <li><b>Looking for updates.</b> Once a day, Yadda downloads a small file from GitHub that says which version is the newest. Nothing about you or your snippets is sent, but GitHub can see your IP address, as with any download. You can turn this off under <b>Settings → About</b>.</li>
              <li><b>AI apps</b>, if you connect any. What they read is sent to the company behind them. See <a href="#mcp">AI apps (MCP)</a>.</li>
            </ul>
            <p>
              If you back up to a folder in cloud storage, your backups are uploaded by that service.
            </p>
          </DocsSection>

          <DocsSection
            id="shortcuts"
            :title="titles['shortcuts']"
          >
            <p>
              <UKbd value="Ctrl" /> <UKbd value="Shift" /> <UKbd value="Alt" /> <UKbd value="Space" /> opens the search from any app, unless you’ve chosen another hotkey.
            </p>
            <h3>In the search</h3>
            <table>
              <thead>
                <tr>
                  <th scope="col">
                    Key
                  </th>
                  <th scope="col">
                    What it does
                  </th>
                </tr>
              </thead>
              <tbody>
                <tr>
                  <th scope="row">
                    <UKbd value="↑" /> <UKbd value="↓" />
                  </th>
                  <td>Move between results</td>
                </tr>
                <tr>
                  <th scope="row">
                    <UKbd value="Enter" />
                  </th>
                  <td>Insert the snippet, or open its form if it has fields</td>
                </tr>
                <tr>
                  <th scope="row">
                    <UKbd value="Esc" />
                  </th>
                  <td>Close, and go back to where you were</td>
                </tr>
              </tbody>
            </table>
            <h3>In a form</h3>
            <table>
              <thead>
                <tr>
                  <th scope="col">
                    Key
                  </th>
                  <th scope="col">
                    What it does
                  </th>
                </tr>
              </thead>
              <tbody>
                <tr>
                  <th scope="row">
                    <UKbd value="Tab" />
                  </th>
                  <td>Next field</td>
                </tr>
                <tr>
                  <th scope="row">
                    <UKbd value="Shift" /> <UKbd value="Tab" />
                  </th>
                  <td>Previous field</td>
                </tr>
                <tr>
                  <th scope="row">
                    <UKbd value="Space" />
                  </th>
                  <td>Tick or untick a choice</td>
                </tr>
                <tr>
                  <th scope="row">
                    <UKbd value="Alt" /> <UKbd value="↓" />
                  </th>
                  <td>Open the calendar in a date field</td>
                </tr>
                <tr>
                  <th scope="row">
                    <UKbd value="Enter" />
                  </th>
                  <td>Insert. In long text it starts a new line instead</td>
                </tr>
                <tr>
                  <th scope="row">
                    <UKbd value="Ctrl" /> <UKbd value="Enter" />
                  </th>
                  <td>Insert from any field</td>
                </tr>
                <tr>
                  <th scope="row">
                    <UKbd value="Esc" />
                  </th>
                  <td>Cancel</td>
                </tr>
              </tbody>
            </table>
            <h3>In the Yadda window</h3>
            <table>
              <thead>
                <tr>
                  <th scope="col">
                    Key
                  </th>
                  <th scope="col">
                    What it does
                  </th>
                </tr>
              </thead>
              <tbody>
                <tr>
                  <th scope="row">
                    <UKbd value="Ctrl" /> <UKbd value="F" />
                  </th>
                  <td>Search your snippets</td>
                </tr>
                <tr>
                  <th scope="row">
                    <UKbd value="/" />
                  </th>
                  <td>Add a field or other content while writing a snippet</td>
                </tr>
                <tr>
                  <th scope="row">
                    <UKbd value="Ctrl" /> <UKbd value="S" />
                  </th>
                  <td>Save the snippet</td>
                </tr>
                <tr>
                  <th scope="row">
                    <UKbd value="Esc" />
                  </th>
                  <td>Go back</td>
                </tr>
              </tbody>
            </table>
          </DocsSection>

          <DocsSection
            id="troubleshooting"
            :title="titles.troubleshooting"
          >
            <h3 id="unknown-publisher">
              Windows warns me about Yadda
            </h3>
            <p>
              Windows shows a warning for apps it doesn’t know. App makers can pay for a certificate that tells Windows who they are, and Yadda doesn’t have one. If you got it from our <NuxtLink to="/download">download page</NuxtLink>, choose <b>More info</b>, then <b>Run anyway</b>.
            </p>
            <p>
              If there’s no such choice, Smart App Control may be on in Windows 11. It can block apps without a certificate completely.
            </p>
            <h3>Nothing happens when I press the hotkey</h3>
            <ul>
              <li>Check that Yadda is running, with its icon next to the clock.</li>
              <li>Right-click the icon. If the menu says <b>Resume</b>, Yadda is paused.</li>
              <li>Another app may use the same hotkey. Try a different one under <b>Settings → Spotlight</b>.</li>
              <li>Check that <b>Active in</b>, in the same place, includes the app you’re in.</li>
            </ul>
            <h3>The text isn’t inserted</h3>
            <ul>
              <li>Some apps block pasting. Set <b>Insert method</b> to <b>Type</b> under <b>Settings → General</b>.</li>
              <li>Windows doesn’t let Yadda insert into programs that run as administrator.</li>
            </ul>
            <h3>My snippets are gone from the portable version</h3>
            <p>
              Check that <code>portable.txt</code> is still next to <code>yadda.exe</code>. Without it, Yadda looks in <code>%APPDATA%\Yadda</code> instead of the <code>data</code> folder. Put the file back, and start Yadda again.
            </p>
            <h3>The search opens at the mouse, not where I’m writing</h3>
            <p>
              Some apps, browsers among them, don’t tell Yadda where the text cursor is. It uses the mouse there instead.
            </p>
            <h3>Something else</h3>
            <p>
              Report it on <a
                :href="`${GITHUB_URL}/issues`"
                target="_blank"
              >GitHub</a>. The log can help: go to <b>Settings → About</b> and choose <b>Open</b> next to <b>Log file</b>. Look through it before you share it.
            </p>
          </DocsSection>
        </div>
      </div>
    </UContainer>
  </div>
</template>
