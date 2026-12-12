<!-- V114-53 One channel's own switches: a button in its row opening a small popover. Raids,
     drops, moments and watch streaks are Default / On / Off, chat Default / Never / Live /
     Always. Saved on every change; a Default follows the global setting. -->
<script lang="ts">
  import IconButton from '../../components/IconButton.svelte';
  import Popover from '../../components/Popover.svelte';
  import Segmented from '../../components/Segmented.svelte';
  import type { ChatPresence } from '../../ipc/bindings/ChatPresence';
  import type { MinerChannelSwitches } from '../../ipc/bindings/MinerChannelSwitches';
  import { minerIpc } from '../../ipc/miner';
  import { errorText } from '../../lib/errors';
  import { settings } from '../../lib/settings.svelte';
  import { toast } from '../../lib/toast.svelte';
  import { chatDefaultLabel, chatValue, defaultLabel, hasOverride, triOf, triValue, withChange, type ChatChoice, type Tri } from './switches';

  interface Props {
    id: string;
    name: string;
  }

  let { id, name }: Props = $props();

  const m = $derived(settings.v.miner);
  const cur = $derived(m.overrides[id] as MinerChannelSwitches | undefined);
  let open = $state(false);

  const tri = (global: boolean) => [
    { value: 'default' as Tri, label: defaultLabel(global) },
    { value: 'on' as Tri, label: 'On' },
    { value: 'off' as Tri, label: 'Off' },
  ];
  const BOOLS = $derived([
    { key: 'raids', label: 'Raids', global: m.joinRaids },
    { key: 'drops', label: 'Drops', global: m.claimDrops },
    { key: 'moments', label: 'Moments', global: m.claimMoments },
    // A watch streak is picked unless the channel says no.
    { key: 'streak', label: 'Watch streaks', global: true },
  ] as const);
  const CHAT = $derived([
    { value: 'default' as ChatChoice, label: chatDefaultLabel(m.chat) },
    { value: 'never' as ChatChoice, label: 'Never' },
    { value: 'live' as ChatChoice, label: 'Live' },
    { value: 'always' as ChatChoice, label: 'Always' },
  ]);

  async function save(next: MinerChannelSwitches) {
    try {
      await minerIpc.switches(id, next);
    } catch (e) {
      toast.error(errorText(e));
    }
  }
</script>

<div class="wrap">
  <IconButton
    icon="sliders"
    label={`Switches for ${name}`}
    hint={hasOverride(cur) ? 'This channel has its own switches.' : undefined}
    size={14}
    badge={hasOverride(cur)}
    haspopup="dialog"
    expanded={open}
    onclick={() => (open = !open)}
  />
  <Popover bind:open label={`Switches for ${name}`}>
    <div class="box">
      {#each BOOLS as b (b.key)}
        <div class="line">
          <span class="lab">{b.label}</span>
          <Segmented
            label={b.label}
            options={tri(b.global)}
            value={triOf(cur?.[b.key])}
            onchange={(t: Tri) => void save(withChange(cur, b.key, triValue(t)))}
          />
        </div>
      {/each}
      <div class="line">
        <span class="lab">Chat</span>
        <Segmented
          label="Chat"
          options={CHAT}
          value={(cur?.chat ?? 'default') as ChatChoice}
          onchange={(c: ChatChoice) => void save(withChange(cur, 'chat', chatValue(c) as ChatPresence | null))}
        />
      </div>
    </div>
  </Popover>
</div>

<style>
  .wrap {
    position: relative;
    flex-shrink: 0;
  }
  .box {
    display: flex;
    flex-direction: column;
    gap: 10px;
    width: max-content;
    max-width: min(420px, calc(100vw - 32px));
  }
  .line {
    display: flex;
    flex-direction: column;
    gap: 4px;
  }
  .lab {
    color: var(--muted);
    font-size: 0.78rem;
    font-weight: 600;
  }
</style>
