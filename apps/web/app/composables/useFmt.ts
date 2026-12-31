import { nb } from '~/utils/text'

/** Числа, сроки и объёмы на языке сайта */
export function useFmt() {
  const { locale, t } = useI18n()
  const unit = (n: number, u: string, digits = 0) => nb(new Intl.NumberFormat(locale.value, { style: 'unit', unit: u, unitDisplay: 'short', maximumFractionDigits: digits }).format(n))
  const num = (n: number) => new Intl.NumberFormat(locale.value).format(n)

  function bytes(n: number): string {
    const [size, name] = ([[1e12, 'terabyte'], [1e9, 'gigabyte'], [1e6, 'megabyte'], [0, 'kilobyte']] as [number, string][]).find(([s]) => n >= s)!
    const value = n / (size || 1e3)
    return unit(value, name, value < 10 ? 1 : 0)
  }
  /** 14 мин, 1 ч 7 мин, 2 дня */
  function span(ms: number): string {
    const m = Math.max(1, Math.round(ms / 60_000))
    if (m < 60) return unit(m, 'minute')
    if (m < 48 * 60) return [unit(Math.floor(m / 60), 'hour'), m % 60 ? unit(m % 60, 'minute') : ''].filter(Boolean).join(' ')
    return t('time.days', { n: num(Math.floor(m / 1440)) }, Math.floor(m / 1440))
  }
  const now = useNow({ scheduler: tick => useIntervalFn(tick, 30_000) })
  function ago(at: string): string {
    const s = (new Date(at).getTime() - now.value.getTime()) / 1000
    if (s > -60) return t('time.now')
    const f = new Intl.RelativeTimeFormat(locale.value, { numeric: 'auto' })
    if (s > -3600) return nb(f.format(Math.round(s / 60), 'minute'))
    if (s > -86400) return nb(f.format(Math.round(s / 3600), 'hour'))
    if (s > -86400 * 7) return nb(f.format(Math.round(s / 86400), 'day'))
    return date(at)
  }
  function date(at: string): string {
    const d = new Date(at)
    return nb(d.toLocaleDateString(locale.value, { day: 'numeric', month: 'long', ...(d.getFullYear() !== now.value.getFullYear() && { year: 'numeric' }) }))
  }
  const time = (at: string) => new Date(at).toLocaleTimeString(locale.value, { hour: '2-digit', minute: '2-digit' })
  return { num, bytes, span, ago, date, time, percent: (v: number) => nb(new Intl.NumberFormat(locale.value, { style: 'percent', maximumFractionDigits: 0 }).format(v)) }
}
