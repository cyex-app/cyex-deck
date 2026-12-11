<!-- V114-37 One line of the Activity feed: where it happened, what, and the words the person
     added. Click opens the channel (a tab, or the channel page). -->
<script lang="ts">
  import type { ActivityEntry } from '../../ipc/bindings/ActivityEntry';
  import { notifyEvents } from '../../ipc/notify';

  let { entry }: { entry: ActivityEntry } = $props();
</script>

<button class="row" onclick={() => void notifyEvents.open({ kind: 'channel', login: entry.channel })}>
  <b class="chan">{entry.channel}</b>
  <span class="text">{entry.text}</span>
  {#if entry.message}<span class="said">{entry.message}</span>{/if}
</button>

<style>
  .row {
    display: flex;
    flex-wrap: wrap;
    align-items: baseline;
    gap: 2px 6px;
    width: 100%;
    padding: 0;
    background: none;
    border: 0;
    color: inherit;
    font: inherit;
    text-align: left;
    cursor: pointer;
  }
  .chan {
    color: var(--muted);
    font-weight: 600;
  }
  .text {
    min-width: 0;
    overflow-wrap: anywhere;
  }
  .said {
    flex-basis: 100%;
    color: var(--muted);
    overflow-wrap: anywhere;
  }
</style>
