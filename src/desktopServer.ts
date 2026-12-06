export function serverOrigin() {
  return document.querySelector<HTMLMetaElement>('meta[name="trpg-server-origin"]')!.content
}

export function adminUrl() {
  const url = new URL(serverOrigin())
  switch (url.hostname) {
    case 'trpg-chat.guyuemochen.tech':
    case 'test.trpg-chat.guyuemochen.tech':
      url.hostname = `dashboard.${url.hostname}`
      break
    default:
      url.port = '4174'
  }
  return url.href
}
