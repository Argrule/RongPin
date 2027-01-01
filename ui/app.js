'use strict'
const $ = (id) => document.getElementById(id)
const send = (cmd, extra = {}) => window.ipc.postMessage(JSON.stringify({ cmd, ...extra }))
const paths = {
  more: 'M5 11h1v2H5zM11 11h1v2h-1zM17 11h1v2h-1z',
  line: 'M4 20L20 4',
  highlighter: 'M4 16L15 5l5 5L9 21H4Zm3-3 5 5M3 21h15',
  blur: 'M12 3C10 7 5 11 5 15a7 7 0 0 0 14 0C19 11 14 7 12 3ZM9 15q0 2 2 3',
  number: 'M12 3a9 9 0 1 0 0 18a9 9 0 1 0 0-18M10 10l2-2v8M10 16h4',
  eraser: 'M3 14l10-10 8 8-8 8H9zM8 9l8 8M12 20h9',
  scan: 'M8 3H5Q3 3 3 5V8M16 3H19Q21 3 21 5V8M21 16V19Q21 21 19 21H16M8 21H5Q3 21 3 19V16M7 12H17',
  ocr: 'M8 3H3V8M16 3H21V8M21 16V21H16M8 21H3V16M8 8H16M12 8V17M10 17H14',
  close: 'M5 5L19 19M19 5L5 19',
  pin: 'M13 3L21 11 18 12 14 16 14 20 4 10 8 10 12 6ZM9 15L3 21',
  scroll: 'M5 8V3H19V8M19 16V21H5V16M9 9L12 6 15 9M12 6V18M9 15L12 18 15 15',
  video: 'M4 5H14Q16 5 16 7V17Q16 19 14 19H4Q2 19 2 17V7Q2 5 4 5M16 10L22 6V18L16 14',
  box: 'M3 5H21V19H3Z',
  ellipse: 'M12 4a10 8 0 1 0 .01 0',
  arrow: 'M4 20L20 4M9 4H20V15',
  pen: 'M3 21L4 16 17 3Q18 2 19 3L21 5Q22 6 21 7L8 20ZM14 6L18 10',
  text: 'M4 7V4H20V7M12 4V20M8 20H16',
  mosaic: 'M3 3H9V9H3ZM15 3H21V9H15ZM9 9H15V15H9ZM3 15H9V21H3ZM15 15H21V21H15Z',
  undo: 'M4 10H14Q20 10 20 16V19M10 4L4 10 10 16',
  redo: 'M20 10H10Q4 10 4 16V19M14 4L20 10 14 16',
  save: 'M12 3V15M7 10L12 15 17 10M4 15V20H20V15',
  check: 'M4 12L9 17 20 6',
  move: 'M12 2V22M2 12H22M9 5L12 2 15 5M9 19L12 22 15 19M5 9L2 12 5 15M19 9L22 12 19 15',
}
const icon = (k) =>
  '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-linecap="round" stroke-linejoin="round" stroke-width="' +
  1.8 +
  '"><path d="' +
  paths[k] +
  '"/></svg>'
document.querySelectorAll('[data-i]').forEach((e) => (e.innerHTML = icon(e.dataset.i)))
let timer,
  pending = null,
  listen = -1
function tip(text) {
  const el = $('toast')
  el.textContent = text
  el.hidden = false
  clearTimeout(timer)
  timer = setTimeout(() => (el.hidden = true), 2700)
}
document.querySelectorAll('.drag').forEach(
  (el) =>
    (el.onmousedown = (e) => {
      if (!e.button && !e.target.closest('button')) send('drag')
    }),
)
document.oncontextmenu = (e) => {
  if (!e.target.closest('textarea')) e.preventDefault()
}
window.ondragover = (e) => e.preventDefault()
window.ondrop = (e) => e.preventDefault()
function page(which) {
  for (const name of ['editor', 'session', 'popup']) $(name).hidden = name !== which
  $('toast').hidden = true
}
const cv = $('canvas'),
  ctx = cv.getContext('2d'),
  tools = $('tools'),
  opts = $('options'),
  label = $('label')
let img = null,
  mode = '',
  windows = [],
  box = null,
  hover = null,
  drag = null,
  tool = '',
  marks = [],
  redo = [],
  draft = null,
  color = '#f44732',
  weight = 3,
  font = 24,
  writing = null,
  view = { x: 0, y: 0, k: 1 },
  file = false
const clamp = (n, l, r) => Math.max(l, Math.min(r, n))
const inside = (p, r) => r && p.x >= r.x && p.x <= r.x + r.w && p.y >= r.y && p.y <= r.y + r.h
const rect = (a, b) => ({
  x: Math.min(a.x, b.x),
  y: Math.min(a.y, b.y),
  w: Math.abs(a.x - b.x),
  h: Math.abs(a.y - b.y),
})
const whole = () => ({ x: 0, y: 0, w: img.width, h: img.height })
const cssRect = (r) => ({
  x: ((view.x + r.x * view.k) * innerWidth) / cv.width,
  y: ((view.y + r.y * view.k) * innerHeight) / cv.height,
  w: (r.w * view.k * innerWidth) / cv.width,
  h: (r.h * view.k * innerHeight) / cv.height,
})
function point(e) {
  return {
    x: clamp(Math.round(((e.clientX * cv.width) / innerWidth - view.x) / view.k), 0, img.width),
    y: clamp(Math.round(((e.clientY * cv.height) / innerHeight - view.y) / view.k), 0, img.height),
  }
}
function float(el, x, y) {
  el.style.left = clamp(x, 4, innerWidth - el.offsetWidth - 4) + 'px'
  el.style.top = clamp(y, 4, innerHeight - el.offsetHeight - 4) + 'px'
}
function arrange() {
  if (!img) return
  const width = file ? Math.round(innerWidth * devicePixelRatio) : img.width
  const height = file ? Math.round(innerHeight * devicePixelRatio) : img.height
  if (cv.width !== width) cv.width = width
  if (cv.height !== height) cv.height = height
  if (!file) {
    view = { x: 0, y: 0, k: 1 }
  } else {
    const k = Math.min((cv.width - 70) / img.width, (cv.height - 180) / img.height, 2)
    view = { x: (cv.width - img.width * k) / 2, y: (cv.height - img.height * k) / 2, k }
  }
  draw()
  positionTools()
}
onresize = () => {
  if (!$('editor').hidden && img) arrange()
}
let currentFrame = null,
  lastArea = null,
  extras = false,
  rgbMode = false,
  lastPointer = null
const widths = [2, 3, 5, 8, 12, 16, 24],
  fonts = [14, 18, 24, 32, 42, 56, 72]
function reveal(v) {
  window.afterFrame(() => {
    if (currentFrame === v.frame) send('display', { frame: v.frame })
  })
}
async function screen(v) {
  const source = document.createElement('canvas')
  try {
    await window.prepareImage(source, v)
  } catch {
    if (currentFrame === v.frame) send('cancel')
    return
  }
  if (currentFrame !== v.frame) return
  page('editor')
  img = source
  extras = false
  lastArea = v.lastArea
  lastPointer = null
  mode = v.kind || 'capture'
  file = v.type === 'image'
  hover = box = drag = draft = writing = null
  marks = []
  redo = []
  tool = ''
  pending = null

  windows = (v.windows || []).map((r) => {
    let x = r.x - v.area.x,
      y = r.y - v.area.y
    return rect(
      { x: Math.max(0, x), y: Math.max(0, y) },
      { x: Math.min(img.width, x + r.w), y: Math.min(img.height, y + r.h) },
    )
  })
  // Start with the same highlight as the first pointer event.
  if (!file && mode !== 'full' && v.cursor) hover = hit(v.cursor)
  tools.replaceChildren()
  opts.replaceChildren()
  label.hidden = true
  $('loupe').style.display = 'none'
  $('help').textContent =
    {
      ocr: '框选后直接贴图取字 · Ctrl + C 复制',
      quickCopy: '框选后自动复制 · Ctrl + A 全屏 · Esc 取消',
      scroll: '框选滚动区域，避开固定栏',
      record: '框选录制区域',
    }[mode] || '拖动框选 · 单击窗口 · Ctrl + A 全屏 · C 取色 · Esc 取消'
  if (file || mode === 'full') {
    box = whole()
    $('help').textContent = ''
    toolbar()
  }
  if (file && img.height > img.width * 2) tip('滚轮缩放 · 按住 Alt 拖动查看长图')
  arrange()
  reveal(v)
}
function paint(c, m) {
  const { a, b, type, color, size } = m
  c.save()
  c.lineWidth = size
  c.strokeStyle = c.fillStyle = color
  c.lineCap = c.lineJoin = 'round'
  const r = rect(a, b)
  c.beginPath()
  if (type === 'box') c.rect(r.x, r.y, r.w, r.h)
  if (type === 'ellipse') c.ellipse(r.x + r.w / 2, r.y + r.h / 2, r.w / 2, r.h / 2, 0, 0, 2 * Math.PI)
  if (type === 'line') {
    c.moveTo(a.x, a.y)
    c.lineTo(b.x, b.y)
  }
  if (type === 'number') {
    const radius = 10 + size
    c.arc(a.x, a.y, radius, 0, Math.PI * 2)
    c.fill()
    c.fillStyle = color === '#ffffff' ? '#202a2a' : '#fff'
    c.font = 'bold ' + Math.round(radius * 1.15) + 'px Arial'
    c.textAlign = 'center'
    c.textBaseline = 'middle'
    c.fillText(String(m.number), a.x, a.y, radius * 1.75)
    c.restore()
    return
  }
  if (type === 'blur' && r.w && r.h) {
    c.rect(r.x, r.y, r.w, r.h)
    c.clip()
    c.filter = 'blur(' + Math.max(2, size * 1.6) + 'px)'
    c.drawImage(img, 0, 0)
    c.restore()
    return
  }
  if (type === 'eraser') {
    const radius = size * 2 + 4
    for (const p of m.points) {
      c.moveTo(p.x + radius, p.y)
      c.arc(p.x, p.y, radius, 0, Math.PI * 2)
    }
    c.clip()
    c.clearRect(0, 0, img.width, img.height)
    c.drawImage(img, 0, 0)
    c.restore()
    return
  }
  if (type === 'pen' || type === 'highlighter') {
    if (type === 'highlighter') {
      c.globalAlpha = 0.4
      c.lineWidth = size * 4 + 6
    }
    c.moveTo(a.x, a.y)
    for (const p of m.points) c.lineTo(p.x, p.y)
    c.lineTo(b.x + 0.01, b.y)
  }
  if (type === 'arrow') {
    const t = Math.atan2(b.y - a.y, b.x - a.x),
      len = Math.min(Math.hypot(b.x - a.x, b.y - a.y) * 0.65, size * 4 + 9)
    c.moveTo(a.x, a.y)
    c.lineTo(b.x, b.y)
    for (const t2 of [t + 0.48, t - 0.48]) {
      c.moveTo(b.x, b.y)
      c.lineTo(b.x - len * Math.cos(t2), b.y - len * Math.sin(t2))
    }
  }
  if (type === 'text') {
    c.font = '600 ' + size + 'px "Microsoft YaHei UI",sans-serif'
    c.textBaseline = 'top'
    m.text.split('\n').forEach((line, i) => c.fillText(line, a.x, a.y + i * size * 1.25))
  }
  if (type === 'mosaic' && r.w && r.h) {
    const tmp = document.createElement('canvas')
    tmp.width = Math.max(1, Math.ceil(r.w / (size * 3 + 5)))
    tmp.height = Math.max(1, Math.ceil(r.h / (size * 3 + 5)))
    tmp.getContext('2d').drawImage(img, r.x, r.y, r.w, r.h, 0, 0, tmp.width, tmp.height)
    c.imageSmoothingEnabled = false
    c.drawImage(tmp, r.x, r.y, r.w, r.h)
  }
  c.stroke()
  c.restore()
}
function handles(r) {
  return ['nw', 'n', 'ne', 'e', 'se', 's', 'sw', 'w'].map((dir) => ({
    dir,
    x: r.x + (dir.includes('w') ? 0 : dir.includes('e') ? r.w : r.w / 2),
    y: r.y + (dir.includes('n') ? 0 : dir.includes('s') ? r.h : r.h / 2),
  }))
}
function handle(p) {
  return (
    box &&
    handles(box).find(
      (h) => Math.max(Math.abs(p.x - h.x), Math.abs(p.y - h.y)) < (7 * devicePixelRatio) / view.k,
    )
  )
}
function draw() {
  if (!img) return
  const c = ctx,
    r = box || hover
  c.fillStyle = '#20272c'
  c.fillRect(0, 0, cv.width, cv.height)
  c.save()
  c.translate(view.x, view.y)
  c.scale(view.k, view.k)
  c.drawImage(img, 0, 0)
  if (!file) {
    c.fillStyle = '#09111770'
    c.beginPath()
    c.rect(0, 0, img.width, img.height)
    if (r) c.rect(r.x, r.y, r.w, r.h)
    c.fill('evenodd')
  }
  $('badge').textContent = ''
  if (r) {
    c.save()
    c.beginPath()
    c.rect(r.x, r.y, r.w, r.h)
    c.clip()
    for (const m of marks) paint(c, m)
    if (draft) paint(c, draft)
    c.restore()
    const pixel = devicePixelRatio / view.k
    c.lineWidth = 1.6 * pixel
    c.strokeStyle = '#ff6638'
    c.strokeRect(r.x, r.y, r.w, r.h)
    if (box && !drag) {
      c.fillStyle = 'white'
      for (const h of handles(box)) {
        c.beginPath()
        c.arc(h.x, h.y, 3.6 * pixel, 0, 7)
        c.fill()
        c.stroke()
      }
    }
    const f = cssRect(r)
    $('badge').textContent = r.w + ' × ' + r.h + ' px'
    float($('badge'), f.x, f.y >= 36 ? f.y - 35 : f.y + 6)
  }
  c.restore()
}
function extract() {
  const out = document.createElement('canvas')
  out.width = box.w
  out.height = box.h
  const c = out.getContext('2d')
  c.translate(-box.x, -box.y)
  c.drawImage(img, 0, 0)
  for (const m of marks) paint(c, m)
  const src = out.toDataURL('image/png')
  if (src === 'data:,') throw Error('图片过大，请缩小选区')
  return src
}
function hideTools() {
  tools.style.visibility = opts.style.visibility = 'hidden'
}
function positionTools() {
  if (!box || !img || drag) return
  tools.style.visibility = opts.style.visibility = ''
  const r = cssRect(box),
    x = r.x + r.w - tools.offsetWidth,
    y = r.y + r.h + 11
  let below = y + tools.offsetHeight + opts.offsetHeight + 10 < innerHeight
  let top = below ? y : r.y - tools.offsetHeight - 12
  if (top < 6) top = Math.min(innerHeight - tools.offsetHeight - 14, r.y + r.h - tools.offsetHeight - 14)
  float(tools, x, top)
  float(
    opts,
    tools.offsetLeft,
    below ? tools.offsetTop + tools.offsetHeight + 6 : tools.offsetTop - opts.offsetHeight - 6,
  )
}
function toolButton(parent, key, title, fn, active = false, text = '', primary = false) {
  const b = document.createElement('button')
  b.title = title
  b.setAttribute('aria-label', title)
  b.className = primary ? 'primary' : active ? 'active' : ''
  b.innerHTML = (key ? icon(key) : '') + text
  b.onclick = fn
  parent.append(b)
  return b
}
function separator() {
  tools.insertAdjacentHTML('beforeend', '<span class="sep"></span>')
}
function toolbar() {
  tools.replaceChildren()
  opts.replaceChildren()
  if (!box) return
  if (mode === 'scroll' || mode === 'record') {
    toolButton(tools, 'close', '取消', cancel)
    if (mode === 'scroll')
      toolButton(tools, 'scroll', '开始长截图', () => begin('scroll'), false, '开始滚动拼接', true)
    else
      for (const k of ['mp4', 'gif'])
        toolButton(
          tools,
          'video',
          '开始录制',
          () => begin(k),
          false,
          '录制 ' + k.toUpperCase(),
          k === 'mp4',
        )
    positionTools()
    return
  }
  for (const [k, title] of Object.entries({
    move: '移动选区',
    box: '矩形',
    ellipse: '椭圆',
    arrow: '箭头',
    pen: '画笔',
    mosaic: '马赛克',
    text: '文字',
    ...(extras
      ? { line: '直线', highlighter: '荧光笔', blur: '模糊', number: '自动编号', eraser: '橡皮擦' }
      : {}),
  })) {
    const key = k === 'move' ? '' : k
    toolButton(
      tools,
      k,
      title,
      () => {
        finishText()
        tool = tool === key ? '' : key
        toolbar()
      },
      tool === key,
    )
  }
  toolButton(
    tools,
    'more',
    '更多标注工具',
    () => {
      extras = !extras
      if (!extras && ['line', 'highlighter', 'blur', 'number', 'eraser'].includes(tool)) tool = ''
      toolbar()
    },
    extras,
  )
  separator()
  toolButton(tools, 'undo', '撤销  Ctrl+Z', undo).disabled = !marks.length
  toolButton(tools, 'redo', '重做  Ctrl+Y', redoMark).disabled = !redo.length
  separator()
  toolButton(tools, 'ocr', '贴图并全选文字  O', recognize)
  if (!file && !marks.length && !writing) {
    toolButton(tools, 'scroll', '滚动长截图', () => {
      mode = 'scroll'
      toolbar()
    })
    toolButton(tools, 'video', '区域录制', () => {
      mode = 'record'
      toolbar()
    })
  }
  toolButton(tools, 'pin', '贴图  Ctrl + T / P / 中键', () => output('pin'))
  toolButton(tools, 'save', '保存  Ctrl+S', () => output('save'))
  toolButton(tools, 'close', '取消  Esc', cancel)
  toolButton(tools, 'check', '复制到剪贴板  Enter', () => output('copy'), false, '复制', true)
  if (tool) {
    if (!['mosaic', 'eraser', 'blur'].includes(tool)) {
      for (const c of ['#f44732', '#ffb31a', '#19b579', '#2984ff', '#aa54ec', '#182126', '#ffffff']) {
        const b = toolButton(
          opts,
          null,
          c,
          () => {
            color = c
            toolbar()
          },
          color === c,
        )
        b.classList.add('swatch')
        b.innerHTML = '<em style="background:' + c + '"></em>'
      }
      const picker = document.createElement('input')
      picker.type = 'color'
      picker.title = '自定义颜色'
      picker.style.cssText =
        'width:26px;height:25px;padding:1px;background:none;border:none;cursor:pointer'
      picker.value = color
      picker.oninput = () => (color = picker.value)
      opts.append(picker)
    }
    const sel = document.createElement('select'),
      isText = tool === 'text'
    for (const n of isText ? fonts : widths) {
      const op = new Option(n + ' px', n)
      sel.add(op)
    }
    sel.value = isText ? font : weight
    sel.onchange = () => {
      if (isText) font = +sel.value
      else weight = +sel.value
    }
    opts.append(sel)
  }
  positionTools()
}
function begin(kind) {
  send('session', { kind, area: box })
}
function finishText() {
  if (!writing) return
  const a = writing
  writing = null
  label.hidden = true
  if (label.value.trim()) {
    marks.push({ type: 'text', a, b: a, text: label.value, color, size: font })
    redo = []
  }
  draw()
  toolbar()
}
function undo() {
  if (marks.length) {
    redo.push(marks.pop())
    draw()
    toolbar()
  }
}
function redoMark() {
  if (redo.length) {
    marks.push(redo.pop())
    draw()
    toolbar()
  }
}
function cancel() {
  if (!pending) send('cancel')
}
function output(cmd) {
  if (pending || !box) return
  try {
    finishText()
    const src = marks.length ? extract() : undefined
    pending = cmd
    const pin = cmd === 'pin' || cmd === 'pickText'
    if (pin || cmd === 'copy') hideTools()
    send(cmd, { src, area: box, file, frame: currentFrame })
  } catch (e) {
    pending = null
    positionTools()
    tip(e.message)
  }
}
function recognize() {
  output('pickText')
}
function pinSelection() {
  if (box && !drag && !writing && !$('editor').hidden) output('pin')
}
function magnify(e, p) {
  lastPointer = e
  const node = $('loupe'),
    c = node.firstElementChild.getContext('2d')
  c.imageSmoothingEnabled = false
  c.fillStyle = '#222'
  c.fillRect(0, 0, 126, 84)
  c.drawImage(img, p.x - 10, p.y - 7, 21, 14, 0, 0, 126, 84)
  const rgb = c.getImageData(63, 45, 1, 1).data
  node.lastElementChild.textContent = rgbMode
    ? Array.from(rgb.slice(0, 3)).join(', ')
    : '#' +
      Array.from(rgb.slice(0, 3))
        .map((n) => n.toString(16).padStart(2, '0'))
        .join('')
        .toUpperCase()
  c.strokeStyle = '#ff5722'
  c.strokeRect(60.5, 42.5, 6, 6)
  node.style.display = 'block'
  float(
    node,
    e.clientX > innerWidth - 165 ? e.clientX - 156 : e.clientX + 19,
    e.clientY > innerHeight - 150 ? e.clientY - 135 : e.clientY + 19,
  )
}
function hit(p) {
  return windows.find((r) => inside(p, r)) || whole()
}
function selectDone() {
  $('help').textContent = ''
  hover = null
  $('loupe').style.display = 'none'
  draw()
  toolbar()
  if (mode === 'ocr' || mode === 'quickCopy') {
    const cmd = mode === 'ocr' ? 'pickText' : 'copy'
    mode = 'capture'
    output(cmd)
  }
}
function constrainImage() {
  const w = img.width * view.k,
    h = img.height * view.k
  view.x = w < cv.width ? (cv.width - w) / 2 : clamp(view.x, cv.width - w, 0)
  view.y = h < cv.height ? (cv.height - h) / 2 : clamp(view.y, cv.height - h, 0)
}
cv.onwheel = (e) => {
  if (tool && !drag && !writing && !pending && box) {
    e.preventDefault()
    const sizes = tool === 'text' ? fonts : widths
    const n =
      sizes[
        clamp(
          sizes.indexOf(tool === 'text' ? font : weight) + (e.deltaY < 0 ? 1 : -1),
          0,
          sizes.length - 1,
        )
      ]
    if (tool === 'text') font = n
    else weight = n
    toolbar()
    return
  }
  if (!file || pending || drag || writing || !img) return
  e.preventDefault()
  const min = Math.min((cv.width - 70) / img.width, (cv.height - 180) / img.height, 2)
  const x = e.clientX * devicePixelRatio,
    y = e.clientY * devicePixelRatio
  const k = clamp(view.k * (e.deltaY < 0 ? 1.2 : 1 / 1.2), min, 8)
  view.x = x - ((x - view.x) * k) / view.k
  view.y = y - ((y - view.y) * k) / view.k
  view.k = k
  constrainImage()
  draw()
  positionTools()
}
cv.onpointerdown = (e) => {
  if (e.button === 1 && img && inside(point(e), box)) {
    e.preventDefault()
    pinSelection()
    return
  }
  if (e.button || pending || !img) return
  if (writing) {
    finishText()
    return
  }
  const p = point(e),
    h = handle(p)
  if (file && e.altKey) {
    drag = { type: 'pan', x: e.clientX, y: e.clientY, ox: view.x, oy: view.y }
  } else if (!box || (!h && !inside(p, box))) {
    box = null
    marks = []
    redo = []
    tool = ''
    hover = hit(p)
    drag = { type: 'new', a: p }
  } else if (h) drag = { type: 'resize', a: p, dir: h.dir, original: box }
  else if (!tool) drag = { type: 'move', a: p, original: box }
  else if (tool === 'text') {
    writing = p
    label.hidden = false
    label.value = ''
    label.style.color = color === '#ffffff' ? '#555' : color
    label.style.fontSize = clamp((font * view.k) / devicePixelRatio, 14, 44) + 'px'
    float(label, e.clientX - 4, e.clientY - 4)
    label.focus()
    return
  } else {
    draft = {
      type: tool,
      number: tool === 'number' ? marks.filter((m) => m.type === 'number').length + 1 : undefined,
      a: p,
      b: p,
      points: [p],
      size: weight,
      color,
    }
    drag = { type: 'draw', a: p }
  }
  cv.setPointerCapture(e.pointerId)
  hideTools()
  $('help').textContent = ''
}
cv.onpointermove = (e) => {
  if (!img) return
  const p = point(e)
  if (!drag) {
    const h = handle(p)
    cv.style.cursor = h
      ? h.dir + '-resize'
      : inside(p, box)
        ? tool === 'text'
          ? 'text'
          : tool
            ? 'crosshair'
            : 'move'
        : 'crosshair'
    if (!box) {
      const next = hit(p)
      if (
        !hover ||
        hover.x !== next.x ||
        hover.y !== next.y ||
        hover.w !== next.w ||
        hover.h !== next.h
      ) {
        hover = next
        draw()
      }
      magnify(e, p)
    }
    return
  }
  const d = drag,
    a = d.a,
    o = d.original
  if (d.type === 'pan') {
    view.x = d.ox + (e.clientX - d.x) * devicePixelRatio
    view.y = d.oy + (e.clientY - d.y) * devicePixelRatio
    constrainImage()
  } else if (d.type === 'new') {
    if (e.shiftKey) {
      const size = Math.min(Math.abs(a.x - p.x), Math.abs(a.y - p.y))
      p.x = a.x + Math.sign(p.x - a.x) * size
      p.y = a.y + Math.sign(p.y - a.y) * size
    }
    box = rect(a, p)
    hover = null
    magnify(e, p)
  } else if (d.type === 'resize') {
    const dir = d.dir
    const x = dir.includes('w') ? clamp(p.x, 0, o.x + o.w - 2) : o.x,
      y = dir.includes('n') ? clamp(p.y, 0, o.y + o.h - 2) : o.y
    box = {
      x,
      y,
      w: dir.includes('e') ? Math.max(2, p.x - x) : o.x + o.w - x,
      h: dir.includes('s') ? Math.max(2, p.y - y) : o.y + o.h - y,
    }
  } else if (d.type === 'move') {
    box = {
      ...o,
      x: clamp(o.x + p.x - a.x, 0, img.width - o.w),
      y: clamp(o.y + p.y - a.y, 0, img.height - o.h),
    }
  } else if (draft) {
    draft.b = p
    if (tool === 'eraser') {
      const last = draft.points.at(-1)
      const count = Math.ceil(Math.hypot(p.x - last.x, p.y - last.y) / (draft.size * 2 + 4))
      for (let i = 1; i <= count; i++)
        draft.points.push({
          x: last.x + ((p.x - last.x) * i) / count,
          y: last.y + ((p.y - last.y) * i) / count,
        })
    } else if (tool === 'pen' || tool === 'highlighter') draft.points.push(p)
  }
  draw()
}
cv.onpointerup = (e) => {
  if (!drag || e.button) return
  const fresh = drag.type === 'new'
  if (fresh && (!box || box.w < 3 || box.h < 3)) box = hit(drag.a)
  if (draft) {
    marks.push(draft)
    redo = []
    draft = null
  }
  drag = null
  cv.releasePointerCapture(e.pointerId)
  if (fresh) selectDone()
  else {
    draw()
    toolbar()
  }
}
cv.onpointercancel = () => {
  drag = draft = null
  draw()
  toolbar()
}
cv.ondblclick = () => {
  if (box && !tool && mode === 'capture') output('copy')
}
cv.oncontextmenu = (e) => {
  e.preventDefault()
  escapeEditor()
}
function escapeEditor() {
  if (pending === 'pin' || pending === 'pickText') return send('cancel')
  if (drag) {
    drag = null
    draft = null
    cancel()
    return
  }
  if (writing) {
    label.value = ''
    finishText()
  } else if (tool) {
    tool = ''
    toolbar()
  } else if (['record', 'scroll'].includes(mode) && box) {
    mode = 'capture'
    toolbar()
  } else cancel()
}
label.onblur = finishText
tools.onmousedown = opts.onmousedown = (e) => {
  if (writing && e.target.closest('button')) e.preventDefault()
}
$('finish').onclick = () => {
  send('stop', { save: true })
  $('progress').textContent = '正在处理…'
}
$('discard').onclick = () => send('stop', { save: false })
onkeydown = (e) => {
  if (e.isComposing) return
  const k = e.key.toLowerCase()
  if (!$('popup').hidden) {
    e.preventDefault()
    if (k === 'escape') return send('cancel')
    if (listen < 0) return
    if (!/^(Key[A-Z]|Digit[0-9]|F([1-9]|1[0-9]|2[0-4]))$/.test(e.code)) return
    if (!e.ctrlKey && !e.altKey && !e.code.startsWith('F'))
      return ($('hint').textContent = '请搭配 Ctrl 或 Alt，或使用功能键')
    let key = [
      e.ctrlKey ? 'Ctrl' : '',
      e.altKey ? 'Alt' : '',
      e.shiftKey ? 'Shift' : '',
      e.code.replace(/^(Key|Digit)/, ''),
    ]
      .filter(Boolean)
      .join('+')
    send('key', { i: listen, key })
    return
  }
  if (k === 'f5' || (e.ctrlKey && k === 'r')) {
    e.preventDefault()
    return
  }
  if (!$('session').hidden) {
    if (k === 'escape') $('discard').click()
    else if (k === 'enter') $('finish').click()
    return
  }
  if (k === 'escape') {
    e.preventDefault()
    escapeEditor()
    return
  }
  if (pending) return
  if (writing) {
    if (k === 'enter' && !e.shiftKey) {
      e.preventDefault()
      finishText()
    }
    return
  }
  if (drag) return
  if (k === 'shift' && !e.repeat && lastPointer && $('loupe').style.display === 'block') {
    rgbMode = !rgbMode
    magnify(lastPointer, point(lastPointer))
    return
  }
  if ((k === ',' || k === '.') && !marks.length && !e.ctrlKey && !e.altKey) {
    send('history', { older: k === ',' })
    return
  }
  if (k === 'r' && !file && !e.ctrlKey && !marks.length) {
    if (!lastArea || lastArea.x + lastArea.w > img.width || lastArea.y + lastArea.h > img.height)
      return tip('没有可用的上次选区')
    box = { ...lastArea }
    selectDone()
    return
  }
  if (k === ' ' && box && !e.repeat) {
    e.preventDefault()
    if (tools.style.visibility === 'hidden') positionTools()
    else hideTools()
    return
  }
  if (!box && !e.ctrlKey && !e.metaKey && !e.altKey && ['w', 'a', 's', 'd'].includes(k)) {
    send('cursor', { x: k === 'a' ? -1 : k === 'd' ? 1 : 0, y: k === 'w' ? -1 : k === 's' ? 1 : 0 })
    return
  }
  if (!box && k === 'c' && $('loupe').style.display === 'block') {
    send('color', { text: $('loupe').lastElementChild.textContent })
    return
  }
  if (e.ctrlKey && k === 'a') {
    e.preventDefault()
    box = whole()
    selectDone()
    return
  }
  if (file && k === '0') {
    arrange()
    return
  }
  if (!box) return
  if (k === 'enter' || (e.ctrlKey && k === 'c')) {
    e.preventDefault()
    if (['record', 'scroll'].includes(mode)) begin(mode === 'record' ? 'mp4' : mode)
    else output('copy')
  } else if (e.ctrlKey && k === 's') {
    e.preventDefault()
    output(e.shiftKey ? 'quickSave' : 'save')
  } else if (e.ctrlKey && e.shiftKey && k === 'z') {
    marks = []
    redo = []
    draw()
    toolbar()
  } else if (e.ctrlKey && k === 'z') undo()
  else if (e.ctrlKey && k === 'y') redoMark()
  else if (((e.ctrlKey || e.metaKey) && k === 't') || (!e.ctrlKey && !e.metaKey && k === 'p')) {
    e.preventDefault()
    pinSelection()
  } else if (!e.ctrlKey && !e.metaKey && k === 'o') recognize()
  else if (k.startsWith('arrow')) {
    e.preventDefault()
    if (e.ctrlKey) {
      const d = e.shiftKey ? -1 : 1
      if (k === 'arrowleft' && box.x >= d && box.w + d >= 2) {
        box.x -= d
        box.w += d
      }
      if (k === 'arrowup' && box.y >= d && box.h + d >= 2) {
        box.y -= d
        box.h += d
      }
      if (k === 'arrowright') box.w = clamp(box.w + d, 2, img.width - box.x)
      if (k === 'arrowdown') box.h = clamp(box.h + d, 2, img.height - box.y)
      draw()
      positionTools()
      return
    }
    const n = e.shiftKey ? 10 : 1
    box.x = clamp(box.x + (k === 'arrowright' ? n : k === 'arrowleft' ? -n : 0), 0, img.width - box.w)
    box.y = clamp(box.y + (k === 'arrowdown' ? n : k === 'arrowup' ? -n : 0), 0, img.height - box.h)
    draw()
    positionTools()
  }
}
window.receive = (v) => {
  if (v.frame != null) currentFrame = v.frame
  switch (v.type) {
    case 'card':
      window.makeCard(v.text)
      break
    case 'pinSelection':
      pinSelection()
      break
    case 'bind':
    case 'notice':
      page('popup')
      listen = v.type === 'bind' ? v.i : -1
      $('prompt').textContent = listen >= 0 ? v.label + '  ·  ' + v.key : v.text
      $('hint').textContent = listen >= 0 ? '按下新组合键，Esc 取消' : ''
      reveal(v)
      break
    case 'reset':
      currentFrame = null
      page('')
      if (img) img.width = img.height = 0
      img = box = pending = writing = drag = null
      cv.width = cv.height = 1
      marks = []
      redo = []
      listen = -1
      break
    case 'image':
    case 'screen':
      screen(v)
      break
    case 'session':
      page('session')
      $('progress').textContent =
        v.kind === 'scroll' ? '请缓慢向下滚动，保留重叠区域' : v.kind.toUpperCase() + '   00:00'
      img = null
      cv.width = cv.height = 1
      reveal(v)
      break
    case 'progress':
      $('progress').textContent = v.text
      break
    case 'error':
    case 'tip':
      if (pending) positionTools()
      pending = null
      tip(v.text)
      break
    case 'abort':
      pending = null
      break
  }
}
$('popupClose').onclick = () => send('cancel')
send('ready')
