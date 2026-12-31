/** Скопировать и сказать об этом. По http://192.168… буфер обмена закрыт, поэтому есть старый способ */
export function useCopy() {
  const ui = useUi()
  const { t } = useI18n()
  async function copy(text: string) {
    try { await navigator.clipboard.writeText(text) }
    catch {
      const area = Object.assign(document.createElement('textarea'), { value: text })
      area.style.cssText = 'position:fixed;opacity:0'
      const near = document.querySelector('[role=dialog]') ?? document.body
      near.append(area)
      area.select()
      document.execCommand('copy')
      area.remove()
    }
    ui.say(t('c.copied'))
  }
  return { copy }
}
