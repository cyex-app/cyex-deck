<script lang="ts" module>
  import { ICONS, type IconName } from './icons';

  // V115-H2 Each icon's shapes are parsed once for the whole app and cloned after, not parsed
  // again for every icon by {@html}.
  const parsed = new Map<IconName, DocumentFragment>();

  function shapes(name: IconName): Node {
    let f = parsed.get(name);
    if (!f) {
      const box = document.createElementNS('http://www.w3.org/2000/svg', 'svg');
      // A stored name that no longer exists draws nothing, as {@html undefined} did.
      box.innerHTML = (ICONS as Partial<Record<string, string>>)[name] ?? '';
      f = document.createDocumentFragment();
      f.append(...box.childNodes);
      parsed.set(name, f);
    }
    return f.cloneNode(true);
  }

  function paint(node: SVGSVGElement, name: IconName) {
    node.replaceChildren(shapes(name));
    return { update: (next: IconName) => node.replaceChildren(shapes(next)) };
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
  use:paint={name}
></svg>

<style>
  svg {
    flex: none;
    display: block;
  }
</style>
