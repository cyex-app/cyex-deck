<script lang="ts">
  import type { CaptionsUI } from './captions.svelte';
  import { caveat, t, language } from './captionText';

  let {cc, pick, recent}: {cc:CaptionsUI; pick:(code:string)=>void; recent:string[]} = $props();
  let find=$state('');
  const choices=$derived(cc.caps.languages.filter(tag=>language(tag).toLowerCase().includes(find.toLowerCase())));
</script>

<input class="field" type="search" aria-label={t.search} placeholder={t.search} bind:value={find} />
<button aria-pressed={cc.look.spoken==='auto'} onclick={()=>pick('auto')}>
  {t.auto}
  {#if cc.status.state==='listening' && cc.status.spoken} · {language(cc.status.spoken)}{/if}
</button>
{#if recent.length && !find}
  <div class="label">{t.recent}</div>
  {#each recent.filter(tag=>choices.includes(tag)) as tag}
    <button aria-pressed={cc.look.spoken===tag} onclick={()=>pick(tag)}>{language(tag)}</button>
  {/each}
{/if}
<div class="label">{t.languages}</div>
{#each choices as tag}
  <button aria-pressed={cc.look.spoken===tag} onclick={()=>pick(tag)}>{language(tag)}</button>
  {#if caveat(tag)}<div class="label">{caveat(tag)}</div>{/if}
{/each}
