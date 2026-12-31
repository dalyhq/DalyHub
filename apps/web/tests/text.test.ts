import { describe, expect, test } from 'bun:test'
import { clock, firstName, host, nb, pluralRule, suggestHandle } from '../app/utils/text'

const NB = '\u00a0'
const forms = (lang: string, of: string[]) => (n: number) => of[pluralRule(lang)(n, of.length)]

describe('неразрывные пробелы', () => {
  test('предлог держится за следующее слово, даже если их два подряд', () => {
    expect(nb('Кто и с кем смотрит')).toBe(`Кто и${NB}с${NB}кем смотрит`)
  })
  test('тире не начинает строку', () => expect(nb('Маяк — Рой')).toBe(`Маяк${NB}— Рой`))
  test('число не отрывается от единицы', () => expect(nb('осталось 1 ч 7 мин')).toBe(`осталось 1${NB}ч${NB}7${NB}мин`))
  test('английский текст не трогаем', () => expect(nb('Watch it on TV')).toBe('Watch it on TV'))
})

describe('множественное число', () => {
  test('русский', () => {
    const f = forms('ru', ['трек', 'трека', 'треков'])
    expect([1, 2, 5, 11, 21, 104, 0].map(f)).toEqual(['трек', 'трека', 'треков', 'треков', 'трек', 'трека', 'треков'])
  })
  test('украинский', () => {
    const f = forms('uk', ['день', 'дні', 'днів'])
    expect([1, 3, 12, 22, 25].map(f)).toEqual(['день', 'дні', 'днів', 'дні', 'днів'])
  })
  test('английский', () => {
    const f = forms('en', ['track', 'tracks'])
    expect([1, 2, 0, 21].map(f)).toEqual(['track', 'tracks', 'tracks', 'tracks'])
  })
  test('форма одна — номер не выходит за список', () => expect(pluralRule('ru')(5, 1)).toBe(0))
})

test('длительность', () => expect([0, 3_600, 228_000, 3_725_000, -5].map(clock)).toEqual(['0:00', '0:04', '3:48', '1:02:05', '0:00']))
test('ник из имени', () => {
  expect(suggestHandle('Мира Ланская')).toBe('mira')
  expect(suggestHandle('Щукарь')).toBe('schukar')
  expect(suggestHandle('Їжак')).toBe('yizhak')
  expect(suggestHandle('Zoë O’Neil')).toBe('zoe')
  expect(suggestHandle('  ')).toBe('')
})
test('адрес для глаз', () => expect(host('https://cinema.lesnaya.example/')).toBe('cinema.lesnaya.example'))
test('имя без фамилии', () => expect(firstName(' Лев Орлов ')).toBe('Лев'))
