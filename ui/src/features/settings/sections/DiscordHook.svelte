<!-- V114-38 Go-live posts to your own Discord webhook. The link is a secret: masked here, kept
     on this PC and left out of exports and share codes. Empty is off. -->
<script lang="ts">
  import IconButton from '../../../components/IconButton.svelte';
  import Row from '../../../components/Row.svelte';
  import Segmented from '../../../components/Segmented.svelte';
  import type { DiscordScope } from '../../../ipc/bindings/DiscordScope';
  import { settings } from '../../../lib/settings.svelte';
  import FormField from '../FormField.svelte';
  import { settingsIpc } from '../../../ipc/settings';
  import { validWebhook } from '../outgoing';
  import SectionHead from '../SectionHead.svelte';

  const d = $derived(settings.v.notifications.discord);

  const SCOPES: { value: DiscordScope; label: string }[] = [
    { value: 'all', label: 'Every live alert' },
    { value: 'favorites', label: 'Favorites only' },
  ];

  let show = $state(false);
  let bad = $state(false);
  // The link lives in the credential store; the settings value is always empty.
  let url = $state('');
  $effect(() => void settingsIpc.discordWebhook().then((u) => (url = u)));

  function save(e: Event & { currentTarget: HTMLInputElement }) {
    const typed = e.currentTarget.value.trim();
    bad = typed !== '' && !validWebhook(typed);
    // A typed non-webhook is flagged, not kept.
    if (bad) return;
    url = typed;
    void settings.patch('notifications', { discord: { url: typed } });
  }
</script>

<SectionHead title="Discord">Post to your own Discord channel when someone goes live.</SectionHead>
<FormField
  setting="notifications.discord.url"
  label="Webhook link"
  hint="From a channel’s Integrations in Discord. Empty: off. Kept on this PC only; never in exports or share codes."
  problem={bad ? 'Use a link like https://discord.com/api/webhooks/…' : null}
>
  <div class="secret">
    <input
      class="field"
      type={show ? 'text' : 'password'}
      spellcheck="false"
      autocomplete="off"
      value={url}
      oninput={() => (bad = false)}
      onchange={save}
    />
    <IconButton icon={show ? 'eyeOff' : 'eye'} label={show ? 'Hide' : 'Show'} onclick={() => (show = !show)} />
  </div>
</FormField>
{#if url}
  <Row setting="notifications.discord.scope" label="Post for" hint="Posts follow your live alerts above. Favorites are the channels you starred in Discover.">
    <Segmented label="Post for" options={SCOPES} value={d.scope} onchange={(v) => void settings.patch('notifications', { discord: { scope: v as DiscordScope } })} />
  </Row>
{/if}

<style>
  .secret {
    display: flex;
    align-items: center;
    gap: 4px;
  }
  .secret .field {
    flex: 1;
    min-width: 0;
  }
</style>
