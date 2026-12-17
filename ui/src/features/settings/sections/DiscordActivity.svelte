<!-- V116-10 Discord activity: off by default; when on, just "Watching Twitch" or the channel too.
     Never-share list, the link line and the tray pause. Rust decides what is sent
     (app/src/discord_activity). Greyed out in a build without a Discord app ID. -->
<script lang="ts">
  import Button from '../../../components/Button.svelte';
  import Icon from '../../../components/Icon.svelte';
  import Row from '../../../components/Row.svelte';
  import Segmented from '../../../components/Segmented.svelte';
  import Toggle from '../../../components/Toggle.svelte';
  import type { ChannelInfo } from '../../../ipc/bindings/ChannelInfo';
  import type { DiscordActivity } from '../../../ipc/bindings/DiscordActivity';
  import type { DiscordActivityState } from '../../../ipc/bindings/DiscordActivityState';
  import type { DiscordDetail } from '../../../ipc/bindings/DiscordDetail';
  import { discordActivityIpc } from '../../../ipc/discordActivity';
  import { settings } from '../../../lib/settings.svelte';
  import { toast } from '../../../lib/toast.svelte';
  import { pollDiscordActivity } from '../../discord/discordActivity.svelte';
  import { DETAILS, linkLine, MAX_NEVER, withNever, withoutNever } from '../../discord/discordText';
  import ChannelPicker from '../../tabs/ChannelPicker.svelte';
  import SectionHead from '../SectionHead.svelte';

  const d = $derived(settings.v.general.discord);
  const save = (p: Partial<DiscordActivity>) => void settings.patch('general', { discord: { ...d, ...p } });

  let st = $state<DiscordActivityState | null>(null);
  $effect(() => pollDiscordActivity((s) => (st = s)));
  const ready = $derived(st?.available === true);
  const on = $derived(ready && d.share);
  const line = $derived(on && st ? linkLine(st) : '');

  async function resume() {
    try {
      st = await discordActivityIpc.pause(false);
    } catch {
      /* the next poll shows it */
    }
  }

  let text = $state('');
  let picked = $state<ChannelInfo | null>(null);
  function add() {
    if (!picked) return;
    const c = { id: picked.id, login: picked.login };
    if (d.never.some((x) => x.id === c.id)) toast.info(`${picked.name} is on the list already.`);
    else if (d.never.length >= MAX_NEVER) toast.info(`${MAX_NEVER} at most.`);
    else save({ never: withNever(d.never, c) });
    text = '';
    picked = null;
  }
</script>

<SectionHead title="Discord">What your Discord profile shows while you watch a live stream.</SectionHead>
<Row
  setting="general.discord.share"
  label="Share on Discord"
  hint={st && !ready ? 'Not set up in this build.' : 'Off by default. Never in streamer mode, and never for VODs or clips.'}
>
  {#if line}<span class="link" class:paused={st?.paused}>{line}</span>{/if}
  {#if on && st?.paused}<Button onclick={() => void resume()}>Resume</Button>{/if}
  <Toggle label="Share on Discord" checked={on} disabled={!ready} onchange={(share) => save({ share })} />
</Row>
{#if on}
  <Row setting="general.discord.detail" label="Show" hint={DETAILS.find((x) => x.value === d.detail)?.preview}>
    <Segmented label="Show" options={DETAILS} value={d.detail} onchange={(detail: DiscordDetail) => save({ detail })} />
  </Row>
  <Row
    setting="general.discord.never"
    label="Never share these channels"
    hint="Watching one of them shows “Watching Twitch”, never its name."
    stacked
  >
    <div class="add">
      <div class="picker" role="presentation" onkeydown={(e) => { if (e.key === 'Escape' && text) { e.stopPropagation(); text = ''; } }}>
        <ChannelPicker bind:text bind:picked onsubmit={add} />
      </div>
      <Button disabled={!picked} onclick={add}>Add</Button>
    </div>
    {#if d.never.length}
      <div class="chips">
        {#each d.never as c (c.id)}
          <button class="chip" aria-label="Share {c.login || c.id} again" onclick={() => save({ never: withoutNever(d.never, c.id) })}>
            {c.login || c.id}<Icon name="x" size={12} />
          </button>
        {/each}
      </div>
    {/if}
  </Row>
{/if}

<style>
  .link {
    font-size: var(--text-hint);
    color: var(--dim);
    white-space: nowrap;
  }
  .link.paused {
    color: var(--muted);
  }
  .add {
    display: flex;
    align-items: flex-start;
    gap: 8px;
    max-width: 520px;
  }
  .picker {
    flex: 1;
    min-width: 0;
  }
  .chips {
    display: flex;
    flex-wrap: wrap;
    gap: 4px;
  }
  .chip {
    display: flex;
    align-items: center;
    gap: 5px;
    min-height: 24px;
    padding: 1px 8px;
    background: none;
    border: 1px solid var(--border);
    border-radius: var(--radius);
    color: var(--muted);
    font-size: 0.78rem;
  }
  .chip:hover {
    border-color: var(--border-strong);
    color: var(--text);
  }
</style>
