export class ApiFailure extends Error {
  constructor(public status: number, public code: string, message: string) { super(message) }
}

async function request<T>(method: string, path: string, body?: unknown, signal?: AbortSignal): Promise<T> {
  let res: Response
  const file = body instanceof Blob
  try {
    res = await fetch(`/api${path}`, {
      method, signal, credentials: 'same-origin',
      headers: body === undefined ? {} : { 'content-type': file ? body.type || 'application/octet-stream' : 'application/json' },
      body: body === undefined ? undefined : file ? body : JSON.stringify(body),
    })
  }
  catch (e) {
    if ((e as Error).name === 'AbortError') throw e
    throw new ApiFailure(0, 'offline', '')
  }
  const text = await res.text()
  if (res.ok) return (text ? JSON.parse(text) : undefined) as T
  let error: { code?: string, message?: string } = {}
  try { error = JSON.parse(text).error ?? {} }
  catch { /* ответил не Хаб, а прокси перед ним */ }
  throw new ApiFailure(res.status, error.code ?? (res.status >= 502 ? 'offline' : 'http'), error.message ?? '')
}

export const api = {
  get: <T>(path: string, signal?: AbortSignal) => request<T>('GET', path, undefined, signal),
  post: <T = void>(path: string, body?: unknown) => request<T>('POST', path, body),
  put: <T = void>(path: string, body?: unknown) => request<T>('PUT', path, body),
  patch: <T = void>(path: string, body?: unknown) => request<T>('PATCH', path, body),
  del: <T = void>(path: string) => request<T>('DELETE', path),
}
