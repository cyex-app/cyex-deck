<!-- 1.35 Edit the stream title and change the category. Categories are searched as you
     type; saving sends only what changed. V114-16 Behind "More": tags, language, content
     labels and branded content. -->
<script lang="ts">
  import { enterKey } from '../../lib/keys';
  import Button from '../../components/Button.svelte';
  import Checkbox from '../../components/Checkbox.svelte';
  import Icon from '../../components/Icon.svelte';
  import NeedsSignIn from '../../components/NeedsSignIn.svelte';
  import Select from '../../components/Select.svelte';
  import Toggle from '../../components/Toggle.svelte';
  import type { BroadcastExtras } from '../../ipc/bindings/BroadcastExtras';
  import type { CategoryHit } from '../../ipc/bindings/CategoryHit';
  import { smIpc } from '../../ipc/streammanager';
  import { toast } from '../../lib/toast.svelte';
  import Card from '../../components/PanelCard.svelte';
  import SmProblem from './SmProblem.svelte';
  import { errorText } from '../../lib/errors';
  import { addTag, LABELS, READ_ONLY_LABEL, labelChanges, LANGUAGES, languageValue, MAX_TAGS, sameList, TAG_MAX } from './infoMore';
  import { useOwner } from './owner';

  const TITLE_MAX = 140;

  let saved = $state({ title: '', gameId: '', gameName: '', language: 'en', tags: [] as string[] });
  let title = $state('');
  let game = $state<{ id: string; name: string }>({ id: '', name: '' });
  let query = $state('');
  let hits = $state<CategoryHit[]>([]);
  let loaded = $state(false);
  let saving = $state(false);
  /** V110-F84 The first read failed: the fields stay shut, and Retry reads again. */
  let failed = $state('');

  // V114-16 The More fold. `extras` is undefined until read, null when the sign-in lacks the scope.
  const owner = useOwner();
  const who = $derived(owner.who?.accountId ?? owner.account);
  let more = $state(false);
  let language = $state('en');
  let tags = $state<string[]>([]);
  let tagText = $state('');
  let extras = $state<BroadcastExtras | null | undefined>(undefined);
  let labels = $state<string[]>([]);
  let branded = $state(false);

  function loadExtras() {
    smIpc
      .infoExtras()
      .then((x) => {
        extras = x;
        labels = x?.contentClassificationLabels ?? [];
        branded = x?.isBrandedContent ?? false;
      })
      .catch((e) => {
        extras = null;
        toast.error(errorText(e));
      });
  }

  function toggleMore() {
    more = !more;
    if (more && extras === undefined) loadExtras();
  }

  function load() {
    failed = '';
    smIpc
      .info()
      .then((i) => {
        saved = { title: i.title, gameId: i.gameId, gameName: i.gameName, language: languageValue(i.broadcasterLanguage), tags: [...i.tags] };
        title = i.title;
        game = { id: i.gameId, name: i.gameName };
        language = saved.language;
        tags = [...i.tags];
        if (more) loadExtras();
        // Undo puts labels and branded back from what was read, whether or not More is open.
        labels = extras?.contentClassificationLabels ?? [];
        branded = extras?.isBrandedContent ?? false;
        loaded = true;
      })
      .catch((e) => {
        if (loaded) toast.error(errorText(e));
        else failed = errorText(e);
      });
  }
  load();

  // Search after a short pause in typing.
  $effect(() => {
    const q = query.trim();
    if (!q) {
      hits = [];
      return;
    }
    // A late answer can't reopen the list after a pick or a newer query.
    let stale = false;
    const t = setTimeout(() => {
      smIpc
        .categories(q)
        .then((h) => !stale && (hits = h))
        .catch(() => !stale && (hits = []));
    }, 250);
    return () => {
      stale = true;
      clearTimeout(t);
    };
  });

  const moreChanged = $derived(
    language !== saved.language ||
      !sameList(tags, saved.tags) ||
      (!!extras && (labelChanges(extras.contentClassificationLabels, labels) !== null || branded !== extras.isBrandedContent)),
  );
  const changed = $derived(loaded && (title.trim() !== saved.title || game.id !== saved.gameId || moreChanged));
  // v1.07 T4: only a title emptied here blocks saving; a channel without one can still change its category.
  const canSave = $derived(changed && !saving && (title.trim() !== '' || saved.title === ''));

  function pick(h: CategoryHit) {
    game = { id: h.id, name: h.name };
    query = '';
    hits = [];
  }

  function save() {
    const t = title.trim();
    saving = true;
    smIpc
      .setInfo({
        title: t !== saved.title ? t : null,
        gameId: game.id !== saved.gameId ? game.id : null,
        gameName: game.id !== saved.gameId ? game.name : null,
        language: language !== saved.language ? language : null,
        tags: !sameList(tags, saved.tags) ? tags : null,
        labels: extras ? labelChanges(extras.contentClassificationLabels, labels) : null,
        branded: extras && branded !== extras.isBrandedContent ? branded : null,
      })
      .then(() => {
        saved = { title: t, gameId: game.id, gameName: game.name, language, tags: [...tags] };
        if (extras) extras = { contentClassificationLabels: [...labels], isBrandedContent: branded };
        toast.success('Saved.');
      })
      .catch((e) => toast.error(errorText(e)))
      .finally(() => (saving = false));
  }

  function takeTag() {
    tags = addTag(tags, tagText);
    tagText = '';
  }

  const art = (url: string) => url.replace('{width}', '26').replace('{height}', '35');
</script>

<Card title="Stream info">
  {#if failed && !loaded}
    <SmProblem text={failed} onretry={load} />
  {:else}
    <label class="label" for="sm-title">Title</label>
    <div class="count-wrap">
      <!-- v1.07 T4: Enter saves; in the search Enter takes the first hit and Escape closes it. -->
      <input
        id="sm-title"
        class="field"
        maxlength={TITLE_MAX}
        bind:value={title}
        disabled={!loaded}
        onkeydown={(e) => enterKey(e) && canSave && save()}
      />
      <span class="count" class:near={title.length > TITLE_MAX - 15}>{title.length}/{TITLE_MAX}</span>
    </div>

    <span class="label">Category</span>
    <div class="line current">
      <span class="game">{game.name || 'None'}</span>
      {#if game.id}
        <Button small variant="link" onclick={() => (game = { id: '', name: '' })}>Clear</Button>
      {/if}
    </div>
    <input
      class="field"
      placeholder="Search categories"
      bind:value={query}
      disabled={!loaded}
      onkeydown={(e) => {
        if (enterKey(e) && hits.length) pick(hits[0]);
        else if (e.key === 'Escape' && query) {
          e.stopPropagation();
          query = '';
        }
      }}
    />
    {#if hits.length}
      <ul class="hits">
        {#each hits as h (h.id)}
          <li>
            <button onclick={() => pick(h)}>
              {#if h.boxArtUrl}<img src={art(h.boxArtUrl)} alt="" width="26" height="35" loading="lazy" />{/if}
              <span>{h.name}</span>
            </button>
          </li>
        {/each}
      </ul>
    {/if}

    <button class="fold" aria-expanded={more} onclick={toggleMore} disabled={!loaded}>
      <Icon name={more ? 'chevronUp' : 'chevronDown'} size={12} />
      More
    </button>
    {#if more}
      <span class="label">Tags</span>
      <div class="chips">
        {#each tags as t (t)}
          <span class="chip">
            {t}
            <button class="rm" aria-label="Remove {t}" onclick={() => (tags = tags.filter((x) => x !== t))}><Icon name="x" size={11} /></button>
          </span>
        {/each}
      </div>
      <input
        class="field"
        placeholder={tags.length >= MAX_TAGS ? 'Ten tags at most' : 'Add a tag'}
        maxlength={TAG_MAX + 1}
        bind:value={tagText}
        disabled={tags.length >= MAX_TAGS}
        onkeydown={(e) => {
          if (enterKey(e) || e.key === ',') {
            e.preventDefault();
            takeTag();
          }
        }}
        onblur={takeTag}
      />

      <span class="label">Language</span>
      <Select label="Stream language" width="100%" value={language} options={LANGUAGES} onchange={(v) => (language = v)} />

      <span class="label">Content labels</span>
      {#if extras}
        <div class="checks">
          {#each LABELS as l (l.id)}
            <Checkbox
              label={l.label}
              checked={labels.includes(l.id)}
              onchange={(on) => (labels = on ? [...labels, l.id] : labels.filter((x) => x !== l.id))}
            />
          {/each}
          <Checkbox label={READ_ONLY_LABEL.label} checked={extras.contentClassificationLabels.includes(READ_ONLY_LABEL.id)} disabled onchange={() => {}} />
        </div>
        <p class="note">Mature-rated follows the category.</p>
        <div class="line">
          <Toggle label="Branded content" checked={branded} onchange={(v) => (branded = v)} />
          <span>Branded content</span>
        </div>
      {:else if extras === null}
        <!-- V111-47 Labels and branded content go over Helix and its broadcast scope. -->
        <NeedsSignIn kind="helix" account={who} text="Labels and branded content need it." />
      {:else}
        <p class="note">Reading…</p>
      {/if}
    {/if}

    <div class="line">
      <Button small variant="primary" disabled={!canSave} onclick={save}>Save</Button>
      {#if changed}<Button small variant="link" onclick={load}>Undo</Button>{/if}
    </div>
  {/if}
</Card>

<style>
  .count-wrap {
    position: relative;
    display: flex;
  }
  .count-wrap .field {
    flex: 1;
    padding-right: 56px;
  }
  .count {
    position: absolute;
    right: 8px;
    top: 50%;
    transform: translateY(-50%);
    font-size: 0.72rem;
    color: var(--dim);
    font-variant-numeric: tabular-nums;
  }
  .count.near {
    color: var(--yellow);
  }
  .current {
    font-size: 0.85rem;
  }
  .game {
    font-weight: 600;
  }
  .fold {
    display: inline-flex;
    align-items: center;
    align-self: flex-start;
    gap: 4px;
    padding: 2px 0;
    border: 0;
    background: none;
    color: var(--muted);
    font-size: 0.8rem;
    cursor: pointer;
  }
  .fold:hover:not(:disabled) {
    color: var(--text);
  }
  .chips {
    display: flex;
    flex-wrap: wrap;
    gap: 4px;
  }
  .chip {
    display: inline-flex;
    align-items: center;
    gap: 3px;
    height: 20px;
    padding: 0 3px 0 7px;
    border: 1px solid var(--border-strong);
    border-radius: var(--r-compact);
    background: var(--elevated);
    font-size: 0.72rem;
    white-space: nowrap;
  }
  .rm {
    display: inline-flex;
    padding: 1px;
    border: 0;
    border-radius: var(--r-control);
    background: transparent;
    color: var(--dim);
    cursor: pointer;
  }
  .rm:hover {
    color: var(--text);
  }
  .checks {
    display: flex;
    flex-direction: column;
    gap: 4px;
  }
  .hits {
    margin: 0;
    padding: 0;
    list-style: none;
    max-height: 180px;
    overflow: auto;
    border: 1px solid var(--border);
    border-radius: var(--r-surface);
  }
  .hits button {
    display: flex;
    align-items: center;
    gap: 8px;
    width: 100%;
    padding: 4px 8px;
    background: none;
    border: 0;
    text-align: left;
    cursor: pointer;
  }
  .hits button:hover {
    background: var(--row-hover);
  }
  .hits img {
    border-radius: var(--r-inner);
    flex-shrink: 0;
  }
</style>
