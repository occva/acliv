<script module lang="ts">
  let nextMermaidRenderId = 0;
  let mermaidRenderChain: Promise<unknown> = Promise.resolve();
</script>

<script lang="ts">
  import { mount, unmount, tick } from 'svelte';
  import { Marked } from 'marked';
  import hljs from 'highlight.js/lib/common';
  import powershell from 'highlight.js/lib/languages/powershell';
  import dos from 'highlight.js/lib/languages/dos';
  import DOMPurify from 'dompurify';
  import CodeCopyButton from './CodeCopyButton.svelte';
  import { cn } from '../utils';

  let { content = "", class: className = "" } = $props<{ content: string; class?: string }>();

  type MermaidModule = typeof import('mermaid');


  let container: HTMLDivElement | undefined;
  let mermaidApi: MermaidModule['default'] | null = null;
  let renderToken = 0;
  let openedMermaidSvg = $state<string | null>(null);
  let mermaidImageZoom = $state(1);
  let mermaidImageViewport = $state<HTMLDivElement | undefined>(undefined);
  let mermaidImageDragging = $state(false);
  let mermaidDragPointerId: number | null = null;
  let mermaidDragStartX = 0;
  let mermaidDragStartY = 0;
  let mermaidDragStartScrollLeft = 0;
  let mermaidDragStartScrollTop = 0;

  function fitMermaidImage() {
    const viewport = mermaidImageViewport;
    const svg = viewport?.querySelector<SVGSVGElement>('svg');
    const viewBox = svg?.viewBox?.baseVal;
    if (!viewport || !viewBox?.width || !viewBox.height) {
      mermaidImageZoom = 1;
      return;
    }

    const heightAtFullWidth = viewport.clientWidth * viewBox.height / viewBox.width;
    const heightRatio = heightAtFullWidth > 0 ? viewport.clientHeight / heightAtFullWidth : 1;
    mermaidImageZoom = Math.max(0.5, Math.min(1, heightRatio || 1));
  }

  function handleMermaidPointerDown(event: PointerEvent) {
    if (event.button !== 0 || !mermaidImageViewport) {
      return;
    }
    mermaidImageDragging = true;
    mermaidDragPointerId = event.pointerId;
    mermaidDragStartX = event.clientX;
    mermaidDragStartY = event.clientY;
    mermaidDragStartScrollLeft = mermaidImageViewport.scrollLeft;
    mermaidDragStartScrollTop = mermaidImageViewport.scrollTop;
    try {
      (event.currentTarget as HTMLElement).setPointerCapture?.(event.pointerId);
    } catch {
      // ignore
    }
    event.preventDefault();
  }

  function handleMermaidPointerMove(event: PointerEvent) {
    if (!mermaidImageDragging || !mermaidImageViewport || event.pointerId !== mermaidDragPointerId) {
      return;
    }
    mermaidImageViewport.scrollLeft = mermaidDragStartScrollLeft - (event.clientX - mermaidDragStartX);
    mermaidImageViewport.scrollTop = mermaidDragStartScrollTop - (event.clientY - mermaidDragStartY);
  }

  function handleMermaidPointerEnd(event: PointerEvent) {
    if (event.pointerId !== mermaidDragPointerId) {
      return;
    }
    mermaidImageDragging = false;
    mermaidDragPointerId = null;
    try {
      (event.currentTarget as HTMLElement).releasePointerCapture?.(event.pointerId);
    } catch {
      // ignore
    }
  }

  async function handleMermaidImageWheel(event: WheelEvent) {
    if (!event.ctrlKey && !event.metaKey) {
      return;
    }

    if (!mermaidImageViewport) {
      return;
    }

    event.preventDefault();
    const viewport = mermaidImageViewport;
    const rect = viewport.getBoundingClientRect();
    const pointerX = event.clientX - rect.left;
    const pointerY = event.clientY - rect.top;
    const contentX = viewport.scrollLeft + pointerX;
    const contentY = viewport.scrollTop + pointerY;
    const previousZoom = mermaidImageZoom;
    const nextZoom = Math.min(3, Math.max(0.1, previousZoom * Math.exp(-event.deltaY * 0.01)));
    if (nextZoom === previousZoom) {
      return;
    }

    mermaidImageZoom = nextZoom;
    await tick();
    viewport.scrollLeft = contentX * nextZoom / previousZoom - pointerX;
    viewport.scrollTop = contentY * nextZoom / previousZoom - pointerY;
  }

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
    await ensureMermaid();
    if (currentToken !== renderToken) {
      return;
    }

    for (const node of diagrams) {
      const encoded = node.dataset.mermaid;
      if (!encoded) {
        continue;
      }

      const source = decodeURIComponent(encoded);
      const renderId = `mermaid-${Date.now()}-${++nextMermaidRenderId}`;

      try {
        const renderTask = mermaidRenderChain.then(() => mermaidApi!.render(renderId, source));
        mermaidRenderChain = renderTask.then(() => undefined, () => undefined);
        const { svg, bindFunctions } = await renderTask;
        if (currentToken !== renderToken) {
          return;
        }
        node.innerHTML = svg;
        bindFunctions?.(node);

        const diagram = node.querySelector<SVGElement>('svg');
        if (!diagram) {
          continue;
        }
        diagram.classList.add('mermaid-image');
        diagram.setAttribute('role', 'button');
        diagram.setAttribute('tabindex', '0');
        diagram.setAttribute('aria-label', 'Open Mermaid diagram as image');
        const openImage = (event: Event) => {
          const target = event.target;
          if (target instanceof Element && target.closest('a')) {
            return;
          }
          event.preventDefault();
          event.stopPropagation();
          mermaidImageZoom = 1;
          openedMermaidSvg = diagram.outerHTML;
        };
        diagram.addEventListener('click', openImage);
        diagram.addEventListener('keydown', (event) => {
          if (event.key !== 'Enter' && event.key !== ' ') return;
          openImage(event);
        });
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
      openedMermaidSvg = null;
      for (const button of copyButtons) void unmount(button);
    };
  });

  $effect(() => {
    if (!openedMermaidSvg) return;
    void tick().then(fitMermaidImage);
  });
</script>

<svelte:window onkeydown={(event) => {
  if (!openedMermaidSvg) return;
  event.stopPropagation();
  if (event.key === 'Escape') {
    event.preventDefault();
    openedMermaidSvg = null;
  }
}} />

<div class={cn("message-content", className)} bind:this={container}>
  {@html htmlContent}
</div>

{#if openedMermaidSvg}
  <div
    class="mermaid-image-modal fixed inset-0 z-[3000] flex items-center justify-center p-6 bg-black/72"
    role="presentation"
    onclick={(event) => {
      event.stopPropagation();
      if (event.target === event.currentTarget) openedMermaidSvg = null;
    }}
  >
    <div
      class="relative max-h-[92vh] max-w-[min(96vw,1400px)] overflow-auto rounded-lg border border-border bg-background p-4 shadow-[0_20px_60px_color-mix(in_srgb,#000_38%,transparent)]"
      role="dialog"
      aria-modal="true"
      aria-label="Mermaid diagram"
    >
      <button
        class="absolute top-2 right-2 z-[1] size-[30px] cursor-pointer rounded-full border border-border bg-card p-0 text-3xl leading-none text-foreground"
        type="button"
        aria-label="Close Mermaid diagram"
        onclick={() => openedMermaidSvg = null}
      >
        ×
      </button>
      <div
        class="mermaid-image-modal-viewport flex h-[min(78vh,820px)] w-[min(90vw,1400px)] cursor-grab select-none items-start overflow-auto overscroll-contain bg-background active:cursor-grabbing"
        role="application"
        aria-label="Mermaid diagram viewport"
        bind:this={mermaidImageViewport}
        onwheel={handleMermaidImageWheel}
        onpointerdown={handleMermaidPointerDown}
        onpointermove={handleMermaidPointerMove}
        onpointerup={handleMermaidPointerEnd}
        onpointercancel={handleMermaidPointerEnd}
      >
        <div class="mermaid-image-modal-stage mx-auto flex-none" style={`width: ${mermaidImageZoom * 100}%`}>
          {@html openedMermaidSvg}
        </div>
      </div>
    </div>
  </div>
{/if}
