export default defineNuxtRouteMiddleware(async (to) => {
  const hub = useHub()
  if (!hub.boot) await hub.load()
  if (hub.offline || !hub.boot) return
  // Приглашение, новый пароль и причину отказа открывают без входа
  if (/^\/(i|reset|friends)\//.test(to.path) || to.path === '/error') return
  // Пустой Хаб ждёт хозяина
  if (hub.boot.setup) return to.path === '/setup' ? undefined : navigateTo({ path: '/setup', query: to.query.code ? { code: to.query.code } : {} })
  if (to.path === '/setup') return navigateTo('/')
  if (!hub.me) return to.path === '/login' ? undefined : navigateTo({ path: '/login', query: to.fullPath === '/' ? {} : { next: to.fullPath } })
  // Приложение может попросить войти заново, хотя человек уже вошёл
  if (to.path === '/login' && !to.query.request) return navigateTo('/')
  if (to.path === '/manage') return navigateTo(hub.isAdmin ? '/manage/services' : '/')
  if (/^\/(manage|welcome)/.test(to.path) && !hub.isAdmin) return navigateTo('/')
})
