// Exercise the offline page's renderers without a browser or npm dependencies.
import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import test from 'node:test'
import { runInNewContext } from 'node:vm'

const page = new URL('../../docs/design/cli-preview.html', import.meta.url)
const html = readFileSync(page, 'utf8')
function script(id) {
  const blocks = [...html.matchAll(new RegExp('<script id="' + id + '"[^>]*>([\\s\\S]*?)</script>', 'g'))]
  assert.equal(blocks.length, 1, 'Expected one script block for ' + id)
  return blocks[0][1]
}

const snapshots = script('rust-output')
const renderers = script('preview-renderers') +
  '\n;({ scenes, snapshots, snapshotKey, outputStreams, designOutput, rustOutput })'

function loadPreview(mode, platform, width) {
  const controls = {
    'rust-output': { textContent: snapshots },
    platform: { value: platform },
    width: { value: width },
    frame: { value: '70' },
  }
  const document = {
    getElementById: id => controls[id],
    body: { classList: { contains: name => name === 'mono' && mode === 'plain' } },
  }
  return runInNewContext(renderers, { document }, { filename: page.pathname })
}

// A colored span can include padding in Rust. Preserve every space and newline
// but ignore foreground color on trailing spaces and all styles in mono mode.
function visible(markup, mode) {
  if (mode === 'plain') return markup.replace(/<span class="[^"]+">|<\/span>/g, '')
  return markup.replace(/( +)<\/span>/g, '</span>$1')
}

for (const mode of ['ansi', 'plain']) {
  test('CLI preview matches ' + mode + ' snapshots', () => {
    const covered = new Set()
    for (const platform of ['Windows', 'Unix']) {
      for (const width of ['40', '80']) {
        const preview = loadPreview(mode, platform, width)
        const ids = new Set()
        for (const item of preview.scenes) {
          assert(!ids.has(item.id), 'Duplicate scenario ' + item.id)
          ids.add(item.id)
          if (!item.cmd) continue
          const key = preview.snapshotKey(item.id)
          const label = [mode, key, platform, width].join('/')
          const sample = preview.snapshots[mode][key]
          assert(sample, 'Missing Rust snapshot for ' + label)
          covered.add(key)
          const streams = [...preview.outputStreams(item)]
          assert.deepEqual(Object.keys(sample).sort(), [...streams].sort(), label + ' streams')
          if (mode === 'plain') {
            for (const text of Object.values(sample)) assert.doesNotMatch(text, /\x1b/, label)
          }
          for (const stream of streams.length === 1 ? ['all'] : ['all', ...streams]) {
            const expected = visible(preview.designOutput(item, stream), mode)
            const actual = visible(preview.rustOutput(item.id, stream), mode)
            assert.equal(actual, expected, label + '/' + stream)
          }
        }
      }
    }
    const keys = Object.keys(JSON.parse(snapshots)[mode])
    assert.deepEqual([...covered].sort(), keys.sort(), 'Unreachable snapshot')
  })
}
