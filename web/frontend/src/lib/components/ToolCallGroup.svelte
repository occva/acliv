<script lang="ts">
  import { ChevronRight } from '@lucide/svelte';
  import type { TranslationKey, TranslationParams } from '../i18n';
  import { summarizeTools, toolAction, type ToolRow } from '../toolCalls';
  import ToolCallRow, { toolIcons } from './ToolCallRow.svelte';

  let { rows, t, MarkdownComponent }: {
    rows: ToolRow[];
    t: (key: TranslationKey, params?: TranslationParams) => string;
    MarkdownComponent: typeof import('./Markdown.svelte').default | null;
  } = $props();
  let open = $state(false);
  let summary = $derived(summarizeTools(rows));
  let label = $derived(summary.count
    ? t('detail.tool_count', { count: summary.count })
    : t(`detail.${toolAction(rows[0].primary)}`));
</script>

<details class="message process-detail group/process w-full min-w-0 overflow-hidden rounded-md border border-border bg-background" bind:open>
  <summary class="flex h-[35px] cursor-pointer list-none items-center gap-1.5 bg-muted/75 px-3.5 text-base text-secondary-foreground hover:bg-muted hover:text-foreground focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-primary [&::-webkit-details-marker]:hidden" title={label} aria-label={label}>
    {#each summary.actions as action}
      {@const Icon = toolIcons[action]}
      <Icon size={14} aria-hidden="true" />
    {:else}
      {@const Icon = toolIcons[toolAction(rows[0].primary)]}
      <Icon size={14} aria-hidden="true" />
      <span>{label}</span>
    {/each}
    {#if summary.remaining > 0}<span class="text-sm tabular-nums">+{summary.remaining}</span>{/if}
    <ChevronRight size={13} class="ml-auto group-open/process:rotate-90" aria-hidden="true" />
  </summary>
  {#if open}
    <div class="divide-y divide-border border-t border-border">
      {#each rows as row (row.primary.seqStart)}
        <ToolCallRow {row} {t} {MarkdownComponent} />
      {/each}
    </div>
  {/if}
</details>
