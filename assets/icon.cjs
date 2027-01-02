// Deterministically render the RongPin multi-size Windows icon (16..256 px)
// Minimalist layered glassmorphism ("Obsidian Aurora · Frosted Glass Pin"):
// - Continuous-curvature superellipse squircle in deep obsidian-aurora with titanium bezel
// - Tilted luminous apricot-coral-rose back plane
// - Overlapping frosted crystal-pearl front plane with warm subsurface diffusion & 3D coral pin sphere
const fs = require('node:fs')
const path = require('node:path')

const clamp = (x, a = 0, b = 1) => (x < a ? a : x > b ? b : x)
const smoothstep = (e0, e1, x) => {
  const t = clamp((x - e0) / (e1 - e0))
  return t * t * (3 - 2 * t)
}
const mix = (a, b, t) => a + (b - a) * t
const mix3 = (a, b, t) => [mix(a[0], b[0], t), mix(a[1], b[1], t), mix(a[2], b[2], t)]

function rot(x, y, cx, cy, deg) {
  const r = (deg * Math.PI) / 180
  const c = Math.cos(r),
    s = Math.sin(r)
  const dx = x - cx,
    dy = y - cy
  return [cx + dx * c - dy * s, cy + dx * s + dy * c]
}

function sdRoundBox(px, py, cx, cy, hw, hh, r) {
  const dx = Math.abs(px - cx) - (hw - r)
  const dy = Math.abs(py - cy) - (hh - r)
  return Math.hypot(Math.max(dx, 0), Math.max(dy, 0)) + Math.min(Math.max(dx, dy), 0) - r
}

function sdCircle(px, py, cx, cy, r) {
  return Math.hypot(px - cx, py - cy) - r
}

function sdSuperellipse(px, py, cx, cy, r, p = 4.5) {
  const dx = Math.abs(px - cx) / r
  const dy = Math.abs(py - cy) / r
  if (dx < 1e-6 && dy < 1e-6) return -r
  const qp = Math.pow(dx, p) + Math.pow(dy, p)
  const q = Math.pow(qp, 1 / p)
  const factor = Math.pow(qp, 1 / p - 1) / r
  const gx = dx > 1e-6 ? Math.pow(dx, p - 1) * factor : 0
  const gy = dy > 1e-6 ? Math.pow(dy, p - 1) * factor : 0
  const g = Math.hypot(gx, gy)
  return g > 1e-6 ? (q - 1) / g : -r
}

function renderFrame(s) {
  const aa = 100 / s
  const small = s <= 24
  const tiny = s <= 16
  const maskStride = Math.ceil(s / 32) * 4
  const buf = Buffer.alloc(40 + s * s * 4 + s * maskStride)

  buf.writeUInt32LE(40, 0)
  buf.writeInt32LE(s, 4)
  buf.writeInt32LE(s * 2, 8)
  buf.writeUInt16LE(1, 12)
  buf.writeUInt16LE(32, 14)
  buf.writeUInt32LE(s * s * 4 + s * maskStride, 20)

  const maskOffset = 40 + s * s * 4
  const R = small ? 47.6 : 45.6

  const [c1x, c1y, hw1, r1, c2x, c2y, hw2, r2, pxC, pyC, pr] = tiny
    ? [38.5, 39.0, 23.5, 7.2, 59.0, 59.0, 24.2, 7.5, 70.0, 48.0, 5.4]
    : small
      ? [39.5, 40.0, 22.4, 7.0, 58.5, 58.5, 23.0, 7.4, 69.5, 47.5, 4.8]
      : [40.5, 41.0, 20.8, 7.0, 58.0, 58.0, 21.6, 7.5, 69.0, 47.0, 4.15]

  for (let y = 0; y < s; y++) {
    const rowFlip = s - 1 - y
    for (let x = 0; x < s; x++) {
      const u = ((x + 0.5) * 100) / s
      const v = ((y + 0.5) * 100) / s

      const dBg = sdSuperellipse(u, v, 50, 50, R, 4.5)
      const covBg = 1 - smoothstep(-0.65 * aa, 0.65 * aa, dBg)
      if (covBg <= 0.002) {
        const byteIdx = maskOffset + rowFlip * maskStride + (x >> 3)
        buf[byteIdx] |= 0x80 >> (x & 7)
        continue
      }

      // 1. Deep obsidian-indigo canvas with dual internal aurora
      const t = clamp((u * 0.38 + v * 0.86) / 122)
      let col = mix3([29, 38, 64], [11, 15, 27], t)
      const gWarm = Math.exp(-(Math.pow((u - 34) / 31, 2) + Math.pow((v - 34) / 31, 2)))
      const gCool = Math.exp(-(Math.pow((u - 70) / 34, 2) + Math.pow((v - 70) / 34, 2)))
      col = mix3(col, [255, 98, 56], 0.3 * gWarm)
      col = mix3(col, [56, 189, 248], 0.22 * gCool)

      // 2. Back tilted (-11.5 deg) luminous sunrise-coral-rose plane
      const [ru, rv] = rot(u, v, c1x, c1y, -11.5)
      const dBsh = sdRoundBox(ru - 0.8, rv - 2.8, c1x, c1y, hw1, hw1, r1)
      col = mix3(col, [5, 7, 15], 0.38 * (1 - smoothstep(-2.2, 3.2, dBsh)))

      const dBack = sdRoundBox(ru, rv, c1x, c1y, hw1, hw1, r1)
      const covBack = 1 - smoothstep(-0.65 * aa, 0.65 * aa, dBack)
      if (covBack > 0) {
        const bt = clamp(((ru - (c1x - hw1)) * 0.58 + (rv - (c1y - hw1)) * 0.82) / (2.5 * hw1))
        const bCol =
          bt < 0.48
            ? mix3([255, 188, 102], [255, 94, 54], bt / 0.48)
            : mix3([255, 94, 54], [238, 42, 90], (bt - 0.48) / 0.52)
        col = mix3(col, bCol, covBack)
        if (!small) {
          const bRim = (1 - smoothstep(0, 1.15 * aa, Math.abs(dBack + 0.55 * aa))) * clamp(1.15 - bt)
          col = mix3(col, [255, 236, 204], 0.52 * bRim * covBack)
        }
      }

      // 3. Elevation shadow cast by front frosted crystal plane
      const dFsh = sdRoundBox(u - 1.2, v - 3.4, c2x, c2y, hw2, hw2, r2)
      col = mix3(col, [5, 7, 16], 0.48 * (1 - smoothstep(-2.4, 3.4, dFsh)))

      // 4. Front frosted pearl-crystal plane with subsurface warm diffusion
      const dFront = sdRoundBox(u, v, c2x, c2y, hw2, hw2, r2)
      const covFront = 1 - smoothstep(-0.65 * aa, 0.65 * aa, dFront)
      if (covFront > 0) {
        const bleed = smoothstep(8.5, -11.0, dBack)
        const diag = clamp(((u - (c2x - hw2)) * 0.55 + (v - (c2y - hw2)) * 0.75) / (2.4 * hw2))
        const iceGlass = mix3([250, 253, 255], [218, 231, 248], diag)
        const peachRefract = mix3([255, 198, 178], [255, 140, 146], clamp(diag * 1.2))
        const glass = mix3(iceGlass, peachRefract, 0.56 * bleed)
        const alphaGlass = small ? 0.95 : 0.93 - 0.06 * diag
        col = mix3(col, glass, alphaGlass * covFront)

        const fRimW = (small ? 1.4 : 1.2) * aa
        const fRim = 1 - smoothstep(0, fRimW, Math.abs(dFront + 0.6 * aa))
        col = mix3(col, [255, 255, 255], mix(0.95, 0.42, diag) * fRim * covFront)

        // 5. Anodized coral magnetic pin sphere
        const dPsh = sdCircle(u - 0.3, v - 1.3, pxC, pyC, pr)
        col = mix3(col, [145, 42, 38], 0.26 * (1 - smoothstep(-0.9, 1.9, dPsh)) * covFront)

        const dDot = sdCircle(u, v, pxC, pyC, pr)
        const covDot = 1 - smoothstep(-0.65 * aa, 0.65 * aa, dDot)
        if (covDot > 0) {
          const dt = clamp(((u - (pxC - pr)) * 0.6 + (v - (pyC - pr)) * 0.8) / (2.2 * pr))
          let dCol = mix3([255, 156, 84], [240, 56, 48], dt)
          if (!small) {
            const glint = Math.exp(
              -(
                Math.pow((u - (pxC - pr * 0.32)) / (pr * 0.42), 2) +
                Math.pow((v - (pyC - pr * 0.32)) / (pr * 0.42), 2)
              )
            )
            dCol = mix3(dCol, [255, 232, 210], 0.45 * glint)
          }
          col = mix3(col, dCol, covDot * covFront)
        }
      }

      // 6. Directional titanium-glass outer bezel
      const bezelW = (small ? 1.35 : 1.15) * aa
      const bezel = 1 - smoothstep(0, bezelW, Math.abs(dBg + 0.55 * aa))
      if (bezel > 0) {
        const bDir = clamp((u * 0.4 + v * 0.7) / 110)
        const bCol = mix3([175, 196, 242], [76, 98, 148], bDir)
        col = mix3(col, bCol, (small ? 0.72 : 0.58) * bezel)
      }

      const p = 40 + rowFlip * s * 4 + x * 4
      buf[p] = Math.round(clamp(col[2] / 255) * 255)
      buf[p + 1] = Math.round(clamp(col[1] / 255) * 255)
      buf[p + 2] = Math.round(clamp(col[0] / 255) * 255)
      buf[p + 3] = Math.round(covBg * 255)
      if (buf[p + 3] === 0) {
        const byteIdx = maskOffset + rowFlip * maskStride + (x >> 3)
        buf[byteIdx] |= 0x80 >> (x & 7)
      }
    }
  }
  return buf
}

const sizes = [16, 24, 32, 48, 64, 128, 256]
const head = Buffer.alloc(6 + 16 * sizes.length)
head.writeUInt16LE(1, 2)
head.writeUInt16LE(sizes.length, 4)

let offset = head.length
const bitmaps = sizes.map((s, i) => {
  const buf = renderFrame(s)
  const entry = 6 + i * 16
  head[entry] = head[entry + 1] = s % 256
  head.writeUInt16LE(1, entry + 4)
  head.writeUInt16LE(32, entry + 6)
  head.writeUInt32LE(buf.length, entry + 8)
  head.writeUInt32LE(offset, entry + 12)
  offset += buf.length
  return buf
})

fs.writeFileSync(path.join(__dirname, 'rongpin.ico'), Buffer.concat([head, ...bitmaps]))
