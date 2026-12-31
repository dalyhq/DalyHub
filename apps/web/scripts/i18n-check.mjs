// Словари сайта: каждый ключ из кода есть, лишних нет, подстановки одинаковые. ru, uk и en переведены целиком, остальным пропуски можно
import { existsSync, readFileSync, readdirSync } from 'node:fs'
import { join } from 'node:path'

const root = join(import.meta.dirname, '..')
const home = join(root, '../../locales')
const flat = (o, p = '', out = {}) => { for (const [k, v] of Object.entries(o)) typeof v === 'object' ? flat(v, `${p}${k}.`, out) : (out[p + k] = v); return out }
const read = file => (existsSync(file) ? flat(JSON.parse(readFileSync(file, 'utf8'))) : {})
const dict = Object.fromEntries(readdirSync(home).filter(l => existsSync(join(home, l, 'site.json'))).map(l => [l, { ...read(join(home, l, 'site.json')), ...read(join(home, l, 'admin.json')) }]))
const code = readdirSync(join(root, 'app'), { recursive: true }).filter(f => /\.(vue|ts)$/.test(f)).map(f => readFileSync(join(root, 'app', f), 'utf8')).join('\n')
const problems = []
const params = s => [...new Set(s.match(/\{\w+\}/g) ?? [])].sort().join()
for (const l of Object.keys(dict)) {
  if (l === 'ru') continue
  for (const k of Object.keys(dict.ru)) if (!(k in dict[l])) { if (['uk', 'en'].includes(l)) problems.push(`${l}: нет ${k}`) } else if (params(dict.ru[k]) !== params(dict[l][k])) problems.push(`${l}: подстановки ${k}`)
  for (const k of Object.keys(dict[l])) if (!(k in dict.ru)) problems.push(`${l}: лишний ${k}`)
}
const sections = [...new Set(Object.keys(dict.ru).map(k => k.split('.')[0]))].join('|')
// `:id="source.id"` и `v-if="apps.any"` — переменные шаблона, а не ключи
const used = new Set([...code.matchAll(new RegExp(`(?<!(?::|v-)[\\w-]+=)['"]((?:${sections})(?:\\.\\w+)+)['"]`, 'g'))].map(m => m[1]))
const dynamic = [...code.matchAll(new RegExp('`((?:' + sections + ')\\.[^`]*\\$\\{[^`]*)`', 'g'))].map(m => new RegExp(`^${m[1].replaceAll('.', '\\.').replace(/\$\{[^}]*\}/g, '\\w+')}$`))
for (const k of used) if (!(k in dict.ru) && !(`${k}.0` in dict.ru)) problems.push(`в коде есть, в словаре нет: ${k}`)
for (const k of Object.keys(dict.ru)) if (!used.has(k) && !used.has(k.replace(/\.\d+$/, '')) && !dynamic.some(r => r.test(k))) problems.push(`не используется: ${k}`)
console.log(problems.length ? problems.join('\n') : `словари в порядке: ${Object.keys(dict.ru).length} ключей, ${Object.keys(dict).map(l => `${l} ${Math.floor(100 * Object.keys(dict[l]).length / Object.keys(dict.ru).length)} %`).join(', ')}`)
process.exit(problems.length ? 1 : 0)
