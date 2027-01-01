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
