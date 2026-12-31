// Уведомления, когда сайт закрыт. Страницы не кэширует: Хаб рядом и отвечает сразу.
self.addEventListener('install', () => self.skipWaiting())
self.addEventListener('activate', e => e.waitUntil(self.clients.claim()))

self.addEventListener('push', (e) => {
  let n = {}
  try { n = e.data.json() }
  catch { /* пустое уведомление всё равно надо показать: браузер это требует */ }
  e.waitUntil(self.registration.showNotification(n.title || 'DalyHub', {
    body: n.text || '', icon: '/icon-192.png', badge: '/icon-192.png', image: n.image || undefined, tag: n.id, data: { url: n.href || '/notifications' },
  }))
})
self.addEventListener('notificationclick', (e) => {
  e.notification.close()
  const url = new URL(e.notification.data?.url ?? '/', self.location.origin).href
  e.waitUntil(self.clients.matchAll({ type: 'window' }).then(async (all) => {
    const open = all.find(c => c.url.startsWith(self.location.origin))
    if (!open) return self.clients.openWindow(url)
    await open.focus()
    return open.navigate(url)
  }))
})
