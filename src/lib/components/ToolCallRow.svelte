<script module lang="ts">
  import { Brain, ChevronRight, CircleAlert, File, FilePen, FilePlus, GitFork, Search, Terminal, TextQuote, Wrench } from '@lucide/svelte';

  export const toolIcons = {
    read: File, run: Terminal, edit: FilePen, write: FilePlus, search: Search,
    delegate: GitFork, tool: Wrench, thinking: Brain, output: TextQuote,
  };
</script>

<script lang="ts">
  import type { TranslationKey } from '../i18n';
  import { isToolCall, toolAction, type MessageBlock, type ToolRow } from '../toolCalls';

  let { row, t, MarkdownComponent }: {
    row: ToolRow;
    t: (key: TranslationKey) => string;
    MarkdownComponent: typeof import('./Markdown.svelte').default | null;
  } = $props();
  let open = $state(false);

  function preview(block: MessageBlock): string {
    const raw = block.content.trim();
    if (!isToolCall(block) || !raw.startsWith('{')) return raw.slice(0, 512);
    try {
      const args = JSON.parse(raw);
      const value = args.command ?? args.cmd ?? args.pattern ?? args.query ?? args.file_path
        ?? args.filePath ?? args.path ?? args.url ?? args.description ?? args.prompt;
      if (typeof value === 'string') return value.slice(0, 512);
      if (Array.isArray(value)) return value.join(' ').slice(0, 512);
      return raw.length > 4096 ? raw.slice(0, 512) : JSON.stringify(args).slice(0, 512);
    } catch {
      // Indexed arguments may be truncated in the middle of a JSON value.
      return raw.slice(0, 512);
    }
  }

  let name = $derived(row.primary.name || '');
  let action = $derived(toolAction(row.primary));
  let Icon = $derived(toolIcons[action]);
  let summary = $derived(preview(row.primary));
  let failed = $derived(row.parts.some(part => part.isError));
</script>

<details class="group/tool" bind:open>
  <summary class="flex h-[35px] cursor-pointer list-none items-center gap-2 px-3.5 text-base text-secondary-foreground hover:bg-foreground/4 focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-primary group-open/tool:bg-foreground/4 [&::-webkit-details-marker]:hidden">
    <Icon size={14} class="shrink-0" aria-hidden="true" />
    <span class="max-w-[45%] shrink-0 truncate font-medium" title={name}>{action === 'tool' && name ? name : t(`detail.${action}`)}</span>
    <span class="min-w-0 flex-1 truncate text-foreground">{summary}</span>
    {#if failed}
      <CircleAlert size={14} class="shrink-0 text-accent-red" aria-label={t('detail.tool_failed')} />
    {/if}
    <ChevronRight size={13} class="shrink-0 group-open/tool:rotate-90" aria-hidden="true" />
  </summary>
  {#if open}
    <div class="space-y-2.5 border-t border-divider bg-card px-3.5 py-3 text-sm [overflow-wrap:anywhere]">
      <div class="flex flex-wrap items-baseline gap-x-2 text-secondary-foreground">
        {#if name}<span class="font-medium text-foreground">{name}</span>{/if}
        {#if row.primary.callId}<span class="select-all text-xs">{t('detail.call_id')}: {row.primary.callId}</span>{/if}
      </div>
      {#each row.parts as part}
        <div>
          <div class="mb-1 flex items-center gap-2 text-secondary-foreground">
            <span>{part.kind === 'thinking' ? t('detail.thinking') : isToolCall(part) ? t('detail.arguments') : t('detail.output')}</span>
            {#if part.isError}<span class="text-accent-red">{t('detail.tool_failed')}</span>{/if}
            {#if part.truncated}<span>{t('detail.truncated')}</span>{/if}
            {#if part.timestamp}<span class="ml-auto text-xs tabular-nums">{part.timestamp}</span>{/if}
          </div>
          {#if part.kind === 'thinking' && MarkdownComponent}
            <MarkdownComponent content={part.content} />
          {:else}
            <pre class="m-0 max-h-80 overflow-auto rounded-xs bg-muted/70 p-2 font-mono whitespace-pre-wrap [overflow-wrap:anywhere]">{part.content}</pre>
          {/if}
        </div>
      {/each}
    </div>
  {/if}
</details>
