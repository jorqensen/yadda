/**
 * Themes to start from in the theme builder. Yadda doesn't come with these. The colors of the
 * known ones are from their own sources, which may leave some of ours out.
 */
export const EXAMPLE_THEMES: ThemeFile[] = [{
  name: 'Midnight',
  light: { background: '#f5f6fa', text: '#1c2030', primary: '#3d63c9' },
  dark: { background: '#12141c', text: '#e6e8f0', primary: '#7aa2f7' }
}, {
  // The brand guidelines in github.com/anthropics/skills.
  name: 'Anthropic',
  light: {
    background: '#faf9f5', text: '#141413', primary: '#d97757',
    selected: '#e8e6dc', green: '#788c5d', blue: '#6a9bcc'
  },
  dark: {
    background: '#141413', text: '#faf9f5', primary: '#d97757',
    muted_text: '#b0aea5', green: '#788c5d', blue: '#6a9bcc'
  }
}, {
  // github.com/primer/primitives
  name: 'GitHub',
  light: {
    background: '#ffffff', text: '#1f2328', primary: '#0969da',
    window: '#f6f8fa', popup: '#ffffff', hover: '#eff2f5', border: '#d1d9e0', muted_text: '#59636e',
    red: '#d1242f', yellow: '#9a6700', green: '#1a7f37', cyan: '#1b7c83', blue: '#0969da', purple: '#8250df'
  },
  dark: {
    background: '#0d1117', text: '#f0f6fc', primary: '#4493f8',
    window: '#010409', popup: '#151b23', hover: '#262c36', border: '#3d444d', muted_text: '#9198a1',
    red: '#f85149', yellow: '#d29922', green: '#3fb950', cyan: '#39c5cf', blue: '#4493f8', purple: '#ab7df8'
  }
}, {
  // github.com/rebelot/kanagawa.nvim: Lotus and Wave.
  name: 'Kanagawa',
  light: {
    background: '#f2ecbc', text: '#43436c', primary: '#4d699b',
    window: '#e5ddb0', muted_text: '#716e61',
    red: '#c84053', yellow: '#77713f', green: '#6f894e', cyan: '#597b75', blue: '#4d699b', purple: '#624c83'
  },
  dark: {
    background: '#1f1f28', text: '#dcd7ba', primary: '#7e9cd8',
    window: '#16161d', popup: '#2a2a37', selected: '#363646', input_border: '#54546d', muted_text: '#c8c093',
    red: '#e46876', yellow: '#e6c384', green: '#98bb6c', cyan: '#7aa89f', blue: '#7e9cd8', purple: '#957fb8'
  }
}, {
  // github.com/kepano/flexoki
  name: 'Flexoki',
  light: {
    background: '#fffcf0', text: '#100f0f', primary: '#24837b',
    window: '#f2f0e5', hover: '#f2f0e5', selected: '#e6e4d9', border: '#dad8ce', input_border: '#cecdc3', muted_text: '#6f6e69',
    red: '#af3029', yellow: '#ad8301', green: '#66800b', cyan: '#24837b', blue: '#205ea6', purple: '#5e409d'
  },
  dark: {
    background: '#100f0f', text: '#cecdc3', primary: '#3aa99f',
    popup: '#1c1b1a', hover: '#282726', selected: '#343331', border: '#343331', input_border: '#403e3c', muted_text: '#878580',
    red: '#d14d41', yellow: '#d0a215', green: '#879a39', cyan: '#3aa99f', blue: '#4385be', purple: '#8b7ec8'
  }
}, {
  // github.com/sdras/night-owl-vscode-theme
  name: 'Night Owl',
  light: {
    background: '#fbfbfb', text: '#403f53', primary: '#4876d6',
    window: '#f0f0f0', selected: '#d3e8f8', border: '#d9d9d9', muted_text: '#5f7e97',
    red: '#de3d3b', yellow: '#daaa01', green: '#08916a', cyan: '#2aa298', blue: '#288ed7', purple: '#994cc3'
  },
  dark: {
    background: '#011627', text: '#d6deeb', primary: '#82aaff',
    popup: '#0b253a', selected: '#14344f', border: '#122d42', input_border: '#5f7e97', muted_text: '#89a4bb',
    red: '#ef5350', yellow: '#ffeb95', green: '#22da6e', cyan: '#7fdbca', blue: '#82aaff', purple: '#c792ea'
  }
}, {
  // github.com/ayu-theme/vscode-ayu
  name: 'Ayu Dark',
  dark: {
    background: '#10141c', text: '#bfbdb6', primary: '#e6b450',
    window: '#0d1017', popup: '#141821', border: '#1b1f29',
    red: '#f07178', yellow: '#ffb454', green: '#aad94c', cyan: '#95e6cb', blue: '#59c2ff', purple: '#d2a6ff'
  }
}, {
  // The one in github.com/microsoft/vscode
  name: 'Monokai',
  dark: {
    background: '#272822', text: '#f8f8f2', primary: '#f92672',
    window: '#1e1f1c', selected: '#414339', border: '#414339', input_border: '#75715e', muted_text: '#90908a',
    red: '#f92672', yellow: '#e6db74', green: '#a6e22e', cyan: '#66d9ef', blue: '#6796e6', purple: '#ae81ff'
  }
}, {
  // github.com/robb0wen/synthwave-vscode
  name: 'SynthWave ’84',
  dark: {
    background: '#262335', text: '#ffffff', primary: '#ff7edb',
    window: '#241b2f', popup: '#2a2139', selected: '#413e4e', input_border: '#495495', muted_text: '#b6b1b1',
    red: '#fe4450', yellow: '#fede5d', green: '#72f1b8', cyan: '#36f9f6', blue: '#03edf9', purple: '#ff7edb'
  }
}, {
  // github.com/wesbos/cobalt2-vscode
  name: 'Cobalt2',
  dark: {
    background: '#193549', text: '#ffffff', primary: '#ffc600',
    window: '#15232d', popup: '#122738', border: '#0d3a58', muted_text: '#aaaaaa',
    red: '#ff628c', yellow: '#ffc600', green: '#3ad900', cyan: '#80fcff', blue: '#0088ff', purple: '#fb94ff'
  }
}, {
  // github.com/raunofreiberg/vesper
  name: 'Vesper',
  dark: {
    background: '#101010', text: '#ffffff', primary: '#ffc799',
    popup: '#1c1c1c', hover: '#232323', selected: '#282828', muted_text: '#a0a0a0',
    red: '#ff8080', green: '#99ffe4'
  }
}, {
  name: 'High contrast',
  light: {
    background: '#ffffff', text: '#000000', primary: '#0000c8',
    border: '#000000', input_border: '#000000', muted_text: '#262626',
    red: '#a80000', yellow: '#6b4e00', green: '#005c00', cyan: '#005a66', blue: '#0000c8', purple: '#6a0099'
  },
  dark: {
    background: '#000000', text: '#ffffff', primary: '#ffff00',
    border: '#ffffff', input_border: '#ffffff', muted_text: '#e0e0e0',
    red: '#ff8080', yellow: '#ffff00', green: '#66ff66', cyan: '#66ffff', blue: '#99bbff', purple: '#e0a0ff'
  }
}]
