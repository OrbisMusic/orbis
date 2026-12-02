//! Process-group kill for `exec` children (libc syscall, hence `unsafe`).
#![allow(unsafe_code)]

/// Kills the child's whole process group on drop unless disarmed (`.0 = None`) after a normal exit.
pub(super) struct ProcessGroupKill(pub(super) Option<u32>);

impl Drop for ProcessGroupKill {
    fn drop(&mut self) {
        #[cfg(unix)]
        if let Some(pgid) = self.0.and_then(|p| libc::pid_t::try_from(p).ok()) {
            // SAFETY: plain syscall. Armed only while the leader is unreaped or group members still run,
            // so the pgid cannot have been recycled.
            unsafe { libc::killpg(pgid, libc::SIGKILL) };
        }
    }
}
