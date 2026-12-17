<!-- U4 Streamer mode: when it turns on and what it keeps off your stream. -->
<script lang="ts">
  import { sysWord } from '../../../lib/platform';
  import { enterKey } from '../../../lib/keys';
  import SectionHead from '../SectionHead.svelte';
  import Row from '../../../components/Row.svelte';
  import Segmented from '../../../components/Segmented.svelte';
  import Toggle from '../../../components/Toggle.svelte';
  import type { StreamerMode } from '../../../ipc/bindings/StreamerMode';
  import type { StreamerWhen } from '../../../ipc/bindings/StreamerWhen';
  import { settings } from '../../../lib/settings.svelte';
  import { streamer } from '../../../lib/streamer.svelte';
  import { tooltip } from '../../../components/tooltip.svelte';
  import { APP_NAME_PROBLEM, validAppName } from '../streamerApps';

  const s = $derived(settings.v.general.streamer);

  const WHEN: { value: StreamerWhen; label: string }[] = [
    { value: 'auto', label: 'While streaming' },
    { value: 'on', label: 'Always' },
    { value: 'off', label: 'Off' },
  ];

  type Hide = 'hideLinkPreviews' | 'hideAvatars' | 'hideModActions' | 'hideWhispers' | 'noNotifications' | 'muteSounds' | 'hideStats';
  const HIDES: { key: Hide; label: string; hint: string }[] = [
    { key: 'hideLinkPreviews', label: 'Link previews', hint: 'Pictures and cards for links in chat.' },
    { key: 'hideAvatars', label: 'Profile pictures', hint: 'Blurred on usercards until you click them.' },
    { key: 'hideModActions', label: 'Mod actions', hint: 'Timeouts, bans and deleted messages.' },
    { key: 'hideWhispers', label: 'Whispers', hint: 'In chat, and their pop-ups and sounds.' },
    { key: 'noNotifications', label: 'Notifications', hint: `${sysWord('Windows', 'Desktop')} pop-ups and cards in the app: live, drops, badges, whispers, the bell.` },
    { key: 'muteSounds', label: 'Sounds', hint: 'Mentions, highlights and whispers.' },
    { key: 'hideStats', label: 'Stats', hint: 'Covers the Stats page and holds back milestone cards.' },
  ];

  const status = $derived(
    streamer.active
      ? streamer.state.forced
        ? 'On now, turned on by hand.'
        : streamer.state.appRunning
          ? 'On now: a streaming app is running.'
          : 'On now.'
      : streamer.state.forced
        ? 'Off for now, turned off by hand.'
        : 'Off now.',
  );

  const patch = (p: Partial<StreamerMode>) => settings.patch('general', { streamer: p });

  let adding = $state('');
  let badName = $state(false);
  function addApp() {
    const name = adding.trim();
    badName = false;
    if (!name) return;
    // V110-F101 Not a file name: say so and keep what was typed.
    if (!validAppName(name)) {
      badName = true;
      return;
    }
    void patch({ apps: [...s.apps, name.toLowerCase().endsWith('.exe') ? name : `${name}.exe`] });
    adding = '';
  }
</script>

<SectionHead title="Streamer mode" level={2} page="streamer">{status}</SectionHead>

<Row setting="general.streamer.when" label="Turn on" hint="While streaming: when one of the apps below runs.">
  <Segmented label="Turn on" options={WHEN} value={s.when} onchange={(when) => patch({ when })} />
</Row>

{#if s.when === 'auto'}
  <Row setting="general.streamer.apps" label="Streaming apps" hint="Their program file names, like obs64.exe." stacked>
    <div class="apps">
      {#each s.apps as app (app)}
        <span class="chip" use:tooltip={{ label: app, when: () => app.length > 20 }}
          ><span class="name">{app}</span><button aria-label="Remove {app}" onclick={() => patch({ apps: s.apps.filter((a) => a !== app) })}
            >×</button
          ></span
        >
      {/each}
      <input
        class="field"
        placeholder="Add an app"
        aria-label="Add an app"
        bind:value={adding}
        aria-invalid={badName}
        oninput={() => (badName = false)}
        onkeydown={(e) => enterKey(e) && addApp()}
        onblur={addApp}
      />
    </div>
    <p class="problem" aria-live="polite">{badName ? APP_NAME_PROBLEM : ''}</p>
  </Row>
{/if}

<SectionHead title="Hide">What to keep off your screen while streamer mode is on.</SectionHead>
{#each HIDES as h (h.key)}
  <Row setting="general.streamer.{h.key}" label={h.label} hint={h.hint}>
    <Toggle label={h.label} checked={s[h.key]} onchange={(v) => patch({ [h.key]: v })} />
  </Row>
{/each}
<!-- V116-10 Always, not a choice. -->
<p class="always" data-setting="streamer:discord">Discord activity is never shared while streamer mode is on.</p>

<style>
  .always {
    margin: 10px 0 0;
    color: var(--dim);
    font-size: var(--text-hint);
  }
  .apps {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px;
    min-width: 0;
    max-width: 100%;
  }
  /* V110-F101 A long name cuts off inside the chip instead of widening the page. */
  .name {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .problem {
    margin: 4px 0 0;
    min-height: 1lh;
    color: var(--red);
    font-size: var(--text-hint);
  }
  .chip {
    max-width: 100%;
    min-width: 0;
    display: inline-flex;
    align-items: center;
    gap: 4px;
    height: 26px;
    padding: 0 4px 0 9px;
    background: var(--elevated);
    border: 1px solid var(--border-strong);
    border-radius: var(--radius);
    font: 0.78rem var(--font-mono);
  }
  .chip button {
    flex: none;
    position: relative;
    padding: 0 4px;
    background: none;
    border: 0;
    color: var(--dim);
    cursor: pointer;
  }
  .chip button:hover {
    color: var(--text);
  }
  /* V110-F31 24 px to hit: the glyph box is about 15 px, so the pad is a fixed 24 px square centred on it. */
  .chip button::before {
    content: '';
    position: absolute;
    top: 50%;
    left: 50%;
    width: 24px;
    height: 24px;
    transform: translate(-50%, -50%);
  }
  .field {
    width: 160px;
    height: 26px;
  }
</style>
