// Exercise the shipped pin handlers with deterministic geometry and an in-memory clipboard.
const { readFileSync } = require('node:fs')
const { runInNewContext } = require('node:vm')
const assert = require('node:assert/strict')
const nodes = {}
const sent = []
const el = () => ({ style: {}, hidden: true, setPointerCapture() {}, replaceChildren() {}, append() {} })
const ctx = {
  window: { ipc: { postMessage: (raw) => sent.push(JSON.parse(raw)) } },
  document: { querySelector: (id) => (nodes[id] ??= el()), createElement: el },
  setTimeout() {},
  clearTimeout() {},
  innerWidth: 240,
  innerHeight: 120,
  onkeydown: null,
  onresize: null,
  onblur: null,
  oncontextmenu: null,
}
runInNewContext(readFileSync(__dirname + '/../ui/pin.js', 'utf8'), ctx)
const img = nodes.img
img.naturalWidth = 480
img.naturalHeight = 240
const pointer = (x, y) => ({ clientX: x, clientY: y, button: 0, buttons: 1, pointerId: 1 })
const key = (key) => ctx.onkeydown({ key, ctrlKey: true, preventDefault() {} })
ctx.window.receive({ src: 'fixture', selectAll: true })
key('c')
assert.equal(sent.length, 1)
ctx.window.receive({
  lines: [
    { text: '图片文字', x: 0, y: 20, w: 160, h: 40, edges: [0, 40, 80, 120, 160] },
    { text: 'ABC', x: 180, y: 20, w: 60, h: 40, edges: [180, 200, 220, 240] },
    { text: '下一行', x: 0, y: 80, w: 120, h: 40, edges: [0, 40, 80, 120] },
  ],
})
assert.deepEqual(sent.at(-1), { cmd: 'copyText', text: '图片文字 ABC\n下一行' })
img.onpointerdown(pointer(72, 15))
img.onpointermove(pointer(45, 15))
img.onpointerup()
key('c')
assert.equal(sent.at(-1).text, '文字')
ctx.innerWidth = 480
ctx.innerHeight = 320
ctx.onresize()
img.onpointerdown(pointer(110, 130))
img.onpointermove(pointer(50, 74))
img.onpointerup()
key('c')
assert.equal(sent.at(-1).text, '片文字 ABC\n下一行')
img.ondblclick(pointer(90, 77))
key('c')
assert.equal(sent.at(-1).text, '图片文字')
img.onpointerdown(pointer(300, 35))
img.onpointerup()
key('c')
assert.equal(sent.at(-1).cmd, 'copy')
img.ondblclick(pointer(350, 39))
assert.equal(sent.at(-1).cmd, 'close')
console.log('Pin selection, zoom, reverse drag, copy and double-click passed')
