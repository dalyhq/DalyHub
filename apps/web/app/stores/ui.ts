export interface Toast { text: string, action?: string, run?: () => void }
export interface Question { title: string, text?: string, yes: string, bad?: boolean }

/** То, что поверх страницы: сообщение внизу, вопрос «точно?», поиск */
export const useUi = defineStore('ui', () => {
  const toast = shallowRef<Toast | null>(null)
  let timer: ReturnType<typeof setTimeout> | undefined
  function say(text: string, more: Omit<Toast, 'text'> = {}) {
    clearTimeout(timer)
    toast.value = { text, ...more }
    timer = setTimeout(() => { toast.value = null }, more.action ? 7000 : 3400)
  }
  const question = shallowRef<Question | null>(null)
  let answer: ((yes: boolean) => void) | null = null
  function ask(q: Question): Promise<boolean> {
    answer?.(false)
    question.value = q
    return new Promise((r) => { answer = r })
  }
  function reply(yes: boolean) { question.value = null; answer?.(yes); answer = null }
  const search = ref(false)
  return { toast, say, question, ask, reply, search }
})
