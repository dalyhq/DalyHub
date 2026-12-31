import tailwindcss from '@tailwindcss/vite'
import { languages } from './i18n/languages'

// i18n.config.ts читают и браузер, и сборка страниц
const known = { __LANGUAGES__: JSON.stringify(languages().map(l => l.code)) }
const hub = process.env.DALYHUB_DEV_API ?? 'http://127.0.0.1:8300'

// Один SPA: собранную статику отдаёт сам Хаб. Иконки, шрифты и картинки лежат внутри сборки: Хаб работает и без интернета
export default defineNuxtConfig({
  compatibilityDate: '2026-12-01',
  ssr: false,
  devtools: { enabled: false },
  modules: ['@pinia/nuxt', '@nuxtjs/i18n', '@nuxt/icon', '@nuxt/eslint', '@vueuse/nuxt'],
  css: ['~/assets/css/main.css'],
  components: [{ path: '~/components', pathPrefix: false }],

  app: {
    head: {
      htmlAttrs: { lang: 'ru' },
      title: 'DalyHub',
      meta: [
        { name: 'viewport', content: 'width=device-width, initial-scale=1, viewport-fit=cover' },
        { name: 'color-scheme', content: 'dark' },
        { name: 'theme-color', content: '#0D0D0C' },
        { name: 'robots', content: 'noindex' },
        { name: 'apple-mobile-web-app-title', content: 'DalyHub' },
      ],
      link: [
        { rel: 'icon', sizes: '32x32', href: '/favicon-32.png' },
        { rel: 'icon', type: 'image/svg+xml', href: '/favicon.svg' },
        { rel: 'apple-touch-icon', href: '/apple-touch-icon.png' },
        { rel: 'manifest', href: '/manifest.webmanifest' },
      ],
    },
  },

  devServer: { port: 3300 },
  nitro: {
    replace: known,
    devProxy: { '/api': { target: `${hub}/api`, ws: true }, '/oauth': { target: `${hub}/oauth` }, '/.well-known': { target: `${hub}/.well-known` } },
  },
  // Страницы одинаково пусты до запуска: хватает index.html, а папка на каждый адрес добавляла бы перенаправление на «/адрес/»
  hooks: { 'prerender:routes': ({ routes }) => { for (const r of routes) if (r !== '/' && !r.endsWith('.html')) routes.delete(r) } },
  vite: { define: known, plugins: [tailwindcss()], server: { strictPort: true } },
  typescript: { strict: true },

  i18n: {
    defaultLocale: 'ru',
    strategy: 'no_prefix',
    detectBrowserLanguage: { useCookie: true, cookieKey: 'dh_lang', fallbackLocale: 'en' },
    // Язык — папка в locales/ в корне репозитория
    langDir: '../../../locales',
    locales: languages().map(({ code, name, files }) => ({ code, language: code, name, files: files.map(f => `${code}/${f}`) })),
  },

  icon: {
    provider: 'none',
    serverBundle: false,
    fallbackToApi: false,
    mode: 'svg',
    clientBundle: { scan: { globInclude: ['app/**/*.{vue,ts}'] }, sizeLimitKb: 256 },
  },

  eslint: { config: { stylistic: false } },
})
