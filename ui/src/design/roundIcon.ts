// Only the rectangular parts of the 24-unit icon grid change. Keep path geometry intact.
const radii: Record<string, number> = { '1': 2, '1.5': 2.5, '2': 3 };
const overrides: Readonly<Record<string, string>> = {};

export function roundIcon(name: string, svg: string, rounded: boolean, custom = overrides): string {
  if (!rounded) return svg;
  if (Object.hasOwn(custom, name)) return custom[name];
  return svg.replace(/<rect\b[^>]*>/g, (rect) => {
    const width = Number(rect.match(/\bwidth="([\d.]+)"/)?.[1]);
    const height = Number(rect.match(/\bheight="([\d.]+)"/)?.[1]);
    const cap = Math.min(width, height) * 3 / 10;
    if (!cap) return rect;
    return rect.replace(/\b(rx|ry)="([\d.]+)"/g, (attr, axis: string, value: string) =>
      radii[value] ? axis + '="' + Math.min(cap, radii[value]) + '"' : attr);
  });
}
