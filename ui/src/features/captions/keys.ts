export function step(key: string, shift: boolean) {
  const distance = shift ? 10 : 2;
  const dx = key === 'ArrowLeft' ? -distance : key === 'ArrowRight' ? distance : 0;
  const dy = key === 'ArrowUp' ? -distance : key === 'ArrowDown' ? distance : 0;
  const size = key === '+' || key === '=' ? .1 : key === '-' ? -.1 : 0;
  return dx || dy || size ? { dx, dy, size } : null;
}
