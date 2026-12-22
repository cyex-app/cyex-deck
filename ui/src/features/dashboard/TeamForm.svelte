<!-- V116-T6/T7 A team's fields: the display name and the about text, plus the link name for a new team.
     Text only; the app has no picture upload anywhere yet, so logo and banner stay as Twitch has them. -->
<script lang="ts">
  import Button from '../../components/Button.svelte';
  import { focusIn, onEscape } from '../streammanager/onEscape';
  import { ABOUT_MAX, cleanName, DISPLAY_MAX, formProblem, NAME_MAX } from './teams';

  interface Props {
    /** A new team asks for its link name too. */
    fresh?: boolean;
    displayName?: string;
    about?: string;
    busy: boolean;
    onsave: (f: { name: string; displayName: string; about: string }) => void;
    oncancel?: () => void;
  }

  let { fresh = false, displayName = '', about = '', busy, onsave, oncancel }: Props = $props();

  // A form starts from what it was given and then keeps the typing.
  // svelte-ignore state_referenced_locally
  let f = $state({ name: '', displayName, about });
  // svelte-ignore state_referenced_locally
  const start = { displayName, about };
  let seen = $state(false);

  const wrong = $derived(formProblem(f.displayName, f.about, fresh ? f.name : undefined));
  const changed = $derived(fresh || f.displayName !== start.displayName || f.about !== start.about);

  function submit() {
    seen = true;
    if (wrong || busy) return;
    onsave({ name: f.name.trim(), displayName: f.displayName.trim(), about: f.about.trim() });
  }
</script>

<form
  class="form"
  use:onEscape={() => oncancel?.()}
  onsubmit={(ev) => {
    ev.preventDefault();
    submit();
  }}
>
  {#if fresh}
    <label class="lab">
      <span>Link name</span>
      <input
        class="field"
        placeholder="my_team"
        maxlength={NAME_MAX}
        spellcheck="false"
        autocomplete="off"
        value={f.name}
        oninput={(e) => {
          f.name = cleanName(e.currentTarget.value);
          e.currentTarget.value = f.name;
        }}
      />
      <small>It can’t change later.</small>
    </label>
  {/if}
  <label class="lab">
    <span>Name</span>
    {#if fresh}
      <input class="field" dir="auto" maxlength={DISPLAY_MAX} bind:value={f.displayName} onblur={() => (seen = true)} />
    {:else}
      <input class="field" dir="auto" maxlength={DISPLAY_MAX} bind:value={f.displayName} onblur={() => (seen = true)} use:focusIn />
    {/if}
  </label>
  <label class="lab">
    <span>About</span>
    <textarea class="field area" dir="auto" rows="3" maxlength={ABOUT_MAX} bind:value={f.about}></textarea>
  </label>
  {#if seen && wrong}<p class="bad">{wrong}</p>{/if}
  <div class="line">
    <Button small variant="primary" type="submit" disabled={busy || !changed || (seen && wrong !== null)}>{fresh ? 'Make team' : 'Save'}</Button>
    {#if oncancel}<Button small variant="ghost" onclick={oncancel}>Cancel</Button>{/if}
  </div>
</form>

<style>
  .form {
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding: 10px;
    background: var(--bg);
    border: 1px solid var(--border);
    border-radius: var(--r-surface);
  }
  .form :global(.field) {
    background: var(--surface);
  }
  .lab {
    display: flex;
    flex-direction: column;
    gap: 3px;
    font-size: 0.78rem;
    color: var(--muted);
  }
  .lab span {
    font-weight: 600;
  }
  small {
    color: var(--dim);
    font-size: 0.72rem;
  }
  .area {
    height: auto;
    padding: 6px 10px;
    resize: vertical;
    font: inherit;
    font-size: 0.85rem;
  }
  .line {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px;
  }
  .bad {
    margin: 0;
    color: var(--red);
    font-size: 0.78rem;
  }
</style>
