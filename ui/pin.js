'use strict'
const send = (cmd, fields = {}) => window.ipc.postMessage(JSON.stringify({ cmd, ...fields }))
const pic = document.querySelector('img'),
  selection = document.querySelector('#selection')
const menu = document.querySelector('nav'),
  busy = document.querySelector('#busy'),
  note = document.querySelector('output')
let lines = [],
  anchor = null,
  end = null,
  drag = null,
  pending = true,
  chooseAll = false,
  copyWhenReady = false,
  deferredDoubleClick = null,
  timer
let wait = setTimeout(() => {
  busy.hidden = !pending
}, 500)
function tip(text) {
  clearTimeout(timer)
  note.textContent = text
  timer = setTimeout(() => (note.textContent = ''), text.length > 15 ? 3500 : 900)
}
// Translate pointer and highlight positions through the same object-fit rectangle.
function layout() {
  const k = Math.min(innerWidth / pic.naturalWidth, innerHeight / pic.naturalHeight)
  return { k, x: (innerWidth - k * pic.naturalWidth) / 2, y: (innerHeight - k * pic.naturalHeight) / 2 }
}
function hit(e, nearest = false) {
  if (!pic.naturalWidth) return null
  const f = layout(),
    x = (e.clientX - f.x) / f.k,
    y = (e.clientY - f.y) / f.k
  let best = Infinity,
    idx = -1
  for (let i = 0; i < lines.length; i++) {
    const r = lines[i]
    const dy = Math.max(r.y - y, 0, y - r.y - r.h),
      dx = Math.max(r.x - x, 0, x - r.x - r.w)
    if (!nearest && (dy > 1 / f.k || dx > 1 / f.k)) continue
    const distance = dy * 4 + dx + Math.abs(y - r.y - r.h / 2) * 0.08
    if (distance < best) {
      best = distance
      idx = i
    }
  }
  if (idx < 0) return null
  const r = lines[idx]
  let col = 0
  while (col < r.chars.length - 1 && x >= r.edges[col + 1]) col++
  return { line: idx, col }
}
function ranges() {
  if (!anchor || !end) return []
  let a = anchor,
    b = end
  if (a.line > b.line || (a.line === b.line && a.col > b.col)) [a, b] = [b, a]
  const list = []
  for (let i = a.line; i <= b.line; i++) {
    const r = lines[i]
    list.push({ r, from: i === a.line ? a.col : 0, to: i === b.line ? b.col + 1 : r.chars.length })
  }
  return list
}
function text() {
  let result = '',
    prev
  for (const { r, from, to } of ranges()) {
    if (prev)
      result += Math.abs(prev.y + prev.h / 2 - r.y - r.h / 2) < Math.min(prev.h, r.h) / 2 ? ' ' : '\n'
    result += r.chars.slice(from, to).join('')
    prev = r
  }
  return result
}
function paint() {
  selection.replaceChildren()
  if (!pic.naturalWidth) return
  const f = layout()
  for (const { r, from, to } of ranges()) {
    const el = document.createElement('div')
    Object.assign(el.style, {
      left: f.x + r.edges[from] * f.k + 'px',
      top: f.y + r.y * f.k + 'px',
      width: (r.edges[to] - r.edges[from]) * f.k + 'px',
      height: r.h * f.k + 'px',
    })
    selection.append(el)
  }
}
function all() {
  if (pending) {
    chooseAll = true
    return
  }
  if (!lines.length) {
    tip('未识别到文字')
    return
  }
  anchor = { line: 0, col: 0 }
  end = { line: lines.length - 1, col: lines.at(-1).chars.length - 1 }
  paint()
}
function copyText() {
  if (pending && chooseAll) {
    copyWhenReady = true
    return
  }
  const str = text()
  if (str) send('copyText', { text: str })
  else if (!pending) tip('未选中文字')
}
window.receive = async (v) => {
  if (v.src) {
    chooseAll = v.selectAll
    try {
      await window.prepareImage(pic, v.src)
    } catch {
      send('decodeError')
      return
    }
    pic.hidden = false
    paint()
    window.afterFrame(() => send('display', { frame: v.frame }))
  } else if (v.shown) {
    window.afterFrame(() => send('painted'), 400)
  } else if (v.lines || v.error) {
    clearTimeout(wait)
    busy.hidden = true
    pending = false
    lines = (v.lines || [])
      .filter((r) => r.text && r.edges.length === Array.from(r.text).length + 1)
      .map((r) => ({ ...r, chars: Array.from(r.text) }))
    if (deferredDoubleClick) {
      const event = deferredDoubleClick
      deferredDoubleClick = null
      pic.ondblclick(event)
      return
    }
    if (v.error) tip(v.error)
    else if (chooseAll) {
      all()
      if (copyWhenReady && lines.length) copyText()
    } else if (lastPoint) cursor(lastPoint)
  } else if (v.tip || v.zoom) tip(v.tip || v.zoom + '%')
}
let lastPoint = null
function cursor(e) {
  pic.style.cursor = !e.altKey && hit(e) ? 'text' : 'move'
}
pic.onpointerdown = (e) => {
  if (!menu.hidden) {
    menu.hidden = true
    return
  }
  if (e.button !== 0 && e.button !== 1) return
  deferredDoubleClick = null
  const pos = e.altKey || e.button === 1 ? null : hit(e)
  drag = { x: e.clientX, y: e.clientY, pos }
  if (pos) {
    if (!e.shiftKey || !anchor) anchor = pos
    end = pos
    pic.setPointerCapture(e.pointerId)
  } else {
    anchor = end = null
  }
  chooseAll = false
  copyWhenReady = false
  paint()
}
pic.onpointermove = (e) => {
  lastPoint = e
  if (!drag || !e.buttons) {
    drag = null
    cursor(e)
    return
  }
  if (drag.pos) {
    end = hit(e, true)
    paint()
    return
  }
  if (Math.hypot(e.clientX - drag.x, e.clientY - drag.y) >= 3) {
    drag = null
    send('drag')
  }
}
pic.onpointerup = pic.onpointercancel = () => {
  drag = null
}
pic.ondblclick = (e) => {
  if (pending) {
    deferredDoubleClick = { clientX: e.clientX, clientY: e.clientY }
    return
  }
  const pos = hit(e)
  if (!pos) {
    send('close')
    return
  }
  anchor = { line: pos.line, col: 0 }
  end = { line: pos.line, col: lines[pos.line].chars.length - 1 }
  paint()
}
oncontextmenu = (e) => {
  e.preventDefault()
  menu.querySelector('[data-do=text]').disabled = !anchor
  menu.querySelector('[data-do=all]').disabled = !lines.length
  menu.hidden = false
  menu.style.left = Math.max(0, Math.min(e.clientX, innerWidth - menu.offsetWidth)) + 'px'
  menu.style.top = Math.max(0, Math.min(e.clientY, innerHeight - menu.offsetHeight)) + 'px'
}
menu.onclick = (e) => {
  const cmd = e.target.dataset.do
  if (!cmd) return
  menu.hidden = true
  if (cmd === 'text') copyText()
  else if (cmd === 'all') all()
  else send(cmd)
}
onblur = () => {
  menu.hidden = true
  drag = null
}
onresize = paint
pic.onwheel = (e) => {
  e.preventDefault()
  send('zoom', { by: e.deltaY > 0 ? 1 / 1.1 : 1.1 })
}
onkeydown = (e) => {
  const key = e.key.toLowerCase()
  if (key === 'escape') {
    if (!menu.hidden) menu.hidden = true
    else send('close')
    return
  }
  if (!e.ctrlKey && !e.metaKey) return
  if (!['a', 'c', 's', 'w'].includes(key)) return
  e.preventDefault()
  if (key === 'w') send('close')
  else if (key === 'a') all()
  else if (key === 's') send('save')
  else if (!e.shiftKey && (anchor || (pending && chooseAll))) copyText()
  else send('copy')
}
send('ready')
