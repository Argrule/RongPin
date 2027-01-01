'use strict'
const send = (cmd, fields = {}) => window.ipc.postMessage(JSON.stringify({ cmd, ...fields }))
const pic = document.querySelector('canvas'),
  selection = document.querySelector('#selection')
const menu = document.querySelector('nav'),
  busy = document.querySelector('#busy'),
  note = document.querySelector('output')
const sample = document.querySelector('#sample')
let opacity = 100,
  rgbMode = false,
  pixel = ''
function sampleColor(e) {
  const f = layout()
  const x = Math.floor((e.clientX - f.x) / f.k),
    y = Math.floor((e.clientY - f.y) / f.k)
  if (x < 0 || x >= pic.width || y < 0 || y >= pic.height) {
    sample.hidden = true
    return
  }
  const ctx = sample.firstElementChild.getContext('2d', { willReadFrequently: true })
  ctx.clearRect(0, 0, 11, 7)
  ctx.drawImage(pic, x - 5, y - 3, 11, 7, 0, 0, 11, 7)
  const rgb = Array.from(ctx.getImageData(5, 3, 1, 1).data).slice(0, 3)
  pixel = rgbMode
    ? rgb.join(', ')
    : '#' +
      rgb
        .map((n) => n.toString(16).padStart(2, '0'))
        .join('')
        .toUpperCase()
  sample.lastElementChild.textContent = pixel
  sample.style.left = Math.max(0, Math.min(e.clientX + 12, innerWidth - 122)) + 'px'
  sample.style.top = Math.max(0, Math.min(e.clientY + 12, innerHeight - 104)) + 'px'
  sample.hidden = false
}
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
  const k = Math.min(innerWidth / pic.width, innerHeight / pic.height)
  return { k, x: (innerWidth - k * pic.width) / 2, y: (innerHeight - k * pic.height) / 2 }
}
function hit(e, nearest = false) {
  if (!pic.width) return null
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
  if (!pic.width) return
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
  if (v.src || v.buffer) {
    if (pic.width) {
      drag = anchor = end = deferredDoubleClick = null
      lines = []
      pending = true
      copyWhenReady = false
      selection.replaceChildren()
      clearTimeout(wait)
      wait = setTimeout(() => (busy.hidden = !pending), 500)
    }
    chooseAll = v.selectAll
    try {
      await window.prepareImage(pic, v)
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
  } else if (v.tip || v.zoom) {
    if (v.reset) {
      opacity = 100
      pic.style.opacity = '1'
    }
    tip(v.tip || v.zoom + '%')
  }
}
let lastPoint = null,
  cropping = false
const cropBox = document.querySelector('#crop')
function cropMode(active) {
  cropping = active
  cropBox.hidden = true
  pic.style.cursor = active ? 'crosshair' : 'move'
  drag = null
  if (active) tip('拖出裁剪区域，Esc 取消')
}
function cropRect(e) {
  const f = layout()
  const fit = (v, offset, max) => Math.max(0, Math.min(max, Math.round((v - offset) / f.k)))
  const x1 = fit(drag.x, f.x, pic.width),
    y1 = fit(drag.y, f.y, pic.height)
  const x2 = fit(e.clientX, f.x, pic.width),
    y2 = fit(e.clientY, f.y, pic.height)
  const rect = { x: Math.min(x1, x2), y: Math.min(y1, y2), w: Math.abs(x1 - x2), h: Math.abs(y1 - y2) }
  Object.assign(cropBox.style, {
    left: f.x + rect.x * f.k + 'px',
    top: f.y + rect.y * f.k + 'px',
    width: rect.w * f.k + 'px',
    height: rect.h * f.k + 'px',
  })
  cropBox.hidden = false
  return rect
}
function cursor(e) {
  pic.style.cursor = !e.altKey && hit(e) ? 'text' : 'move'
}
pic.onpointerdown = (e) => {
  if (!menu.hidden) {
    menu.hidden = true
    return
  }
  if (e.button !== 0 && e.button !== 1) return
  if (e.button === 1) {
    e.preventDefault()
    send('reset')
    return
  }
  sample.hidden = true
  deferredDoubleClick = null
  if (cropping) {
    drag = { x: e.clientX, y: e.clientY }
    pic.setPointerCapture(e.pointerId)
    return
  }
  const pos = e.altKey ? null : hit(e)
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
  if (cropping) {
    if (drag) cropRect(e)
    return
  }
  if (e.altKey && !e.buttons) sampleColor(e)
  else sample.hidden = true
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
pic.onpointerup = (e) => {
  if (cropping && drag) {
    const area = cropRect(e)
    cropMode(false)
    if (area.w > 1 && area.h > 1) send('crop', { area })
  }
  drag = null
}
pic.onpointercancel = () => cropMode(false)
pic.ondblclick = (e) => {
  if (e.shiftKey) {
    send('thumb')
    return
  }
  if (pending) {
    deferredDoubleClick = { clientX: e.clientX, clientY: e.clientY }
    return
  }
  const pos = hit(e)
  if (!pos) {
    send('close', { destroy: true })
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
  if (cmd === 'crop') cropMode(true)
  else if (cmd === 'text') copyText()
  else if (cmd === 'all') all()
  else send(cmd)
}
onblur = () => {
  if (cropping) cropMode(false)
  sample.hidden = true
  menu.hidden = true
  drag = null
}
onresize = paint
function resize(up, fade) {
  if (fade) {
    opacity = Math.max(15, Math.min(100, opacity + (up ? 5 : -5)))
    pic.style.opacity = String(opacity / 100)
    tip('不透明度 ' + opacity + '%')
  } else send('zoom', { by: up ? 1.1 : 1 / 1.1 })
}
pic.onwheel = (e) => {
  e.preventDefault()
  resize(e.deltaY < 0, e.ctrlKey || e.metaKey)
}
window.onkeyup = (e) => {
  if (e.key === 'Alt') sample.hidden = true
}
pic.onpointerleave = () => {
  sample.hidden = true
  lastPoint = null
}
onkeydown = (e) => {
  const key = e.key.toLowerCase(),
    ctrl = e.ctrlKey || e.metaKey
  if (cropping) {
    if (key === 'escape') cropMode(false)
    return
  }
  if (key === 'escape') {
    if (!menu.hidden) menu.hidden = true
    else send('close', { destroy: e.shiftKey })
    return
  }
  if (key === 'alt' && lastPoint && !drag) {
    e.preventDefault()
    sampleColor(lastPoint)
    return
  }
  if (!sample.hidden && key === 'shift' && !e.repeat && lastPoint) {
    rgbMode = !rgbMode
    sampleColor(lastPoint)
    return
  }
  if (!sample.hidden && !ctrl && key === 'c') {
    send('copyText', { text: pixel })
    sample.hidden = true
    return
  }
  if (['+', '=', '-'].includes(key)) {
    e.preventDefault()
    resize(key !== '-', ctrl)
    return
  }
  if (!ctrl) {
    const cmd = {
      1: 'rotateRight',
      2: 'rotateLeft',
      3: 'flipX',
      4: 'flipY',
      5: 'gray',
      6: 'invert',
      0: 'reset',
      ' ': 'edit',
    }[key]
    if (cmd && !e.repeat) {
      e.preventDefault()
      send(cmd)
    }
    if (key.startsWith('arrow')) {
      e.preventDefault()
      const n = e.shiftKey ? 10 : 1
      send('nudge', {
        x: key === 'arrowleft' ? -n : key === 'arrowright' ? n : 0,
        y: key === 'arrowup' ? -n : key === 'arrowdown' ? n : 0,
      })
    }
    return
  }
  if (!['a', 'c', 's', 'w', 'v', 'z'].includes(key)) return
  e.preventDefault()
  if (key === 'w') send('close')
  else if (key === 'v') send('replace')
  else if (key === 'z') send('undo')
  else if (key === 'a') all()
  else if (key === 's') send(e.shiftKey ? 'quickSave' : 'save')
  else if (!e.shiftKey && (anchor || (pending && chooseAll))) copyText()
  else send('copy')
}
send('ready')
