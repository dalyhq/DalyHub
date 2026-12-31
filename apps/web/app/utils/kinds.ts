import type { CardKind } from '~/api/types'

export type Brand = 'cinema' | 'wave' | 'photos' | 'site'
export const brandOf = (kind?: string | null): Brand => ({ dalycinema: 'cinema', dalywave: 'wave', dalyphotos: 'photos' } as Record<string, Brand>)[kind ?? ''] ?? 'site'
/** Квадратная обложка, а не кадр */
export const isMusic = (kind: CardKind) => ['track', 'album', 'artist', 'playlist', 'wave'].includes(kind)
export const isFilm = (kind: CardKind) => ['movie', 'series', 'episode', 'anime'].includes(kind)
