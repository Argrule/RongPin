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

window.prepareImage = async function prepareImage(image, src) {
  if (image.decode) {
    image.src = src
    await image.decode()
  } else {
    await new Promise((resolve, reject) => {
      image.onload = resolve
      image.onerror = reject
      image.src = src
    })
  }
  if (!image.naturalWidth || !image.naturalHeight) throw new Error('图片解码失败')
}
