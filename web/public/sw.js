// Only for notifications. They arrive empty: what to show is read from the server at that moment.

addEventListener('install', () => skipWaiting())
addEventListener('activate', (event) => event.waitUntil(clients.claim()))

async function compose() {
  let pending
  try {
    const response = await fetch('/api/conversations', { signal: AbortSignal.timeout(8000) })
    if (!response.ok) throw new Error()
    pending = (await response.json()).pending
  } catch {
    // signed out, or the server cannot be reached: the notification must appear anyway
    return { title: 'Una richiesta aspetta te', body: 'Apri RustDot per vederla.', path: '/' }
  }
  if (pending.length === 0) {
    return { title: 'Nessuna richiesta in attesa', body: 'Quando serve la tua conferma, lo vedi qui.', path: '/' }
  }
  const last = pending.at(-1)
  if (pending.length === 1) return { title: `Da approvare: ${last.label}`, body: last.title, path: `/incarichi/${last.conversation_id}` }
  return { title: `${pending.length} richieste aspettano te`, body: `Ultima: ${last.label}, ${last.title}`, path: '/' }
}

// the page announces the first notification, which must appear even while looking at RustDot
let first = false
addEventListener('message', () => (first = true))

async function show() {
  const [note, pages, subscription] = await Promise.all([
    compose(),
    clients.matchAll({ type: 'window' }),
    registration.pushManager.getSubscription(),
  ])
  // who is looking at RustDot already sees the request, but Apple blocks sites that stay silent
  const apple = subscription?.endpoint.includes('.push.apple.com/')
  if (!first && !apple && pages.some((page) => page.focused)) return
  first = false
  await registration.showNotification(note.title, {
    body: note.body,
    icon: '/icon-192.png',
    lang: 'it',
    tag: 'conferma', // one notification that is always up to date, not a pile
    renotify: true,
    data: note.path,
  })
}

async function open(path) {
  const [page] = await clients.matchAll({ type: 'window' })
  if (!page) return clients.openWindow(`/#${path}`)
  page.postMessage({ open: path })
  await page.focus()
}

addEventListener('push', (event) => event.waitUntil(show()))
addEventListener('notificationclick', (event) => {
  event.notification.close()
  event.waitUntil(open(event.notification.data))
})
