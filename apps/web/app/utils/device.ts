import type { Platform } from '~/api/types'

/** На чём открыт сайт: этому устройству приложения предлагаются первыми */
export function platformOf(ua: string, touch = 0): Platform {
  if (/iPhone|iPod|iPad/.test(ua)) return 'ios'
  // iPad по умолчанию называет себя Mac, но у Mac нет сенсорного экрана
  if (/Macintosh/.test(ua)) return touch > 1 ? 'ios' : 'mac'
  if (/Android/.test(ua)) return 'android'
  if (/Windows/.test(ua)) return 'windows'
  if (/Linux|CrOS/.test(ua)) return 'linux'
  return 'web'
}
export const platform = () => platformOf(navigator.userAgent, navigator.maxTouchPoints)
/** Имя ключа доступа или устройства по умолчанию: «Mac, Safari» */
export function deviceName(ua = navigator.userAgent): string {
  const system = /iPhone/.test(ua) ? 'iPhone' : /iPad/.test(ua) ? 'iPad' : /Android/.test(ua) ? 'Android' : /Mac/.test(ua) ? 'Mac' : /Windows/.test(ua) ? 'Windows' : /Linux/.test(ua) ? 'Linux' : ''
  const browser = /Edg\//.test(ua) ? 'Edge' : /OPR\//.test(ua) ? 'Opera' : /Firefox|FxiOS/.test(ua) ? 'Firefox' : /Chrome|CriOS/.test(ua) ? 'Chrome' : /Safari/.test(ua) ? 'Safari' : ''
  return [system, browser].filter(Boolean).join(', ') || 'DalyHub'
}
