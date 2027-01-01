// Render the RongPin viewfinder mark into an uncompressed multi-size Windows icon.
const fs = require('node:fs')
const sizes = [16, 24, 32, 48, 64, 128, 256],
  head = Buffer.alloc(6 + 16 * sizes.length)
head.writeUInt16LE(1, 2)
head.writeUInt16LE(sizes.length, 4)
let offset = head.length
const bitmaps = sizes.map((s, i) => {
  const entry = 6 + i * 16,
    buf = Buffer.alloc(40 + s * s * 4 + s * Math.ceil(s / 32) * 4)
  head[entry] = head[entry + 1] = s % 256
  head[entry + 4] = 1
  head[entry + 6] = 32
  head.writeUInt32LE(buf.length, entry + 8)
  head.writeUInt32LE(offset, entry + 12)
  offset += buf.length
  const u = (v, o) => buf.writeUInt32LE(v, o)
  u(40, 0)
  u(s, 4)
  u(s * 2, 8)
  buf[12] = 1
  buf[14] = 32
  u(s * s * 4, 20)
  for (let y = 0; y < s; y++)
    for (let x = 0; x < s; x++) {
      let c = [0, 0, 0],
        n = 0
      for (let j = 0; j < 4; j++)
        for (let k = 0; k < 4; k++) {
          const a = ((x + (j + 0.5) / 4) * 100) / s,
            b = ((y + (k + 0.5) / 4) * 100) / s,
            dx = Math.abs(a - 50),
            dy = Math.abs(b - 50)
          if (Math.hypot(Math.max(dx - 23, 0), Math.max(dy - 23, 0)) > 25) continue
          const l = Math.min(dx, dy),
            r = Math.max(dx, dy)
          const white =
            (r >= 24 &&
              r <= 32 &&
              l >= 8 &&
              Math.hypot(Math.max(dx - 20, 0), Math.max(dy - 20, 0)) <= 12 &&
              Math.hypot(Math.max(dx - 20, 0), Math.max(dy - 20, 0)) >= 4) ||
            Math.hypot(r - 28, l - 8) < 4 ||
            Math.hypot(dx, dy) < 12
          const rgb = white ? [255, 255, 255] : [255 - b * 0.13, 127 - b * 0.64, 68 - b * 0.28]
          n++
          rgb.forEach((v, i) => (c[i] += v))
        }
      const p = 40 + ((s - 1 - y) * s + x) * 4
      for (let q = 0; q < 3; q++) buf[p + q] = Math.round(c[2 - q] / n) || 0
      buf[p + 3] = Math.round((n * 255) / 16)
    }
  return buf
})
fs.writeFileSync(__dirname + '/rongpin.ico', Buffer.concat([head, ...bitmaps]))
