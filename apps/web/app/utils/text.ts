const NB = '\u00a0'

/** Предлоги и короткие слова не остаются в конце строки, тире не начинает её, число не отрывается от единицы */
export function nb(text: string): string {
  return text
    .replace(/(^|[\s(«])([а-яёіїєґ]{1,2}) (?=\S)/gi, `$1$2${NB}`)
    .replace(/(^|[\s(«\u00a0])([а-яёіїєґ]{1,2}) (?=\S)/gi, `$1$2${NB}`)
    .replace(/ — /g, `${NB}— `)
    .replace(/(\d) (?=[%а-яёіїєґ\d])/gi, `$1${NB}`)
}

/** Номер формы множественного числа. Порядок в словаре: один | несколько | много */
export function pluralRule(lang: string) {
  const rules = new Intl.PluralRules(lang)
  const met = new Set(Array.from({ length: 201 }, (_, n) => rules.select(n)))
  const order = (['zero', 'one', 'two', 'few', 'many', 'other'] as const).filter(c => met.has(c))
  return (n: number, forms: number) => {
    const i = order.indexOf(rules.select(Math.abs(n)))
    return Math.min(i < 0 ? order.length : i, forms - 1)
  }
}

/** 3:48, 1:02:05 */
export function clock(ms: number): string {
  const s = Math.max(0, Math.round(ms / 1000))
  const [h, m, sec] = [Math.floor(s / 3600), Math.floor((s % 3600) / 60), String(s % 60).padStart(2, '0')]
  return h ? `${h}:${String(m).padStart(2, '0')}:${sec}` : `${m}:${sec}`
}

const LATIN: Record<string, string> = {
  а: 'a', б: 'b', в: 'v', г: 'g', ґ: 'g', д: 'd', е: 'e', ё: 'e', є: 'ye', ж: 'zh', з: 'z', и: 'i', і: 'i', ї: 'yi', й: 'y', к: 'k', л: 'l', м: 'm', н: 'n',
  о: 'o', п: 'p', р: 'r', с: 's', т: 't', у: 'u', ф: 'f', х: 'h', ц: 'ts', ч: 'ch', ш: 'sh', щ: 'sch', ъ: '', ы: 'y', ь: '', э: 'e', ю: 'yu', я: 'ya',
}
/** Ник из имени: «Мира Ланская» — mira */
export function suggestHandle(name: string): string {
  const first = name.trim().toLowerCase().split(/\s+/)[0] ?? ''
  return [...first].map(c => LATIN[c] ?? c).join('').normalize('NFD').replace(/[^a-z0-9._-]/g, '').slice(0, 32)
}

/** Адрес для глаз: без https:// и косой черты в конце */
export const host = (url: string) => url.replace(/^https?:\/\//, '').replace(/\/$/, '')
export const firstName = (name: string) => name.trim().split(/\s+/)[0] ?? name
