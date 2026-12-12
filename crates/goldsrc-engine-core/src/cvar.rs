//! Dual-layer `CvarRegistry` sandbox using `statefs-core` rejecting `ServerStuffText` slowhacks.

use std::borrow::Cow;
use std::collections::HashMap;

use goldsrc_engine_api::CommandOrigin;
use statefs_core::{MemStore, Path as StatePath, Store, Value};
use thiserror::Error;

/// Cvar access and replication policy flags.
#[allow(clippy::struct_excessive_bools)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct CvarFlags {
    /// Persisted to `config.cfg`.
    pub archive: bool,
    /// Replicated from server to clients (e.g. `sv_gravity`, `sv_accelerate`).
    pub server_replicated: bool,
    /// Protected client/user setting: `ServerStuffText` cannot mutate it.
    pub protected_user: bool,
    /// Requires `sv_cheats 1` to modify.
    pub cheat: bool,
}

/// Errors returned by [`CvarRegistry`].
#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum CvarError {
    #[error("cvar '{0}' is not registered")]
    NotRegistered(String),
    #[error("slowhack blocked: ServerStuffText cannot modify protected cvar '{0}'")]
    SlowhackBlocked(String),
    #[error("invalid cvar path '{0}'")]
    InvalidPath(String),
    #[error("statefs store error: {0}")]
    Store(String),
}

/// Normalizes a cvar or virtual config path using `Cow<'_, str>` with zero allocation when clean.
#[must_use]
pub fn clean_path_cow(raw: &str) -> Cow<'_, str> {
    let trimmed = raw.trim();
    let needs_clean = trimmed.contains('\\')
        || trimmed.contains("//")
        || trimmed.starts_with('/')
        || trimmed.ends_with('/')
        || trimmed.bytes().any(|b| b.is_ascii_uppercase());

    if !needs_clean {
        return Cow::Borrowed(trimmed);
    }

    let normalized = trimmed
        .replace('\\', "/")
        .trim_matches('/')
        .to_ascii_lowercase();
    let mut collapsed = String::with_capacity(normalized.len());
    let mut prev_slash = false;
    for ch in normalized.chars() {
        if ch == '/' {
            if !prev_slash {
                collapsed.push(ch);
            }
            prev_slash = true;
        } else {
            collapsed.push(ch);
            prev_slash = false;
        }
    }
    Cow::Owned(collapsed)
}

/// Dual-layer cvar sandbox (`local_store` + `server_override_store`) backed by `statefs-core`.
#[derive(Debug, Default)]
pub struct CvarRegistry {
    local_store: MemStore,
    server_override_store: MemStore,
    flags: HashMap<String, CvarFlags>,
}

impl CvarRegistry {
    /// Creates an empty dual-layer cvar registry.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    fn to_state_path(name: &str) -> Result<(String, StatePath), CvarError> {
        let cleaned = clean_path_cow(name);
        if cleaned.is_empty() || cleaned.contains("..") || cleaned.contains('\0') {
            return Err(CvarError::InvalidPath(name.to_string()));
        }
        let path_str = format!("/cvar/{cleaned}");
        Ok((cleaned.into_owned(), StatePath::parse(&path_str)))
    }

    /// Registers a cvar with its default value and policy flags.
    pub fn register(
        &mut self,
        name: &str,
        default_value: Value,
        flags: CvarFlags,
    ) -> Result<(), CvarError> {
        let (key, path) = Self::to_state_path(name)?;
        self.flags.insert(key, flags);
        self.local_store
            .insert(&path, default_value)
            .map(|_| ())
            .map_err(|e| CvarError::Store(e.to_string()))
    }

    /// Sets a cvar value while enforcing `CommandOrigin` slowhack protection.
    pub fn set(
        &mut self,
        name: &str,
        value: Value,
        origin: CommandOrigin,
    ) -> Result<(), CvarError> {
        let (key, path) = Self::to_state_path(name)?;
        let Some(&flags) = self.flags.get(&key) else {
            return Err(CvarError::NotRegistered(key));
        };

        if origin == CommandOrigin::ServerStuffText {
            if flags.protected_user || !flags.server_replicated {
                tracing::warn!(cvar = %key, "blocked ServerStuffText slowhack cvar mutation");
                return Err(CvarError::SlowhackBlocked(key));
            }
            return self
                .server_override_store
                .insert(&path, value)
                .map(|_| ())
                .map_err(|e| CvarError::Store(e.to_string()));
        }

        self.local_store
            .insert(&path, value)
            .map(|_| ())
            .map_err(|e| CvarError::Store(e.to_string()))
    }

    /// Clears all transient server-replicated overrides (e.g. on disconnect).
    pub fn clear_server_overrides(&mut self) {
        self.server_override_store = MemStore::new();
    }

    /// Reads the effective cvar value (server override if replicated, otherwise local store).
    #[must_use]
    pub fn get(&self, name: &str) -> Option<&Value> {
        let (key, path) = Self::to_state_path(name).ok()?;
        let flags = self.flags.get(&key)?;
        if flags.server_replicated
            && let Some(node) = self.server_override_store.get(&path)
        {
            return Some(&node.value);
        }
        self.local_store.get(&path).map(|node| &node.value)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_clean_path_cow_zero_alloc_when_clean() {
        let clean = clean_path_cow("sv_gravity");
        assert!(matches!(clean, Cow::Borrowed("sv_gravity")));

        let dirty = clean_path_cow(" /CL_CMD//Rate\\ ");
        assert_eq!(dirty.as_ref(), "cl_cmd/rate");
    }

    #[test]
    fn test_cvar_sandbox_blocks_server_stufftext_slowhack() {
        let mut reg = CvarRegistry::new();
        reg.register(
            "sensitivity",
            Value::Float(2.5),
            CvarFlags {
                archive: true,
                protected_user: true,
                ..Default::default()
            },
        )
        .unwrap();
        reg.register(
            "sv_gravity",
            Value::Float(800.0),
            CvarFlags {
                server_replicated: true,
                ..Default::default()
            },
        )
        .unwrap();

        // ServerStuffText must NOT overwrite protected user cvars
        let err = reg
            .set(
                "sensitivity",
                Value::Float(99.0),
                CommandOrigin::ServerStuffText,
            )
            .unwrap_err();
        assert_eq!(err, CvarError::SlowhackBlocked("sensitivity".to_string()));
        assert_eq!(reg.get("sensitivity"), Some(&Value::Float(2.5)));

        // ServerStuffText CAN set server-replicated cvars in the override layer
        reg.set(
            "sv_gravity",
            Value::Float(400.0),
            CommandOrigin::ServerStuffText,
        )
        .unwrap();
        assert_eq!(reg.get("sv_gravity"), Some(&Value::Float(400.0)));

        // Disconnect clears server overrides cleanly without touching local defaults
        reg.clear_server_overrides();
        assert_eq!(reg.get("sv_gravity"), Some(&Value::Float(800.0)));
    }
}
