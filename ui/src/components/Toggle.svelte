<script lang="ts">
  interface Props {
    checked: boolean;
    label: string;
    disabled?: boolean;
    /** `neutral`: "on" is grey, not the accent, for long lists of switches. */
    variant?: 'accent' | 'neutral';
    onchange: (checked: boolean) => void;
  }

  let { checked, label, disabled = false, variant = 'accent', onchange }: Props = $props();
</script>

<button
  class="toggle"
  class:on={checked}
  class:neutral={variant === 'neutral'}
  role="switch"
  aria-checked={checked}
  aria-label={label}
  {disabled}
  onclick={() => onchange(!checked)}
>
  <span class="knob"></span>
</button>

<style>
  .toggle {
    position: relative;
    width: 36px;
    height: 20px;
    flex: none;
    padding: 0;
    background: var(--border-strong);
    border: 0;
    border-radius: var(--r-pill);
    transition: background var(--fast);
  }
  /* Light mode: the off track must read against white. */
  :global(.theme-light) .toggle:not(.on) {
    background: var(--dim);
  }
  /* A ring in the text colour, so the track shows on any background, custom ones and a dark
     accent too. */
  .toggle {
    box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--text) 40%, transparent);
  }
  .toggle.on {
    background: var(--accent);
  }
  /* b-6 An "on" mark left of the knob, in the ink drawn on the accent: on reads as on even
     when the accent is as dark or as grey as the off track. */
  .toggle.on::before {
    content: '';
    position: absolute;
    top: 6px;
    left: 9px;
    width: 2px;
    height: 8px;
    border-radius: var(--r-hair);
    background: var(--accent-ink);
  }
  .toggle.neutral.on::before {
    background: var(--bg);
  }
  .toggle.neutral.on {
    background: var(--muted);
  }
  .knob {
    position: absolute;
    top: 3px;
    left: 3px;
    width: 14px;
    height: 14px;
    border-radius: 50%;
    background: var(--on-solid);
    transition: transform var(--fast) var(--ease);
  }
  .on .knob {
    transform: translateX(16px);
    background: var(--accent-ink);
  }
  .neutral.on .knob {
    background: var(--bg);
  }
  .toggle:disabled {
    opacity: 0.5;
  }
  /* V110-F91 Press feedback on the track, at once. */
  .toggle:active:not(:disabled) {
    opacity: 0.6;
    transition: none;
  }
  /* F9 More contrast asked for: a solid ring in the text colour. */
  @media (prefers-contrast: more) {
    .toggle {
      box-shadow: inset 0 0 0 2px var(--text);
    }
  }
  /* Forced colours: a ring replaces the shadow; on = Highlight track with HighlightText knob. */
  @media (forced-colors: active) {
    .toggle {
      background: Canvas;
      box-shadow: none;
      outline: 1px solid ButtonText;
      outline-offset: -1px;
    }
    .toggle.on,
    .toggle.neutral.on {
      background: Highlight;
      outline-color: Highlight;
    }
    .knob {
      background: ButtonText;
    }
    .on .knob,
    .neutral.on .knob {
      background: HighlightText;
    }
    .toggle.on::before,
    .toggle.neutral.on::before {
      background: HighlightText;
    }
    .toggle:disabled {
      opacity: 1;
      outline-color: GrayText;
    }
  }
</style>
