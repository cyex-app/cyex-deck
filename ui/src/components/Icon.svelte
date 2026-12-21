<script lang="ts" module>
  import { corners } from '../design/corners.svelte';
  import { roundIcon } from '../design/roundIcon';
  import { ICONS, type IconName } from './icons';

  // V115-H2 Each icon's shapes are parsed once for the whole app and cloned after, not parsed
  // again for every icon by {@html}.
  const parsed = new Map<string, DocumentFragment>();

  type Shape = { name: IconName; rounded: boolean };

  function shapes({ name, rounded }: Shape): Node {
    const key = rounded ? 'rounded:' + name : name;
    let f = parsed.get(key);
    if (!f) {
      const box = document.createElementNS('http://www.w3.org/2000/svg', 'svg');
      // A stored name that no longer exists draws nothing, as {@html undefined} did.
      box.innerHTML = roundIcon(name, (ICONS as Partial<Record<string, string>>)[name] ?? '', rounded);
      f = document.createDocumentFragment();
      f.append(...box.childNodes);
      parsed.set(key, f);
    }
    return f.cloneNode(true);
  }

  function paint(node: SVGSVGElement, name: Shape) {
    node.replaceChildren(shapes(name));
    return { update: (next: Shape) => node.replaceChildren(shapes(next)) };
  }
</script>

<script lang="ts">
  interface Props {
    name: IconName;
    size?: number;
  }

  let { name, size = 16 }: Props = $props();
</script>

<svg
  viewBox="0 0 24 24"
  width={size}
  height={size}
  fill="none"
  stroke="currentColor"
  stroke-width="1.8"
  stroke-linecap="round"
  stroke-linejoin="round"
  aria-hidden="true"
  use:paint={{ name, rounded: corners.rounded }}
></svg>

<style>
  svg {
    flex: none;
    display: block;
  }
</style>
