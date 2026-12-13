// One shared 1 s clock (1.21 live uptime), and a 1 min one. An interval runs only while an effect or
// template reads it, and stops when the last reader is gone.
import { createSubscriber } from 'svelte/reactivity';

import { everyShown } from './awake';

// V107-H1 Not while the window is hidden: once when it shows.
const subscribe = createSubscriber((update) => everyShown(update, 1000));

/** Date.now(), re-read every second by whatever reactive scope calls it. */
export function nowSecond(): number {
  subscribe();
  return Date.now();
}

const subscribeMinute = createSubscriber((update) => everyShown(update, 60_000));

/** V115-H3 Date.now(), re-read every minute: list cards' uptime, "Live yesterday" and preview
 *  pictures, which used to follow the minute refresh handing them new objects. */
export function nowMinute(): number {
  subscribeMinute();
  return Date.now();
}
