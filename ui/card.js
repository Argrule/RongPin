// Clipboard content is drawn as plain text. Never interpret markup or fetch URLs.
window.makeCard = function makeCard(text) {
  const post = (value) => window.ipc.postMessage(JSON.stringify(value))
  const canvas = document.createElement('canvas')
  const ctx = canvas.getContext('2d')
  const raw = text.trim()
  let hex = /^#([0-9a-f]{3}|[0-9a-f]{6})$/i.exec(raw)?.[1]
  const rgb = /^(?:rgb\(\s*)?(\d{1,3})\s*,\s*(\d{1,3})\s*,\s*(\d{1,3})\s*\)?$/i.exec(raw)
  if (rgb && rgb.slice(1).every((n) => +n <= 255))
    hex = rgb
      .slice(1)
      .map((n) => (+n).toString(16).padStart(2, '0'))
      .join('')
  if (hex) {
    if (hex.length === 3) hex = Array.from(hex, (c) => c + c).join('')
    canvas.width = 320
    canvas.height = 195
    ctx.fillStyle = '#fff'
    ctx.fillRect(0, 0, 320, 195)
    ctx.fillStyle = '#' + hex
    ctx.fillRect(0, 0, 320, 110)
    ctx.fillStyle = '#213334'
    ctx.font = 'bold 24px Consolas, monospace'
    ctx.fillText('#' + hex.toUpperCase(), 18, 144)
    ctx.font = '18px Consolas, monospace'
    ctx.fillText(
      'RGB  ' +
        hex
          .match(/../g)
          .map((c) => parseInt(c, 16))
          .join(', '),
      18,
      174,
    )
  } else {
    const font = '20px "Microsoft YaHei UI", sans-serif'
    ctx.font = font
    const rows = []
    let longest = 0
    for (const line of text.replace(/\r\n?/g, '\n').replace(/\t/g, '    ').split('\n')) {
      let row = '',
        w = 0
      for (const ch of line) {
        const step = ctx.measureText(ch).width
        if (w + step > 700) {
          rows.push(row)
          row = ''
          w = 0
        }
        row += ch
        w += step
        longest = Math.max(longest, w)
      }
      rows.push(row)
    }
    if (rows.length > 240) {
      post({ cmd: 'cardError' })
      return
    }
    canvas.width = Math.max(200, Math.ceil(longest) + 48)
    canvas.height = rows.length * 32 + 36
    ctx.fillStyle = '#fff8db'
    ctx.fillRect(0, 0, canvas.width, canvas.height)
    ctx.fillStyle = '#f8713c'
    ctx.fillRect(0, 0, 5, canvas.height)
    ctx.font = font
    ctx.fillStyle = '#253334'
    rows.forEach((line, i) => ctx.fillText(line, 24, 41 + i * 32, canvas.width - 44))
  }
  post({ cmd: 'card', src: canvas.toDataURL('image/png') })
}
