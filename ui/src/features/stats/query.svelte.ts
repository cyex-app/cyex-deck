// V115-ST5 One read for a page: runs again when what `run` reads before its first await changes
// (range, page, stats:changed). Only the newest answer lands; the old data stays meanwhile, so
// nothing jumps while a new range loads.

import { errorText } from '../../lib/errors';
import { latest } from '../../lib/latest';

export interface Query<T> {
  readonly data: T | null;
  readonly error: string | null;
  /** No answer yet for the current ask. */
  readonly loading: boolean;
}

export function query<T>(run: () => Promise<T>): Query<T> {
  let data = $state.raw<T | null>(null);
  let error = $state<string | null>(null);
  let loading = $state(true);
  const seq = latest();

  $effect(() => {
    const live = seq.begin();
    loading = true;
    run().then(
      (d) => {
        if (!live()) return;
        data = d;
        error = null;
        loading = false;
      },
      (e) => {
        if (!live()) return;
        error = errorText(e, 'read the stats');
        loading = false;
      },
    );
    return () => seq.cancel();
  });

  return {
    get data() {
      return data;
    },
    get error() {
      return error;
    },
    get loading() {
      return loading;
    },
  };
}
