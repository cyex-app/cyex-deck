<!-- V114-39 V114-40 What happens to what you send: shorter links and a name colour that moves on
     after each message. Both off. Sits in the Chat page after Links. -->
<script lang="ts">
  import { tick } from 'svelte';
  import FormField from '../FormField.svelte';
  import GateFlag from '../../../components/GateFlag.svelte';
  import NumberField from '../../../components/NumberField.svelte';
  import Row from '../../../components/Row.svelte';
  import Segmented from '../../../components/Segmented.svelte';
  import Toggle from '../../../components/Toggle.svelte';
  import type { ShortenService } from '../../../ipc/bindings/ShortenService';
  import { accounts } from '../../../lib/accounts.svelte';
  import { settings } from '../../../lib/settings.svelte';
  import { parseColors, validTemplate } from '../outgoing';
  import SectionHead from '../SectionHead.svelte';

  const c = $derived(settings.v.chat);
  const s = $derived(c.shortenLinks);
  const cycle = $derived(c.colorCycle);

  const SERVICES: { value: ShortenService; label: string }[] = [
    { value: 'off', label: 'Off' },
    { value: 'isGd', label: 'is.gd' },
    { value: 'vGd', label: 'v.gd' },
    { value: 'custom', label: 'Your own' },
  ];

  let badTemplate = $state(false);
  /** "Your own" was picked and its address is still to be typed; nothing is saved before that. */
  let wantsOwn = $state(false);
  const showTemplate = $derived(s.service === 'custom' || !!s.template || wantsOwn);
  function saveTemplate(e: Event & { currentTarget: HTMLInputElement }) {
    const template = e.currentTarget.value.trim();
    badTemplate = template !== '' && !validTemplate(template);
    // A typed non-address is flagged, not kept.
    if (badTemplate) return;
    // The service turns on once a valid address is in.
    if (wantsOwn && template) {
      wantsOwn = false;
      void settings.patch('chat', { shortenLinks: { template, service: 'custom' } });
    } else void settings.patch('chat', { shortenLinks: { template } });
  }
  function pickService(service: ShortenService) {
    // Your own service needs its address first.
    if (service === 'custom' && !validTemplate(s.template)) {
      wantsOwn = true;
      void tick().then(() => document.querySelector<HTMLElement>('[data-setting="chat.shortenLinks.template"] input')?.focus());
      return;
    }
    wantsOwn = false;
    void settings.patch('chat', { shortenLinks: { service } });
  }

  let badColors = $state(false);
  const colorText = $derived(cycle.colors.join(', '));
  function saveColors(e: Event & { currentTarget: HTMLInputElement }) {
    const list = parseColors(e.currentTarget.value);
    badColors = list === null;
    if (list) void settings.patch('chat', { colorCycle: { colors: list } });
  }
  function toggleAccount(id: string, on: boolean) {
    const rest = cycle.accounts.filter((a) => a !== id);
    void settings.patch('chat', { colorCycle: { accounts: on ? [...rest, id] : rest } });
  }
</script>

<SectionHead title="Links you send">Long links in your messages can go out as short ones.</SectionHead>
<Row
  setting="chat.shortenLinks.service"
  label="Shorten links you send"
  hint="The link is sent to that service to get a short one. If it fails or takes over 2 seconds, your message goes out as typed."
>
  <Segmented label="Shorten links you send" options={SERVICES} value={s.service} onchange={(v) => pickService(v as ShortenService)} />
</Row>
{#if s.service !== 'off'}
  <Row setting="chat.shortenLinks.minLength" label="Only links longer than" hint="Shorter links stay as they are.">
    <NumberField
      label="Shorten links longer than"
      value={s.minLength}
      min={20}
      max={200}
      unit="characters"
      width="64px"
      onchange={(v) => void settings.patch('chat', { shortenLinks: { minLength: v } })}
    />
  </Row>
{/if}
{#if showTemplate}
  <FormField
    setting="chat.shortenLinks.template"
    label="Your service’s address"
    hint="An https address with {'{url}'} where the link goes. It answers with the short link as plain text."
    problem={badTemplate ? 'Use an address like https://example.com/short?u={url}.' : null}
  >
    <input class="field" spellcheck="false" autocomplete="off" value={s.template} oninput={() => (badTemplate = false)} onchange={saveTemplate} />
  </FormField>
{/if}

<SectionHead title="Name color">Your name color changes after each message you send.</SectionHead>
{#each accounts.list as a (a.userId)}
  <Row
    setting={a === accounts.list[0] ? 'chat.colorCycle.accounts' : undefined}
    label={`Cycle for ${a.displayName}`}
    hint={accounts.can('chatColor', a.userId) ? 'Changes at most every 2 seconds.' : 'Needs the sign-in that allows name colors.'}
  >
    {#if !accounts.can('chatColor', a.userId)}<GateFlag kind="helix" account={a.userId} />{/if}
    <Toggle
      label={`Cycle name color for ${a.displayName}`}
      checked={cycle.accounts.includes(a.userId)}
      onchange={(on) => toggleAccount(a.userId, on)}
    />
  </Row>
{:else}
  <Row setting="chat.colorCycle.accounts" label="Cycle name color" hint="Sign in to use it.">
    <Toggle label="Cycle name color" checked={false} disabled onchange={() => {}} />
  </Row>
{/each}
<FormField
  setting="chat.colorCycle.colors"
  label="Colors"
  hint="Hex colors in order, like #ff6600, #1e90ff. Empty uses Twitch’s named colors. Hex colors need Prime or Turbo; without it the nearest named color is used."
  problem={badColors ? 'Use hex colors like #ff6600.' : null}
>
  <input
    class="field"
    spellcheck="false"
    autocomplete="off"
    placeholder="Twitch’s named colors"
    value={colorText}
    oninput={() => (badColors = false)}
    onchange={saveColors}
  />
</FormField>
