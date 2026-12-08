import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import ts from 'typescript'

// Keep the check runnable on the app's supported Node versions, without a TS runner.
const input = readFileSync(new URL('../src/lib/article-markdown.ts', import.meta.url), 'utf8')
const { outputText } = ts.transpileModule(input, {
  compilerOptions: { target: ts.ScriptTarget.ESNext, module: ts.ModuleKind.ESNext },
})
const { articleLink, articleTextElement, readableArticle } = await import('data:text/javascript,' + encodeURIComponent(outputText))

const fence = String.fromCharCode(96).repeat(3)
const code = '  <img src=x onerror=alert(1)>\n# this line is code\n  - same here'
const blocks = readableArticle([
  { type: 'text', kind: 'header-two', spans: [{ text: 'Título', styles: ['Bold'] }] },
  { type: 'markdown', text: [fence + 'html', code, fence, '## Markdown', '**Negrita** y [enlace](https://example.com/)', '- Uno', '- Dos'].join('\n') },
  { type: 'image', url: 'https://pbs.twimg.com/media/example.jpg' },
])

assert.deepEqual(blocks.map((block) => block.type), ['text', 'code', 'text', 'text', 'list', 'image'])
assert.equal(articleTextElement(blocks[0].kind), 'h2')
assert.deepEqual(blocks[1], { type: 'code', text: code, language: 'html' })
assert.equal(articleTextElement(blocks[2].kind), 'h2')
assert.deepEqual(blocks[3].spans, [
  { text: 'Negrita', styles: ['bold'] },
  { text: ' y ', styles: [] },
  { text: 'enlace', styles: [], href: 'https://example.com/' },
])
assert.deepEqual(blocks[4].items.map((spans) => spans[0].text), ['Uno', 'Dos'])
assert.equal(blocks[5].url, 'https://pbs.twimg.com/media/example.jpg')
assert.equal(articleLink('javascript:alert(1)'), undefined)
assert.equal(articleLink('file:///etc/hosts'), undefined)
assert.equal(articleLink('//example.com'), undefined)
assert.deepEqual(readableArticle([{ type: 'markdown', text: '<img src=x onerror=alert(1)>' }]), [
  { type: 'text', kind: 'unstyled', spans: [{ text: '<img src=x onerror=alert(1)>', styles: [] }] },
])
console.log('artículos: jerarquía, Markdown, código, listas, imágenes y enlaces verificados')
