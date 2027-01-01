// Run the actual WebView code with a controllable frame clock.
const { readFileSync } = require('node:fs')
const { runInNewContext } = require('node:vm')
const assert = require('node:assert/strict')
const nodes = {}
const frames = []
const timers = new Set()
const sent = []
const ctx = {
  document: {
    getElementById: (id) =>
      (nodes[id] ??= {
        hidden: true,
        style: {},
        getContext() {
          return {}
        },
      }),
    querySelectorAll: () => [],
  },
  window: { ipc: { postMessage: (raw) => sent.push(JSON.parse(raw)) } },
  requestAnimationFrame: (cb) => frames.push(cb),
  setTimeout(cb) {
    timers.add(cb)
    return cb
  },
  clearTimeout(cb) {
    timers.delete(cb)
  },
  onresize: null,
  onkeydown: null,
}
for (const script of ['presentation', 'app'])
  runInNewContext(readFileSync(__dirname + '/../ui/' + script + '.js', 'utf8'), ctx)
const receive = ctx.window.receive
const tick = () => frames.splice(0).forEach((cb) => cb())
assert.deepEqual(sent.shift(), { cmd: 'ready' })
receive({ type: 'bind', frame: 1, i: 0, label: '截图', key: 'F9' })
tick()
assert.equal(sent.length, 0)
receive({ type: 'reset' })
tick()
assert.equal(sent.length, 0)
receive({ type: 'notice', frame: 2, text: '完成' })
receive({ type: 'session', frame: 3, kind: 'scroll' })
receive({ type: 'progress', text: '更新' })
tick()
tick()
assert.equal(nodes.popup.hidden, true)
assert.equal(nodes.progress.textContent, '更新')
assert.deepEqual(sent.splice(0), [{ cmd: 'display', frame: 3 }])
receive({ type: 'notice', frame: 4, text: '完成' })
// Some hidden WebViews only resume animation callbacks after being shown.
for (const cb of timers) cb()
tick()
tick()
assert.deepEqual(sent, [{ cmd: 'display', frame: 4 }])
assert.equal(timers.size, 0)
console.log('Popup, session, reset and delayed frame handling passed')

// The global clipboard shortcut should pin the selection while editing.
sent.length = 0
receive({ type: 'reset' })
ctx.innerWidth = nodes.canvas.width = 500
ctx.innerHeight = nodes.canvas.height = 300
ctx.document.createElement = () => ({
  getContext: () => ({ translate() {}, drawImage() {} }),
  toDataURL: () => 'data:image/png;base64,fixture',
})
const start = (mode = 'capture') =>
  runInNewContext(
    `page('editor'); img = {width:500,height:300}; box=whole(); pending=null;
    writing=null; mode='${mode}'; draw=toolbar=()=>{};`,
    ctx,
  )
const press = (key, ctrlKey = false) => ctx.onkeydown({ key, ctrlKey, preventDefault() {} })
for (const trigger of [
  () => press('t', true),
  () => press('p'),
  () => receive({ type: 'pinSelection' }),
  () => nodes.canvas.onpointerdown({ button: 1, clientX: 20, clientY: 20, preventDefault() {} }),
]) {
  start()
  trigger()
  trigger()
  assert.deepEqual(sent.splice(0), [
    { cmd: 'pin', src: 'data:image/png;base64,fixture', area: { x: 0, y: 0, w: 500, h: 300 } },
  ])
}
start()
runInNewContext('writing={}', ctx)
press('t', true)
receive({ type: 'pinSelection' })
assert.equal(sent.length, 0)
for (const [mode, cmd] of [
  ['quickCopy', 'copy'],
  ['ocr', 'pickText'],
]) {
  start(mode)
  press('a', true)
  assert.equal(sent.shift().cmd, cmd)
}
receive({ type: 'bind', frame: 5, i: 4, label: '截图并自动复制', key: 'Ctrl+F1' })
ctx.onkeydown({ key: 'F5', code: 'F5', preventDefault() {} })
assert.deepEqual(sent, [{ cmd: 'key', i: 4, key: 'F5' }])
console.log('Pin shortcuts, text editing, quick copy, OCR and shortcut remapping passed')
