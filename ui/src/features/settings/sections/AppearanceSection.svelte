<script lang="ts">
  import SectionHead from '../SectionHead.svelte';
  import Button from '../../../components/Button.svelte';
  import Row from '../../../components/Row.svelte';
  import LayoutPicker from '../../../components/LayoutPicker.svelte';
  import Segmented from '../../../components/Segmented.svelte';
  import NumberField from '../../../components/NumberField.svelte';
  import Toggle from '../../../components/Toggle.svelte';
  import type { CustomTheme } from '../../../ipc/bindings/CustomTheme';
  import type { ThemeLook } from '../../../ipc/bindings/ThemeLook';
  import type { TabDensity } from '../../../ipc/bindings/TabDensity';
  import type { TabRows } from '../../../ipc/bindings/TabRows';
  import type { TabUnread } from '../../../ipc/bindings/TabUnread';
  import { themeIpc } from '../../../ipc/theme';
  import { settings } from '../../../lib/settings.svelte';
  import { ZOOMS } from '../../../lib/zoom';
  import { setBarSide } from '../../tabs/barSide';
  import { toast } from '../../../lib/toast.svelte';
  import ColorField from '../ColorField.svelte';
  import ResetSection from '../ResetSection.svelte';
  import { errorText } from '../../../lib/errors';
  import ThemeEditor from '../ThemeEditor.svelte';
  import ThemePicker from '../ThemePicker.svelte';
  import { withLink } from '../themeLink';
  import { accentOf, accentToStore, choiceOf, DEFAULT_ACCENT, defaultAccentOf } from '../themes';

  const a = $derived(settings.v.appearance);
  const g = $derived(settings.v.general);
  /** V106-02 The built-in themes, for the accent row (shared with ThemePicker). */
  let builtins = $state.raw<CustomTheme[]>([]);
  $effect(() => {
    void themeIpc
      .builtins()
      .then((list) => (builtins = list))
      .catch((e) => toast.error(errorText(e)));
  });
  const choice = $derived(choiceOf(a, builtins));
  /** U8 The custom theme in use, if any. */
  const active = $derived(choice.kind === 'custom' ? choice.theme : null);
  const accent = $derived(accentOf(a, choice));
  const defaultAccent = $derived(defaultAccentOf(choice));

  /** The theme as painted, for the editor and the accent note. */
  let look = $state<ThemeLook | null>(null);
  $effect(() => {
    // V108-P1 The look Rust paints from what it saved, after each save.
    void settings.saved('appearance');
    void themeIpc.look().then((l) => (look = l));
  });

  function saveTheme(next: CustomTheme) {
    // V109-T01 The link is Rust's: keep the one saved, not the editor's copy.
    const t = withLink(next, a.themes);
    void settings.patch('appearance', { themes: a.themes.map((x) => (x.id === t.id ? t : x)) });
  }

  /** Deletes at once; Undo puts the theme back where it was, and switches to it again if it was in use. */
  function deleteTheme(id: string) {
    const at = a.themes.findIndex((t) => t.id === id);
    const gone = a.themes[at];
    if (!gone) return;
    const wasUsed = a.themeId === id;
    void settings.patch('appearance', {
      themes: a.themes.filter((t) => t.id !== id),
      themeId: wasUsed ? '' : a.themeId,
    });
    toast.success(`Deleted “${gone.name}”.`, {
      action: {
        label: 'Undo',
        run: () => {
          const now = settings.v.appearance.themes.filter((t) => t.id !== id);
          void settings.patch('appearance', {
            themes: [...now.slice(0, at), gone, ...now.slice(at)],
            ...(wasUsed ? { themeId: id } : {}),
          });
        },
      },
    });
  }

  const DENSITIES: { value: TabDensity; label: string }[] = [
    { value: 'comfortable', label: 'Roomy' },
    { value: 'normal', label: 'Normal' },
    { value: 'compact', label: 'Compact' },
  ];
  /** F16 */
  const ROWS: { value: TabRows; label: string }[] = [
    { value: 'limit', label: 'Up to' },
    { value: 'all', label: 'All' },
  ];

  /** Zoom steps; the house style puts a space before the percent sign. */
  const ZOOM_STEPS = ZOOMS.map((z) => ({ value: z as number, label: `${z} %` }));

  const UNREAD: { value: TabUnread; label: string }[] = [
    { value: 'all', label: 'Messages' },
    { value: 'mentions', label: 'Mentions' },
    { value: 'off', label: 'Off' },
  ];

  // 3.3: tell the user when their color was nudged to stay visible.
  // V107-H13a The default accent on plain Dark and Light is the brand set (cyan in light), not a nudge.
  const brand = $derived(choice.kind !== 'builtin' && accent === defaultAccent);
  const adjusted = $derived(!!look && !brand && look.accent.accent !== accent);

  /** Sets the accent of the theme in use. Default (`null`) gives a built-in its own back;
   * the theme's own default is stored as a sentinel so it follows theme changes (V107-H18). */
  function writeAccent(v: string | null) {
    const s = accentToStore(choice, v);
    if (choice.kind === 'custom') saveTheme({ ...choice.theme, accent: s ?? defaultAccent });
    else if (choice.kind === 'builtin') void settings.patch('appearance', { accents: { [choice.theme.id]: s } });
    else void settings.patch('appearance', { accent: s ?? DEFAULT_ACCENT });
  }
</script>

<SectionHead title="Appearance" level={2} page="appearance" />

<SectionHead title="Colors">The theme and accent color.</SectionHead>
<Row setting="appearance.theme appearance.themes" label="Theme" hint="Make your own under Custom themes, or paste a link." stacked>
  <ThemePicker {a} {builtins} {choice} />
</Row>

{#if active}
  <ThemeEditor theme={active} {look} onchange={saveTheme} ondelete={() => deleteTheme(active.id)} />
{/if}

<Row setting="appearance.accent" label="Accent color" hint={adjusted ? 'Shown a bit lighter or darker here so it stays visible.' : undefined}>
  <ColorField
    value={accent}
    label="Accent color"
    width="92px"
    onchange={writeAccent}
    oninvalid={() => toast.error('Use a hex color like #145aff.')}
  />
  <Button variant="ghost" small disabled={accent === defaultAccent} onclick={() => writeAccent(null)}
    >Default</Button
  >
</Row>

<!-- T4 A picture of the accent, not controls: nothing here takes focus. -->
<div class="sample" inert>
  <span class="cap">Preview</span>
  <Button variant="primary" small>Button</Button>
  <span class="link">Accent text</span>
  <Toggle label="Sample" checked={true} onchange={() => {}} />
</div>

<Row setting="appearance.corners" label="Corners" hint="Sharp or rounded, everywhere in the app.">
  <Segmented
    label="Corners"
    options={[{ value: 'sharp', label: 'Sharp', cornerPreview: 'sharp' }, { value: 'rounded', label: 'Rounded', cornerPreview: 'rounded' }] as const}
    value={a.corners}
    onchange={(corners) => settings.patch('appearance', { corners })}
  />
</Row>

<Row setting="appearance.glass" label="Glass" hint="Menus and windows let a little of what’s behind them through, blurred.">
  <Toggle label="Glass" checked={a.glass} onchange={(glass) => settings.patch('appearance', { glass })} />
</Row>

<Row setting="appearance.zoom" label="Zoom" hint="Pop-outs follow. Overlays keep their own size.">
  <Segmented
    label="Zoom"
    options={ZOOM_STEPS}
    value={a.zoom}
    onchange={(v) => settings.patch('appearance', { zoom: v })}
  />
</Row>

<SectionHead title="Layout">Where the tab bar and chat sit.</SectionHead>
<Row
  stacked
  setting="appearance.tabBarSide general.chatPosition"
  label="Window layout"
  hint="Click an edge to move the tab bar, the middle to move chat. Arrow keys work too."
>
  <LayoutPicker
    tabs={a.tabBarSide}
    chat={g.chatPosition}
    onTabs={(v) => settings.patch('appearance', { tabBarSide: v })}
    onChat={(v) => settings.patch('general', { chatPosition: v })}
  />
</Row>
<!-- V110-U52 -->
<Row label="Tabs above chat" hint="Only when the chat is beside the stream.">
  <Toggle
    label="Tabs above chat"
    checked={a.tabBarSide === 'aboveChat'}
    onchange={(v) => setBarSide(v ? 'aboveChat' : 'back')}
  />
</Row>

<SectionHead title="Tabs">The tab bar at the top or side.</SectionHead>
<Row setting="appearance.tabDensity" label="Tab size" hint="Compact fits more tabs.">
  <Segmented
    label="Tab size"
    options={DENSITIES}
    value={a.tabDensity}
    onchange={(v) => settings.patch('appearance', { tabDensity: v })}
  />
</Row>

<Row setting="appearance.tabCloseButton" label="Close button on tabs" hint="Middle click still closes a tab when this is off.">
  <Toggle
    label="Close button on tabs"
    checked={a.tabCloseButton}
    onchange={(v) => settings.patch('appearance', { tabCloseButton: v })}
  />
</Row>

<Row setting="appearance.tabRows" label="Rows of tabs" hint="For a bar at the top or bottom. Past that it scrolls.">
  <Segmented label="Rows of tabs" options={ROWS} value={a.tabRows} onchange={(v) => settings.patch('appearance', { tabRows: v })} />
  {#if a.tabRows === 'limit'}
    <NumberField
      label="Most rows"
      steppers
      value={a.tabMaxRows}
      min={1}
      max={10}
      onchange={(v) => settings.patch('appearance', { tabMaxRows: v })}
    />
  {/if}
</Row>

<Row setting="appearance.tabOnlyLive" label="Only live tabs" hint="Hides tabs whose channels are offline. The one you’re on stays.">
  <Toggle
    label="Only live tabs"
    checked={a.tabOnlyLive}
    onchange={(v) => settings.patch('appearance', { tabOnlyLive: v })}
  />
</Row>

<Row setting="appearance.tabLock" label="Lock tabs" hint="Tabs can’t be dragged or rearranged.">
  <Toggle label="Lock tabs" checked={a.tabLock} onchange={(v) => settings.patch('appearance', { tabLock: v })} />
</Row>

<Row setting="appearance.audioFocus" label="One stream with sound" hint="With several streams in a tab, only one is heard. Click a stream to move the sound.">
  <Toggle
    label="One stream with sound"
    checked={a.audioFocus}
    onchange={(v) => settings.patch('appearance', { audioFocus: v })}
  />
</Row>

<Row setting="appearance.offerTogether" label="Offer Stream Together streams" hint="When a channel you watch streams together, offer the others’ streams in the same tab.">
  <Toggle
    label="Offer Stream Together streams"
    checked={a.offerTogether}
    onchange={(v) => settings.patch('appearance', { offerTogether: v })}
  />
</Row>

<Row setting="appearance.tabUnread" label="Light up tabs" hint="Background tabs light up on new chat, brighter for mentions.">
  <Segmented
    label="Light up tabs"
    options={UNREAD}
    value={a.tabUnread}
    onchange={(v) => settings.patch('appearance', { tabUnread: v })}
  />
</Row>

<!-- V107-R4 Reset takes the custom themes too: say so when there are some. V108-S2 The chat side lives here now and resets too. -->
<ResetSection
  partition="appearance"
  warn={a.themes.length ? 'Your custom themes are deleted too.' : undefined}
  onreset={() => void settings.patch('general', { chatPosition: null } as never)}
/>

<style>
  .cap {
    color: var(--dim);
    font-size: var(--text-hint);
  }
  .sample {
    display: flex;
    align-items: center;
    gap: 16px;
    padding: 12px 0;
    border-bottom: 1px solid var(--border);
  }
  .link {
    color: var(--accent-text);
    font-weight: 600;
  }
</style>
