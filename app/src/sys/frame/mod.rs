//! V103-14, V106-01 Our subclass on the main window and pop-outs: a maximized window in
//! fullscreen fills the whole screen, and the zoom's smallest size (`appearance.zoom`) is
//! answered here instead of through tao's `set_min_inner_size`, which re-applies the inner
//! size and restores a maximized window. The minimum lives in the subclass's own data, in
//! hundredths of a logical px, so it follows the window to a monitor with another scale.

/// Logical px in hundredths: a minimum survives the trip through the subclass data and back
/// to physical px exactly.
pub type Centi = (u32, u32);

/// Logical px to hundredths, rounded up.
pub fn centi((w, h): (f64, f64)) -> Centi {
    let c = |v: f64| (v * 100.0).ceil() as u32;
    (c(w), c(h))
}

/// The minimum in physical px at `dpi` (96 = 100 %), rounded up.
pub fn min_track((w, h): Centi, dpi: u32) -> (u32, u32) {
    let px = |v: u32| u32::try_from((u64::from(v) * u64::from(dpi)).div_ceil(9600)).unwrap_or(u32::MAX);
    (px(w), px(h))
}

/// Physical px at `dpi` back to hundredths, rounded down, so `min_track` at the same dpi
/// gives `physical` again and never more.
pub fn from_physical((w, h): (u32, u32), dpi: u32) -> Centi {
    let c = |v: u32| {
        let c = (u64::from(v) * 9600).checked_div(u64::from(dpi)).unwrap_or(0);
        u32::try_from(c).unwrap_or(u32::MAX)
    };
    (c(w), c(h))
}

/// The smallest whole window for a `client` minimum (physical px): the client minimum plus
/// what the window has around its client area now (`window` − `client` size, never less
/// than 0), so the client area itself stops at the minimum.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn outer_min((w, h): (u32, u32), window: (i32, i32), client: (i32, i32)) -> (i32, i32) {
    let side = |min: u32, outer: i32, inner: i32| {
        i32::try_from(min)
            .unwrap_or(i32::MAX)
            .saturating_add(outer.saturating_sub(inner).max(0))
    };
    (side(w, window.0, client.0), side(h, window.1, client.1))
}

/// The subclass data: width in the high 32 bits, height in the low. 0 is no minimum.
#[cfg_attr(not(windows), allow(dead_code))]
fn pack((w, h): Centi) -> usize {
    usize::try_from((u64::from(w) << 32) | u64::from(h)).unwrap_or(0)
}

#[cfg_attr(not(windows), allow(dead_code))]
fn unpack(data: usize) -> Centi {
    let v = data as u64;
    ((v >> 32) as u32, v as u32)
}

type SessionEnd = Box<dyn Fn(bool) + Send + Sync>;

/// V108-N21 Runs when Windows ends the session (true) or calls the end off (false).
static SESSION_END: std::sync::OnceLock<SessionEnd> = std::sync::OnceLock::new();

/// V108-N21 Shut down, restart or log off may end the app without `RunEvent::Exit`; `f` runs
/// on the main thread from any subclassed window, so it may run more than once. Set once.
pub fn on_session_end(f: impl Fn(bool) + Send + Sync + 'static) {
    let _ = SESSION_END.set(Box::new(f));
}

/// L18 Linux: logind's `PrepareForShutdown` (the thread in `paint`) lands here, on that
/// thread, not the main one; the callback only has to be thread safe (it is `Send + Sync`).
#[cfg(not(windows))]
pub fn session_ending(ending: bool) {
    if let Some(f) = SESSION_END.get() {
        f(ending);
    }
}

#[cfg_attr(windows, path = "windows.rs")]
#[cfg_attr(not(windows), path = "linux.rs")]
mod imp;

pub use imp::{attach, set_min, state};
#[cfg(not(windows))]
pub use imp::unmap_if_away;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn minimum_in_physical_px_rounds_up() {
        assert_eq!(min_track(centi((720.0, 420.0)), 96), (720, 420));
        assert_eq!(min_track(centi((720.0, 420.0)), 144), (1080, 630));
        assert_eq!(min_track(centi((720.5, 420.2)), 96), (721, 421));
        assert_eq!(min_track((0, 0), 144), (0, 0));
        assert_eq!(min_track(centi((720.0, 420.0)), 0), (0, 0));
    }

    #[test]
    fn physical_round_trip_never_grows() {
        for dpi in [96, 120, 144, 168, 192] {
            for px in [0, 1, 719, 1080, 1366, 2160, 3840] {
                let back = min_track(from_physical((px, px), dpi), dpi);
                assert_eq!(back, (px, px), "{px} px at {dpi} dpi");
            }
        }
        assert_eq!(from_physical((1080, 630), 0), (0, 0));
    }

    #[test]
    fn whole_window_minimum_adds_the_frame() {
        // 150 %: 11 px of invisible resize border each side, 1 px top and bottom.
        assert_eq!(outer_min((1080, 630), (2422, 1513), (2400, 1500)), (1102, 643));
        // Maximized in fullscreen, or minimized: no frame.
        assert_eq!(outer_min((1080, 630), (3840, 2160), (3840, 2160)), (1080, 630));
        // A client wider than its window (never expected) adds nothing.
        assert_eq!(outer_min((720, 420), (700, 400), (720, 420)), (720, 420));
        assert_eq!(outer_min((u32::MAX, 0), (10, 10), (0, 0)), (i32::MAX, 10));
    }

    #[test]
    fn data_packs_both_sides() {
        for c in [(0, 0), (72_000, 42_000), (u32::MAX, 1), (1, u32::MAX)] {
            assert_eq!(unpack(pack(c)), c);
        }
        assert_eq!(pack((0, 0)), 0);
    }
}
