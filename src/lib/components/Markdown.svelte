<script lang="ts">
  import { mount, unmount, tick } from 'svelte';
  import { Marked } from 'marked';
  import hljs from 'highlight.js/lib/common';
  import powershell from 'highlight.js/lib/languages/powershell';
  import dos from 'highlight.js/lib/languages/dos';
  import DOMPurify from 'dompurify';
  import CodeCopyButton from './CodeCopyButton.svelte';

  let { content = "" } = $props<{ content: string }>();

  type MermaidModule = typeof import('mermaid');


  let container: HTMLDivElement | undefined;
  let mermaidApi: MermaidModule['default'] | null = null;
  let renderToken = 0;

  hljs.registerLanguage('powershell', powershell);
  hljs.registerLanguage('dos', dos);
  hljs.registerAliases(['ps', 'ps1', 'pwsh'], { languageName: 'powershell' });
  hljs.registerAliases(['bat', 'cmd'], { languageName: 'dos' });

  function escapeHtml(text: string): string {
    return text
      .replace(/&/g, '&amp;')
      .replace(/</g, '&lt;')
      .replace(/>/g, '&gt;')
      .replace(/"/g, '&quot;')
      .replace(/'/g, '&#039;');
  }

  function normalizeMarkdownInput(text: string): string {
    return text
      .replace(/\r\n/g, '\n')
      .replace(/\r/g, '\n')
      .replace(/\u200B/g, '')
      .replace(/^\s+(\d+\s*[→-]>?)/gm, '$1');
  }

  const markedInstance = new Marked();

  markedInstance.use({
    renderer: {
      table(header: string, body: string) {
        return `<div class="markdown-table-wrapper"><table><thead>${header}</thead>${body ? `<tbody>${body}</tbody>` : ''}</table></div>`;
      },
      code(code: string, lang: string | undefined) {
        const text = (code || '').trim();
        const language = (lang || '').trim();
        const normalizedLang = language.toLowerCase();

        if (normalizedLang === 'mermaid') {
          const encodedContent = encodeURIComponent(text);
          return `
            <div class="mermaid-block-wrapper">
              <div class="code-header">
                <span class="code-lang">mermaid</span>
                <span class="code-copy-control" data-code="${encodedContent}"></span>
              </div>
              <div class="mermaid-diagram" data-mermaid="${encodedContent}"></div>
            </div>
          `;
        }

        const isBlockedLang = normalizedLang === 'html' || normalizedLang === 'css';
        const isKnownLang = !!normalizedLang && hljs.getLanguage(normalizedLang);
        if (!isKnownLang || isBlockedLang) {
          return `<div>${escapeHtml(text).replace(/\n/g, '<br>')}</div>`;
        }

        let highlighted = '';
        const validLanguage = normalizedLang;

        try {
          if (text) {
            highlighted = hljs.highlight(text, { language: validLanguage }).value;
          } else {
            highlighted = escapeHtml(text);
          }
        } catch (e) {
          console.warn('[Markdown] Highlight.js error:', e);
          highlighted = escapeHtml(text);
        }

        const encodedContent = encodeURIComponent(text);

        return `
          <div class="code-block-wrapper">
            <div class="code-header">
              <span class="code-lang">${validLanguage}</span>
              <span class="code-copy-control" data-code="${encodedContent}"></span>
            </div>
            <pre><code class="hljs language-${validLanguage}">${highlighted || ' '}</code></pre>
          </div>
        `;
      },
      link(href: string, title: string | null | undefined, text: string) {
        return `<a href="${href}" title="${title || ''}" target="_blank" rel="noopener noreferrer">${text}</a>`;
      }
    },
    breaks: true,
    gfm: true
  });

  async function ensureMermaid() {
    if (mermaidApi) {
      return mermaidApi;
    }

    const module = await import('mermaid');
    mermaidApi = module.default;
    mermaidApi.initialize({
      startOnLoad: false,
      securityLevel: 'strict',
      theme: 'neutral',
    });
    return mermaidApi;
  }

  async function renderMermaidDiagrams() {
    if (!container) {
      return;
    }

    const diagrams = Array.from(container.querySelectorAll<HTMLElement>('.mermaid-diagram[data-mermaid]'));
    if (!diagrams.length) {
      return;
    }

    const currentToken = ++renderToken;
    const mermaid = await ensureMermaid();
    if (currentToken !== renderToken) {
      return;
    }

    for (const [index, node] of diagrams.entries()) {
      const encoded = node.dataset.mermaid;
      if (!encoded) {
        continue;
      }

      const source = decodeURIComponent(encoded);
      const renderId = `mermaid-${Date.now()}-${currentToken}-${index}`;

      try {
        const { svg, bindFunctions } = await mermaid.render(renderId, source);
        if (currentToken !== renderToken) {
          return;
        }
        node.innerHTML = svg;
        bindFunctions?.(node);
      } catch (error) {
        console.error('[Markdown] Mermaid render error:', error);
        node.innerHTML = `
          <div class="mermaid-error">Mermaid render failed. Showing source instead.</div>
          <pre class="mermaid-fallback"><code>${escapeHtml(source)}</code></pre>
        `;
      }
    }
  }

  const htmlContent = $derived.by(() => {
    if (typeof content === 'string' && content.trim()) {
      try {
        const normalizedInput = normalizeMarkdownInput(content);
        const rawHtml = markedInstance.parse(normalizedInput) as string;
        return DOMPurify.sanitize(rawHtml, {
          ADD_ATTR: ['target', 'rel', 'data-code', 'data-mermaid'],
          ADD_TAGS: ['svg', 'path', 'button', 'span', 'foreignObject'],
        });
      } catch (e) {
        console.error('[Markdown] Parse/Purify error:', e);
        return `<div class="parse-error">${escapeHtml(content)}</div>`;
      }
    }
    return '';
  });

  $effect(() => {
    htmlContent;
    let cancelled = false;
    const copyButtons: ReturnType<typeof mount>[] = [];
    void tick().then(() => {
      if (cancelled || !container) return;
      for (const target of container.querySelectorAll<HTMLElement>('.code-copy-control[data-code]')) {
        copyButtons.push(mount(CodeCopyButton, {
          target,
          props: { code: decodeURIComponent(target.dataset.code!) },
        }));
      }
      void renderMermaidDiagrams();
    });
    return () => {
      cancelled = true;
      renderToken++;
      for (const button of copyButtons) void unmount(button);
    };
  });
</script>

<div class="message-content" bind:this={container}>
  {@html htmlContent}
</div>

<style>
  .message-content {
    line-height: 1.6;
    color: var(--text-primary);
  }

  .message-content :global(.markdown-table-wrapper) {
    max-width: 100%;
    margin: 16px 0;
    overflow-x: auto;
    overscroll-behavior-x: contain;
    border: 1px solid var(--border-color);
    border-radius: 10px;
  }

  .message-content :global(.markdown-table-wrapper table) {
    width: 100%;
    border-collapse: collapse;
    font-size: inherit;
    line-height: 1.6;
  }

  .message-content :global(.markdown-table-wrapper th),
  .message-content :global(.markdown-table-wrapper td) {
    min-width: 112px;
    padding: 10px 14px;
    vertical-align: top;
    overflow-wrap: anywhere;
  }

  .message-content :global(.markdown-table-wrapper th) {
    background: var(--bg-secondary);
    font-weight: 600;
  }

  .message-content :global(.markdown-table-wrapper th:not([align])) {
    text-align: left;
  }

  .message-content :global(.markdown-table-wrapper tbody tr) {
    border-top: 1px solid var(--border-color);
  }

  .message-content :global(.markdown-table-wrapper :is(th, td) > :last-child) {
    margin-bottom: 0;
  }

  .message-content :global(pre code) {
    color: #e6edf3 !important;
  }

  .message-content :global(.mermaid-block-wrapper) {
    margin: 8px 0;
    border: 1px solid var(--border-color);
    border-radius: 12px;
    overflow: hidden;
    background: color-mix(in srgb, var(--bg-secondary) 85%, transparent);
  }

  .message-content :global(.mermaid-diagram) {
    padding: 12px;
    overflow-x: auto;
    background: var(--bg-primary);
  }

  .message-content :global(.mermaid-diagram svg) {
    display: block;
    max-width: 100%;
    height: auto;
    margin: 0 auto;
  }

  .message-content :global(.mermaid-error) {
    padding: 10px 12px 0;
    color: var(--accent-red);
    font-size: 12px;
    font-weight: 600;
  }

  .message-content :global(.mermaid-fallback) {
    margin: 0;
    padding: 12px;
    overflow-x: auto;
  }
</style>
