// V110-B10 Theatre's taskbar room: at the window's bottom edge the window gives up 1 px so the
// taskbar shows over it (V110-N10) (`window_taskbar_room`), and covers the screen again after the
// pointer stays clear of the bottom. One instance per window.

import { platform } from '../../lib/platform';
import { windowFullscreen } from './windowFullscreen';
import { windowsIpc } from '../../ipc/windows';
import { backIn, OFF, pointerChanged, type Room, roomStep } from './theatreTaskbar';

export class TheatreTaskbar {
  private room: Room = OFF;
  private fromBottom: number | null = null;
  private timer = 0;

  private step(): void {
    clearTimeout(this.timer);
    const now = performance.now();
    const next = roomStep(this.room, this.fromBottom, now);
    if (next.on !== this.room.on) void windowsIpc.taskbarRoom(next.on).catch(() => {});
    this.room = next;
    const wait = backIn(next, now);
    if (wait !== null) this.timer = window.setTimeout(() => this.step(), wait);
  }

  /** Starts listening; the returned function stops and gives the screen back. */
  start(): () => void {
    // L4 No taskbar to leave room for (Wayland has no window placement): plain fullscreen.
    if (!platform.taskbarRoom) return () => {};
    const move = (e: PointerEvent) => {
      const from = window.innerHeight - e.clientY;
      // A2-7 Nothing to do when the pointer is in the same band and no timer waits.
      if (!pointerChanged(this.fromBottom, from)) return;
      this.fromBottom = from;
      this.step();
    };
    const leave = () => {
      this.fromBottom = null;
      this.step();
    };
    window.addEventListener('pointermove', move, true);
    document.documentElement.addEventListener('pointerleave', leave);
    return () => {
      window.removeEventListener('pointermove', move, true);
      document.documentElement.removeEventListener('pointerleave', leave);
      clearTimeout(this.timer);
      // A2-5 Through the fullscreen queue, so it can't land after the window has left fullscreen.
      if (this.room.on) windowFullscreen.taskbarRoomOff();
      this.room = OFF;
      this.fromBottom = null;
    };
  }
}
