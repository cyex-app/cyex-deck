import { invoke } from '@tauri-apps/api/core';

import type { DebugStatus } from './bindings/DebugStatus';

/** V116-42 Debug report (Settings › About). */
export const debugIpc = {
  /** One event in the recording; dropped by the app while recording is off. */
  record: (kind: string, data: Record<string, unknown>) => invoke<void>('debug_record', { kind, data }),
  status: () => invoke<DebugStatus>('debug_status'),
  /** Writes the report to Downloads and shows it in its folder; its path. */
  saveReport: () => invoke<string>('debug_save_report'),
};
