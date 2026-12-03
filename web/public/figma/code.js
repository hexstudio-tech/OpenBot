// Inserts the screens drawn by RustDot as native, editable layers.
const STYLES = { 400: 'Regular', 500: 'Medium', 600: 'Semi Bold', 700: 'Bold' }
const font = (weight) => ({ family: 'Inter', style: STYLES[Math.min(700, Math.max(400, Math.round((weight || 400) / 100) * 100))] })
const paint = (hex) => [{ type: 'SOLID', color: { r: parseInt(hex.slice(1, 3), 16) / 255, g: parseInt(hex.slice(3, 5), 16) / 255, b: parseInt(hex.slice(5, 7), 16) / 255 } }]
const ALIGN = { start: 'MIN', center: 'CENTER', end: 'MAX', between: 'SPACE_BETWEEN' }

function draw(item, parent) {
  let node
  if (item.type === 'text') {
    node = figma.createText()
    node.fontName = font(item.weight)
    node.fontSize = Math.max(1, item.size || 16)
    node.characters = item.text
    node.fills = paint(item.color || '#000000')
  } else if (item.type === 'rect') {
    node = figma.createRectangle()
    node.fills = item.fill ? paint(item.fill) : []
  } else {
    node = figma.createFrame()
    node.layoutMode = item.dir === 'row' ? 'HORIZONTAL' : 'VERTICAL'
    node.itemSpacing = item.gap || 0
    node.paddingTop = node.paddingRight = node.paddingBottom = node.paddingLeft = item.pad || 0
    node.primaryAxisAlignItems = ALIGN[item.justify] || 'MIN'
    node.counterAxisAlignItems = item.align === 'between' ? 'MIN' : ALIGN[item.align] || 'MIN'
    node.fills = item.fill ? paint(item.fill) : []
  }
  node.name = item.name || (item.type === 'text' ? item.text.slice(0, 40) : item.type)
  if (item.stroke) node.strokes = paint(item.stroke)
  if (item.radius && 'cornerRadius' in node) node.cornerRadius = item.radius
  if (parent) parent.appendChild(node) // "fill" exists only inside another frame

  const number = (value, other) => (typeof value === 'number' ? Math.max(1, value) : other)
  if (typeof item.w === 'number' || typeof item.h === 'number' || item.type === 'rect') {
    if (item.type === 'text') node.textAutoResize = typeof item.h === 'number' ? 'NONE' : 'HEIGHT'
    node.resize(number(item.w, item.type === 'rect' ? 100 : node.width), number(item.h, item.type === 'rect' ? 100 : node.height))
  }
  for (const [key, property] of [['w', 'layoutSizingHorizontal'], ['h', 'layoutSizingVertical']]) {
    if (item[key] === 'fill' && parent) {
      if (item.type === 'text' && key === 'w') node.textAutoResize = 'HEIGHT'
      node[property] = 'FILL'
    } else if (item.type === 'frame') {
      node[property] = typeof item[key] === 'number' ? 'FIXED' : 'HUG'
    }
  }
  for (const child of item.children || []) draw(child, node)
  return node
}

const page = `
<style>
  body { font: 13px/1.5 Inter, system-ui, sans-serif; margin: 16px; color: var(--figma-color-text); background: var(--figma-color-bg) }
  input, button { font: inherit; box-sizing: border-box; width: 100%; padding: 8px; border-radius: 6px; border: 1px solid var(--figma-color-border-strong); color: inherit; background: transparent }
  button { margin-top: 8px; cursor: pointer; text-align: left }
  button.main { background: var(--figma-color-bg-brand); color: var(--figma-color-text-onbrand); text-align: center; border: 0 }
  ul { list-style: none; padding: 0; margin: 12px 0 } small { color: var(--figma-color-text-secondary) }
</style>
<form id="form"><label for="link">Collegamento del plugin</label>
  <input id="link" type="url" required placeholder="https://…/figma/…">
  <small>Lo trovi in RustDot, nella pagina Account, sotto Figma.</small>
  <button class="main">Mostra i disegni</button></form>
<p id="status" role="status"></p><ul id="list"></ul>
<script>
  const get = (id) => document.getElementById(id)
  const send = (message) => parent.postMessage({ pluginMessage: message }, '*')
  async function load() {
    get('status').textContent = 'Carico i disegni…'; get('list').replaceChildren()
    try {
      const response = await fetch(get('link').value.trim())
      if (!response.ok) throw new Error(response.status === 404 ? 'Il collegamento non è più valido: copialo di nuovo da RustDot.' : 'RustDot ha risposto ' + response.status)
      const designs = await response.json()
      send({ link: get('link').value.trim() })
      get('status').textContent = designs.length ? 'Scegli cosa inserire nella pagina.' : 'Non ci sono ancora disegni: chiedine uno a RustDot.'
      for (const item of designs) {
        const row = document.createElement('li'), button = document.createElement('button')
        button.textContent = item.title + ' · ' + new Date(item.created_at * 1000).toLocaleDateString('it-IT')
        button.onclick = () => send({ draw: item.design, title: item.title })
        row.append(button); get('list').append(row)
      }
    } catch (e) {
      get('status').textContent = e instanceof TypeError ? 'RustDot non risponde. Controlla che sia acceso.' : e.message
    }
  }
  get('form').onsubmit = (e) => { e.preventDefault(); load() }
  onmessage = ({ data: { pluginMessage: m } }) => { if (m.link) { get('link').value = m.link; load() } if (m.status) get('status').textContent = m.status }
</script>`

figma.showUI(page, { width: 340, height: 460, themeColors: true })
figma.clientStorage.getAsync('link').then((link) => link && figma.ui.postMessage({ link }))

figma.ui.onmessage = async (message) => {
  if (message.link) return figma.clientStorage.setAsync('link', message.link)
  try {
    await Promise.all(Object.keys(STYLES).map((weight) => figma.loadFontAsync(font(Number(weight)))))
    const node = draw(message.draw)
    node.name = message.title
    node.x = Math.round(figma.viewport.center.x - node.width / 2)
    node.y = Math.round(figma.viewport.center.y - node.height / 2)
    figma.currentPage.selection = [node]
    figma.viewport.scrollAndZoomIntoView([node])
    figma.ui.postMessage({ status: `«${message.title}» è nella pagina.` })
  } catch (error) {
    figma.ui.postMessage({ status: `Non riesco a inserirlo: ${error.message}` })
  }
}
