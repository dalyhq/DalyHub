import { existsSync, readdirSync } from 'node:fs'
import { join } from 'node:path'

const HOME = join(import.meta.dirname, '../../../locales')
const FIRST = ['ru', 'uk', 'en']

/** Языки сайта: папки в locales/. Основные — первыми, дальше по имени */
export function languages() {
  const place = (code: string) => (FIRST.includes(code) ? FIRST.indexOf(code) : FIRST.length)
  return readdirSync(HOME).filter(code => existsSync(join(HOME, code, 'site.json'))).map((code) => {
    const name = new Intl.DisplayNames([code], { type: 'language' }).of(code) ?? code
    return { code, name: name.charAt(0).toLocaleUpperCase(code) + name.slice(1), files: ['site.json', 'admin.json'].filter(f => existsSync(join(HOME, code, f))) }
  }).sort((a, b) => place(a.code) - place(b.code) || a.name.localeCompare(b.name))
}
