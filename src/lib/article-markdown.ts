import type { ArticleBlock, ArticleSpan } from './api'

type ReadableBlock = Exclude<ArticleBlock, { type: 'markdown' }> | { type: 'code'; text: string; language?: string }
type ListBlock = { type: 'list'; ordered: boolean; items: ArticleSpan[][] }

export function articleLink(value: string | null | undefined): string | undefined {
  if (!value) return
  try {
    const url = new URL(value)
    if (url.protocol === 'https:' || url.protocol === 'http:') return url.href
  } catch {
    return
  }
}

function inlineMarkdown(text: string): ArticleSpan[] {
  const spans: ArticleSpan[] = []
  const tokens = /\\([\\_*~\x60[\]])|\x60+([^\x60\n]+)\x60+|\[([^\]\n]+)\]\(([^)\s]+)\)|(\*\*|__|\*|_|~~)(\S(?:.*?\S)?)\5/g
  let end = 0
  for (const token of text.matchAll(tokens)) {
    const [whole, escaped, code, label, href, marker, emphasis] = token
    const start = token.index
    if (start > end) spans.push({ text: text.slice(end, start), styles: [] })
    if (escaped) spans.push({ text: escaped, styles: [] })
    else if (code) spans.push({ text: code, styles: ['code'] })
    else if (label) spans.push({ text: label, styles: [], href: articleLink(href) })
    else spans.push({ text: emphasis, styles: [marker === '~~' ? 'strikethrough' : marker.length === 2 ? 'bold' : 'italic'] })
    end = start + whole.length
  }
  if (end < text.length) spans.push({ text: text.slice(end), styles: [] })
  return spans
}

// shortcut: the article reader handles common Markdown blocks and inline formatting, without embedded HTML or nested lists.
function markdownBlocks(markdown: string): ReadableBlock[] {
  const blocks: ReadableBlock[] = []
  let paragraph: string[] = []
  let fence: { marker: string; language: string; lines: string[] } | undefined
  function pushText(kind: string, text: string) {
    blocks.push({ type: 'text', kind, spans: inlineMarkdown(text) })
  }
  function flush() {
    if (paragraph.length) pushText('unstyled', paragraph.join('\n'))
    paragraph = []
  }
  for (const line of markdown.split(/\r?\n/)) {
    const trimmed = line.trim()
    if (fence) {
      if (trimmed.startsWith(fence.marker) && !trimmed.replaceAll(fence.marker[0], '')) {
        blocks.push({ type: 'code', text: fence.lines.join('\n'), language: fence.language })
        fence = undefined
      } else {
        fence.lines.push(line)
      }
      continue
    }

    const opening = trimmed.match(/^(\x60{3,}|~{3,})\s*([\w+-]*)/)
    const heading = trimmed.match(/^(#{1,6})\s+(.+)$/)
    const item = trimmed.match(/^([-+*]|\d+[.)])\s+(.+)$/)
    const quote = trimmed.match(/^>\s?(.*)$/)
    const image = trimmed.match(/^!\[([^\]]*)\]\(([^)\s]+)\)$/)
    const divider = /^(?:-\s*){3,}$|^(?:\*\s*){3,}$|^(?:_\s*){3,}$/.test(trimmed)
    if (!trimmed || opening || heading || item || quote || image || divider) flush()
    if (opening) fence = { marker: opening[1], language: opening[2], lines: [] }
    else if (heading) pushText(heading[1].length <= 2 ? 'header-two' : 'header-three', heading[2])
    else if (divider) blocks.push({ type: 'divider' })
    else if (item) pushText(/^\d/.test(item[1]) ? 'ordered-list-item' : 'unordered-list-item', item[2])
    else if (quote) pushText('blockquote', quote[1])
    else if (image) blocks.push({ type: 'image', url: image[2], alt: image[1] })
    else if (trimmed) paragraph.push(line)
  }
  if (fence) blocks.push({ type: 'code', text: fence.lines.join('\n'), language: fence.language })
  flush()
  return blocks
}

export function readableArticle(blocks: ArticleBlock[]): (ReadableBlock | ListBlock)[] {
  const readable: (ReadableBlock | ListBlock)[] = []
  for (const block of blocks.flatMap((block) => block.type === 'markdown' ? markdownBlocks(block.text) : [block])) {
    if (block.type === 'text' && (block.kind === 'ordered-list-item' || block.kind === 'unordered-list-item')) {
      const ordered = block.kind === 'ordered-list-item'
      const list = readable.at(-1)
      if (list?.type === 'list' && list.ordered === ordered) list.items.push(block.spans)
      else readable.push({ type: 'list', ordered, items: [block.spans] })
    } else if (block.type === 'text' && block.kind === 'code-block') {
      const text = block.spans.map((span) => span.text).join('')
      const previous = readable.at(-1)
      if (previous?.type === 'code' && previous.language === undefined) previous.text += '\n' + text
      else readable.push({ type: 'code', text })
    } else {
      readable.push(block)
    }
  }
  return readable
}

export function articleTextElement(kind: string): 'h2' | 'h3' | 'blockquote' | 'p' {
  switch (kind) {
    case 'header-one':
    case 'header-two':
      return 'h2'
    case 'header-three':
    case 'header-four':
    case 'header-five':
    case 'header-six':
      return 'h3'
    case 'blockquote':
      return 'blockquote'
    default:
      return 'p'
  }
}
