// Exercise the shipped pin handlers with deterministic geometry and an in-memory clipboard.
const { readFileSync } = require('node:fs')
const { runInNewContext } = require('node:vm')
const assert = require('node:assert/strict')
const nodes = {}
const sent = []
const frames = []
const el = () => ({ style: {}, hidden: true, setPointerCapture() {}, replaceChildren() {}, append() {} })
const ctx = {
  window: { ipc: { postMessage: (raw) => sent.push(JSON.parse(raw)) } },
  document: { querySelector: (id) => (nodes[id] ??= el()), createElement: el },
  requestAnimationFrame(cb) {
    frames.push(cb)
  },
  setTimeout() {},
  clearTimeout() {},
  innerWidth: 240,
  innerHeight: 120,
  onkeydown: null,
  onresize: null,
  onblur: null,
  oncontextmenu: null,
}
runInNewContext(readFileSync(__dirname + '/../ui/presentation.js', 'utf8'), ctx)
runInNewContext(readFileSync(__dirname + '/../ui/pin.js', 'utf8'), ctx)
const img = nodes.canvas
img.width = img.height = 0
img.getContext = () => ({ drawImage() {}, putImageData() {} })
const image = { naturalWidth: 480, naturalHeight: 240 }
ctx.Image = class {
  constructor() {
    return image
  }
}
const pointer = (x, y) => ({ clientX: x, clientY: y, button: 0, buttons: 1, pointerId: 1 })
const key = (key) => ctx.onkeydown({ key, ctrlKey: true, preventDefault() {} })
async function test() {
  image.decode = async () => {}
  const decoding = ctx.window.receive({ src: 'fixture', selectAll: true, frame: 7 })
  assert.equal(img.hidden, true)
  assert.equal(frames.length, 0)
  key('c')
  assert.equal(sent.length, 1)
  await decoding
  assert.equal(img.hidden, false)
  frames.shift()()
  assert.deepEqual(sent, [{ cmd: 'ready' }])
  frames.shift()()
  assert.deepEqual(sent.at(-1), { cmd: 'display', frame: 7 })
  await ctx.window.receive({ shown: true })
  frames.shift()()
  assert.equal(sent.length, 2)
  frames.shift()()
  assert.deepEqual(sent.at(-1), { cmd: 'painted' })
  await ctx.window.receive({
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
  assert.equal(sent.at(-1).destroy, true)
  img.ondblclick({ ...pointer(300, 100), shiftKey: true })
  assert.equal(sent.at(-1).cmd, 'thumb')
  img.onwheel({ deltaY: 1, ctrlKey: true, preventDefault() {} })
  assert.equal(img.style.opacity, '0.95')
  await ctx.window.receive({ reset: true, zoom: 100 })
  assert.equal(img.style.opacity, '1')
  nodes.nav.onclick({ target: { dataset: { do: 'crop' } } })
  img.onpointerdown(pointer(260, 200))
  img.onpointermove(pointer(60, 90))
  img.onpointerup(pointer(60, 90))
  assert.deepEqual(sent.at(-1), { cmd: 'crop', area: { x: 60, y: 50, w: 200, h: 110 } })
  key('z')
  assert.equal(sent.at(-1).cmd, 'undo')
  key('w')
  assert.deepEqual(sent.pop(), { cmd: 'close' })
  image.decode = async () => {
    throw Error('bad image')
  }
  await ctx.window.receive({ src: 'bad', frame: 8 })
  assert.equal(frames.length, 0)
  assert.deepEqual(sent.at(-1), { cmd: 'decodeError' })
  console.log('Pin presentation, selection, zoom, reverse drag, copy and double-click passed')
}
test().catch((e) => {
  console.error(e)
  process.exitCode = 1
})
