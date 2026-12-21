<script lang="ts">
  import { onDestroy } from 'svelte';
  import { Check, Copy } from '@lucide/svelte';

  let { code }: { code: string } = $props();
  let copied = $state(false);
  let resetTimer: ReturnType<typeof setTimeout> | undefined;

  async function copyCode(event: MouseEvent) {
    event.stopPropagation();
    try {
      await navigator.clipboard.writeText(code);
      copied = true;
      clearTimeout(resetTimer);
      resetTimer = setTimeout(() => copied = false, 2000);
    } catch (error) {
      console.error('Failed to copy code:', error);
    }
  }

  onDestroy(() => clearTimeout(resetTimer));
</script>

<button
  class="inline-flex min-h-[22px] items-center gap-1 rounded-xs border border-code-btn bg-transparent px-1.5 py-0.5 text-2xs leading-none text-code-foreground transition-colors duration-150 hover:border-accent-blue hover:bg-code-btn-hover light:bg-[rgba(0,0,0,0.03)] [&_svg]:size-[15px]"
  type="button"
  title={copied ? 'Copied' : 'Copy code'}
  aria-label={copied ? 'Copied' : 'Copy code'}
  onclick={copyCode}
>
  {#if copied}
    <Check size={16} />
  {:else}
    <Copy size={16} />
  {/if}
</button>
