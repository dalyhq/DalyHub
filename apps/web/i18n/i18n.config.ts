import { nb, pluralRule } from '../app/utils/text'

// Список приходит из nuxt.config: языки ищет сборка, в браузере папок нет.
// Отдельной строкой: имя с точкой после него сборка страниц не подставляет
declare const __LANGUAGES__: string[]
const known = __LANGUAGES__

export default defineI18nConfig(() => ({
  legacy: false,
  fallbackLocale: 'en',
  pluralRules: Object.fromEntries(known.map(l => [l, pluralRule(l)])),
  // Предлог не остаётся в конце строки, число не отрывается от единицы
  postTranslation: (s: unknown) => (typeof s === 'string' ? nb(s) : s) as string,
}))
