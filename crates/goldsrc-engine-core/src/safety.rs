//! Process self-defense guard helper backed by `proc-safety`.

use proc_safety::{ProcessSafety, SafetyError};
use thiserror::Error;

/// Errors returned by [`init_process_safety`].
#[derive(Debug, Error)]
pub enum SafetyGuardError {
    #[error("process safety initialization failed: {0}")]
    Policy(#[from] SafetyError),
}

/// Applies OS-level process self-defense policies via `proc-safety`.
pub fn init_process_safety(best_effort: bool) -> Result<(), SafetyGuardError> {
    let builder = ProcessSafety::builder().best_effort(best_effort);

    #[cfg(windows)]
    let builder = builder.strict_handle_checks();

    #[cfg(unix)]
    let builder = builder.disable_core_dumps();

    builder.commit()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_process_safety_guard_commits() {
        assert!(init_process_safety(true).is_ok());
    }
}
