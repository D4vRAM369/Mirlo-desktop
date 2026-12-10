<script lang="ts">
  import { onDestroy } from 'svelte'
  import { fileUrl, openArticleLink } from './api'
  import type { ArticleSpan, ArticleView, FileRow } from './api'
  import { articleLink, articleTextElement, readableArticle } from './article-markdown'
  import { t } from './i18n.svelte'

  let { article, files, dir, onerror }: {
    article: ArticleView
    files: FileRow[]
    dir: string | null
    onerror: (error: unknown) => void
  } = $props()

  const blocks = $derived(readableArticle(article.blocks))
  const localImages = $derived(new Map(files
    .filter((file) => file.status === 'ok' && file.path.startsWith('media/'))
    .map((file) => [file.url, file])))
  const cover = $derived(article.cover_url ? localImages.get(article.cover_url) : undefined)
  let copied = $state.raw<{ text: string }>()
  let feedbackTimer: ReturnType<typeof setTimeout>

  async function copyCode(block: { text: string }) {
    try {
      await navigator.clipboard.writeText(block.text)
      copied = block
      clearTimeout(feedbackTimer)
      feedbackTimer = setTimeout(() => (copied = undefined), 2000)
    } catch {
      onerror('copy_failed')
    }
  }

  onDestroy(() => clearTimeout(feedbackTimer))
</script>

{#snippet spans(content: ArticleSpan[])}
  {#each content as span}
    {@const href = articleLink(span.href)}
    {@const styles = span.styles.map((style) => style.toLowerCase())}
    {#snippet formatted()}
      <svelte:element this={styles.includes('code') ? 'code' : 'span'}
        class:bold={styles.includes('bold')}
        class:italic={styles.includes('italic')}
        class:underline={styles.includes('underline')}
        class:strike={styles.includes('strikethrough') || styles.includes('strike')}>{span.text}</svelte:element>
    {/snippet}
    {#if href}
      <a {href} target="_blank" rel="noopener noreferrer"
        onclick={(event) => {
          event.preventDefault()
          openArticleLink(href).catch(onerror)
        }}>{@render formatted()}</a>
    {:else}
      {@render formatted()}
    {/if}
  {/each}
{/snippet}

<section class="article" aria-label={article.title}>
  <h1>{article.title}</h1>
  {#if cover && dir}
    <figure class="cover">
      <img src={fileUrl(dir, cover.path)} alt={cover.alt ?? ''} decoding="async" />
    </figure>
  {/if}
  {#each blocks as block}
    {#if block.type === 'text'}
      <svelte:element this={articleTextElement(block.kind)}>{@render spans(block.spans)}</svelte:element>
    {:else if block.type === 'code'}
      <div class="code-block">
        <div class="code-toolbar">
          <span role="status">{copied === block ? t('read.code_copied') : ''}</span>
          <button type="button" class="btn code-copy" onclick={() => copyCode(block)}>{t('read.copy_code')}</button>
        </div>
        <!-- svelte-ignore a11y_no_noninteractive_tabindex (keyboard users need to scroll long lines) -->
        <pre class:wrap={block.language === ''} tabindex="0"><code>{block.text}</code></pre>
      </div>
    {:else if block.type === 'list'}
      <svelte:element this={block.ordered ? 'ol' : 'ul'}>
        {#each block.items as item}<li>{@render spans(item)}</li>{/each}
      </svelte:element>
    {:else if block.type === 'image'}
      {@const image = localImages.get(block.url)}
      {#if image && dir}
        <figure>
          <img src={fileUrl(dir, image.path)} alt={image.alt ?? block.alt ?? t('read.article_image')} loading="lazy" decoding="async" />
        </figure>
      {:else}
        <p class="missing-image">{t('read.article_image_unavailable')}</p>
      {/if}
    {:else}
      <hr />
    {/if}
  {/each}
</section>

<style>
  .article {
    inline-size: min(100%, 66ch);
    color: var(--ink);
    font-family: var(--read-font);
    font-weight: var(--read-weight);
    font-size: 19px;
    line-height: 1.65;
    overflow-wrap: anywhere;
    margin-block: 22px 32px;
  }
  h1, .article :global(h2), .article :global(h3) {
    line-height: 1.18;
    text-wrap: pretty;
    font-weight: 750;
  }
  h1 { font-size: clamp(29px, 3.2vw, 42px); margin: 0 0 22px; }
  .article :global(h2) { font-size: 26px; margin: 1.45em 0 .58em; }
  .article :global(h3) { font-size: 22px; margin: 1.3em 0 .52em; }
  .article :global(p), .article :global(blockquote), li { white-space: pre-wrap; }
  .article :global(p), .article :global(blockquote), .article :global(ul), .article :global(ol), .code-block { margin: 0 0 1.05em; }
  .article :global(ul), .article :global(ol) { padding-inline-start: 1.45em; }
  li + li { margin-block-start: .22em; }
  .article :global(blockquote) { padding-inline-start: .8em; border-inline-start: 3px solid var(--line); color: var(--muted); }
  a { color: var(--accent); text-underline-offset: .15em; }
  .bold { font-weight: 700; }
  .italic { font-style: italic; }
  .underline { text-decoration: underline; }
  .strike { text-decoration: line-through; }
  .underline.strike { text-decoration: underline line-through; }
  .article :global(code) {
    font-family: ui-monospace, SFMono-Regular, Consolas, monospace;
    font-size: .85em;
  }
  .article :global(:not(pre) > code) {
    background: var(--paper);
    border-radius: .2em;
    padding: .08em .25em;
  }
  .code-block {
    border: 1px solid var(--line);
    border-radius: 6px;
    background: var(--paper);
  }
  .code-toolbar {
    display: flex;
    align-items: center;
    justify-content: flex-end;
    gap: 8px;
    padding: 6px 8px;
    border-block-end: 1px solid var(--line);
    color: var(--muted);
    font-size: 13px;
  }
  .code-copy { padding: 3px 8px; }
  .code-copy:hover { background: var(--pane); }
  pre {
    margin: 0;
    padding: 14px 16px;
    max-inline-size: 100%;
    overflow: auto;
    white-space: pre;
    overflow-wrap: normal;
    line-height: 1.5;
    tab-size: 4;
  }
  pre.wrap { white-space: pre-wrap; overflow-wrap: anywhere; }
  figure { margin: 1.3em 0; }
  .cover { margin-top: 0; }
  img { display: block; max-inline-size: 100%; max-block-size: 680px; block-size: auto; border-radius: 6px; }
  .missing-image { font-size: .85em; font-style: italic; color: var(--muted); }
  hr { margin-block: 1.65em; border: 0; border-top: 1px solid var(--line); }
</style>
