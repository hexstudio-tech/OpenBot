import type { CSSProperties } from 'react'

/** The same elements the Figma plugin understands, checked by the server. */
type Node = {
  type: 'frame' | 'text' | 'rect'
  w?: number | 'fill'
  h?: number | 'fill'
  dir?: 'row' | 'column'
  gap?: number
  pad?: number
  align?: string
  justify?: string
  fill?: string
  stroke?: string
  radius?: number
  text?: string
  size?: number
  weight?: number
  color?: string
  children?: Node[]
}

const flex: Record<string, string> = { start: 'flex-start', center: 'center', end: 'flex-end', between: 'space-between' }

function Element({ node, parent }: { node: Node; parent?: Node }) {
  const along = parent?.dir === 'row' ? 'w' : 'h' // the direction in which the parent lays out its children
  const side = (name: 'w' | 'h') => (node[name] === 'fill' ? (name === along ? undefined : '100%') : node[name])
  const style: CSSProperties = {
    width: side('w'), height: side('h'), flex: node[along] === 'fill' ? '1 1 0' : '0 0 auto', minWidth: 0,
    boxSizing: 'border-box', background: node.fill, borderRadius: node.radius, border: node.stroke && `1px solid ${node.stroke}`,
  }
  if (node.type === 'text') return <span style={{ ...style, color: node.color ?? '#000', fontSize: node.size ?? 16, fontWeight: node.weight ?? 400, lineHeight: 1.25, whiteSpace: 'pre-wrap' }}>{node.text}</span>
  if (node.type === 'rect') return <span style={{ ...style, width: style.width ?? 100, height: style.height ?? 100 }} />
  return (
    <div style={{ ...style, display: 'flex', flexDirection: node.dir ?? 'column', gap: node.gap, padding: node.pad, alignItems: flex[node.align ?? 'start'] ?? 'flex-start', justifyContent: flex[node.justify ?? 'start'] ?? 'flex-start', overflow: 'hidden' }}>
      {node.children?.map((child, i) => <Element key={i} node={child} parent={node} />)}
    </div>
  )
}

/** A screen drawn by the assistant. */
export function Design({ title, design }: { title: string; design: unknown }) {
  let root = design
  if (typeof root === 'string') {
    try {
      root = JSON.parse(root)
    } catch {
      return null
    }
  }
  return (
    <figure className="rounded-lg border border-line bg-paper p-3">
      <div className="max-h-[70dvh] overflow-auto overscroll-contain" tabIndex={0} role="group" aria-label={`Disegno: ${title}`}>
        <div className="mx-auto w-fit font-[Inter,system-ui,sans-serif]"><Element node={root as Node} /></div>
      </div>
      <figcaption className="mt-2 text-sm text-muted">{title}. Lo trovi anche nel plugin RustDot dentro Figma.</figcaption>
    </figure>
  )
}
