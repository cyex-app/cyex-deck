//! V119-09 Fewer glibc arenas on Linux. Each busy thread gets a pool of its own (up to 8 per
//! core), and what a stream's threads free stays in theirs: every stream opened or loaded again
//! left the web process bigger. Four pools share it. A choice of the user's stays.

const VAR: &str = "MALLOC_ARENA_MAX";
const MOST: &str = "4";

/// Whether the user chose a number, by either of glibc's variables.
#[cfg(any(target_os = "linux", test))]
fn chosen(var: Option<&str>, tunables: Option<&str>) -> bool {
    var.is_some() || tunables.is_some_and(|t| t.split(':').any(|e| e.starts_with("glibc.malloc.arena_max=")))
}

/// For the web processes, which read it when they start, and for this one. Before any thread.
#[cfg(target_os = "linux")]
pub fn limit() {
    let get = |k| std::env::var_os(k).map(|v| v.to_string_lossy().into_owned());
    if chosen(get(VAR).as_deref(), get("GLIBC_TUNABLES").as_deref()) {
        return;
    }
    // SAFETY: called at the top of main, before any other thread exists.
    unsafe { std::env::set_var(VAR, MOST) };
    #[cfg(target_env = "gnu")]
    // SAFETY: only sets a number of the allocator's.
    unsafe {
        libc::mallopt(libc::M_ARENA_MAX, 4);
    }
}

#[cfg(not(target_os = "linux"))]
pub fn limit() {}

/// The caption process keeps glibc's own number: its threads compute side by side.
pub fn leave_alone(cmd: &mut std::process::Command) {
    if cfg!(target_os = "linux") && std::env::var(VAR).is_ok_and(|v| v == MOST) {
        cmd.env_remove(VAR);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn v119_09_the_users_own_number_stays() {
        assert!(!chosen(None, None));
        assert!(!chosen(None, Some("glibc.malloc.check=3")));
        assert!(chosen(Some("16"), None));
        assert!(chosen(None, Some("glibc.malloc.check=3:glibc.malloc.arena_max=2")));
    }
}
