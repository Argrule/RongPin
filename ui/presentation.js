// Hidden WebViews may suspend animation callbacks. A fallback may reveal a
// transparent host, but is only armed after its content (including images) is ready.
window.afterFrame = function afterFrame(callback, timeout = 50) {
  let done = false
  const finish = () => {
    if (done) return
    done = true
    clearTimeout(timer)
    callback()
  }
  const timer = setTimeout(finish, timeout)
  requestAnimationFrame(() => requestAnimationFrame(finish))
}

// Copy into the canvas synchronously, before releasing WebView2's read-only mapping.
const bridge = window.chrome?.webview
bridge?.addEventListener('sharedbufferreceived', (event) => {
  const buffer = event.getBuffer()
  try {
    window.receive({ ...event.additionalData, buffer })
  } finally {
    bridge.releaseBuffer(buffer)
  }
})

window.prepareImage = async function prepareImage(canvas, v) {
  const ctx = canvas.getContext('2d')
  if (v.buffer) {
    const [width, height] = v.pixels
    canvas.width = width
    canvas.height = height
    ctx.putImageData(new ImageData(new Uint8ClampedArray(v.buffer), width, height), 0, 0)
    return
  }
  const image = new Image()
  if (image.decode) {
    image.src = v.src
    await image.decode()
  } else {
    await new Promise((resolve, reject) => {
      image.onload = resolve
      image.onerror = reject
      image.src = v.src
    })
  }
  if (!image.naturalWidth || !image.naturalHeight) throw Error('图片解码失败')
  canvas.width = image.naturalWidth
  canvas.height = image.naturalHeight
  ctx.drawImage(image, 0, 0)
}
