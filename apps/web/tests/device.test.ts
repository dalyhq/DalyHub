import { describe, expect, test } from 'bun:test'
import { deviceName, platformOf } from '../app/utils/device'

const MAC = 'Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.5 Safari/605.1.15'
const IPHONE = 'Mozilla/5.0 (iPhone; CPU iPhone OS 18_5 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.5 Mobile/15E148 Safari/604.1'
const ANDROID = 'Mozilla/5.0 (Linux; Android 15; Pixel 9) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/140.0.0.0 Mobile Safari/537.36'
const EDGE = 'Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/140.0.0.0 Safari/537.36 Edg/140.0.0.0'
const LINUX = 'Mozilla/5.0 (X11; Linux x86_64; rv:140.0) Gecko/20100101 Firefox/140.0'

describe('на чём открыт сайт', () => {
  test('обычные устройства', () => expect([MAC, IPHONE, ANDROID, EDGE, LINUX].map(x => platformOf(x))).toEqual(['mac', 'ios', 'android', 'windows', 'linux']))
  test('iPad называет себя Mac, но у него есть сенсорный экран', () => expect(platformOf(MAC, 5)).toBe('ios'))
  test('незнакомое — просто сайт', () => expect(platformOf('Lynx')).toBe('web'))
})
test('имя ключа доступа', () => {
  expect([MAC, IPHONE, ANDROID, EDGE, LINUX].map(deviceName)).toEqual(['Mac, Safari', 'iPhone, Safari', 'Android, Chrome', 'Windows, Edge', 'Linux, Firefox'])
  expect(deviceName('Lynx')).toBe('DalyHub')
})
