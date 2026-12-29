// The map at the top of the page, sending the link to a computer, and a way to stop the music from further down.
(() => {
  'use strict'
  const map = document.querySelector('.map'), steps = [...map.querySelectorAll('a')], head = document.createElement('i')
  const parts = steps.map((a) => document.getElementById(a.hash.slice(1)))
  map.append(head)
  let tops = []
  // as wide as its part of the page is long, like a section in the app's map
  function measure() {
    const y = parts.map((p) => p.getBoundingClientRect().top + scrollY), end = document.documentElement.scrollHeight
    tops = [...y.map((t, i) => (i ? t : 0)), end]
    steps.forEach((a, i) => { a.style.flexGrow = Math.round(tops[i + 1] - tops[i]) })
    follow()
  }
  function follow() {
    const most = document.documentElement.scrollHeight - innerHeight
    // the line read at the top of the page is its first, at the end of the page its last
    const y = scrollY + innerHeight * (most > 0 ? scrollY / most : 0)
    let i = tops.findLastIndex((t) => t <= y + 1)
    i = Math.max(0, Math.min(i, steps.length - 1))
    steps.forEach((a, k) => {
      a.classList.toggle('past', k < i)
      if (k === i) a.setAttribute('aria-current', 'true')
      else a.removeAttribute('aria-current')
    })
    const a = steps[i], part = Math.min(1, Math.max(0, (y - tops[i]) / (tops[i + 1] - tops[i])))
    head.style.transform = `translateX(${a.offsetLeft + a.offsetWidth * part - 1}px)`
  }
  let asked = 0
  addEventListener('scroll', () => { asked ||= requestAnimationFrame(() => { asked = 0; follow() }) }, { passive: true })
  new ResizeObserver(measure).observe(document.body)
  measure()

  const send = document.querySelector('.send')
  send?.addEventListener('click', async () => {
    const url = document.querySelector('link[rel=canonical]').href
    try {
      if (navigator.share) return await navigator.share({ title: document.title, url })
      await navigator.clipboard.writeText(url)
      send.textContent = send.dataset.done
    } catch { /* closed without choosing anyone */ }
  })

  // what the stage plays goes on while the page is read
  const mini = document.querySelector('.mini'), stage = document.getElementById('stage')
  let on = false, seen = true
  const show = () => { mini.hidden = !on || seen }
  if (mini && stage) {
    addEventListener('stage', (e) => { on = e.detail.playing; mini.querySelector('span').textContent = e.detail.name; show() })
    new IntersectionObserver(([e]) => { seen = e.isIntersecting; show() }).observe(stage)
    mini.onclick = () => window.stage.stop()
  }
})()
