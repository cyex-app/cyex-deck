<!-- V116-16 Where 7TV pictures load from: 7TV's own CDN or a mirror. One calm line while the
     mirror is skipped for not answering (lib/sevenTvCdn.ts). -->
<script lang="ts">
  import Row from '../../../components/Row.svelte';
  import Segmented from '../../../components/Segmented.svelte';
  import type { SevenTvCdn } from '../../../ipc/bindings/SevenTvCdn';
  import { everyShown } from '../../../lib/awake';
  import { settings } from '../../../lib/settings.svelte';
  import { cdnDown, hostOf, onCdnDown } from '../../../lib/sevenTvCdn';

  const CHOICES: SevenTvCdn[] = ['sevenTv', 'lilb'];
  const options = CHOICES.map((value) => ({ value, label: hostOf(value) }));
  const value = $derived(settings.v.chat.seventvCdn);

  let down = $state(cdnDown());
  $effect(() => {
    void value;
    down = cdnDown();
    const off = onCdnDown((d) => (down = d));
    // The pause ends on its own; look again now and then while this is open.
    const stop = everyShown(() => (down = cdnDown()), 30_000);
    return () => {
      off();
      stop();
    };
  });
</script>

<Row setting="chat.seventvCdn" label="7TV pictures from" hint="Emotes, badges, paints and profile pictures. The host you pick sees which ones you load.">
  <div class="pick">
    <Segmented label="7TV pictures from" {options} {value} onchange={(v) => settings.patch('chat', { seventvCdn: v })} />
    {#if down && value !== 'sevenTv'}
      <span class="note" role="status">{hostOf(value)} isn’t answering, using 7TV’s for now.</span>
    {/if}
  </div>
</Row>

<style>
  .pick {
    display: flex;
    flex-direction: column;
    align-items: flex-end;
    gap: 4px;
  }
  .note {
    color: var(--muted);
    font-size: var(--text-hint);
  }
</style>
