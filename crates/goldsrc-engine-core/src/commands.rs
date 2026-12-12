//! Hierarchical console command router built on `modtree-core`.

use goldsrc_engine_api::CommandOrigin;
use modtree_core::{CommandNode, ModuleNode, TreeNode, dispatch};
use thiserror::Error;

/// Console command execution context passed through `modtree-core` U-cycle.
#[derive(Debug, Clone)]
pub struct CommandExecContext {
    pub origin: CommandOrigin,
    pub last_executed: Option<String>,
}

/// Errors returned by [`CommandRouter`].
#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum CommandError {
    #[error("slowhack blocked: ServerStuffText cannot execute command '{0}'")]
    SlowhackBlocked(String),
    #[error("command routing failed: {0}")]
    Routing(String),
    #[error("empty command")]
    EmptyCommand,
}

/// Commands that `SVC_STUFFTEXT` is strictly forbidden from executing.
const BLOCKED_STUFFTEXT_COMMANDS: &[&str] = &[
    "bind",
    "unbind",
    "unbindall",
    "alias",
    "exec",
    "motd_write",
    "writecfg",
    "connect",
    "retry",
    "quit",
    "exit",
    "kill",
    "fps_max",
    "rate",
];

/// Hierarchical command router backed by `modtree-core`.
pub struct CommandRouter {
    root: TreeNode<CommandExecContext, String, String, CommandError>,
}

impl Default for CommandRouter {
    fn default() -> Self {
        Self::new()
    }
}

impl CommandRouter {
    /// Creates a new command router with core engine commands registered.
    #[must_use]
    pub fn new() -> Self {
        let mut root = ModuleNode::new("root");
        root.add_child(TreeNode::Command(CommandNode::new(
            "echo",
            |_ctx: &mut CommandExecContext, args: String| Ok(args),
        )));
        root.add_child(TreeNode::Command(CommandNode::new(
            "status",
            |ctx: &mut CommandExecContext, _args: String| {
                ctx.last_executed = Some("status".to_string());
                Ok("GoldSrc.rs Engine OK".to_string())
            },
        )));
        Self {
            root: TreeNode::Module(root),
        }
    }

    /// Registers a top-level command handler into the `modtree-core` tree.
    pub fn register_command(
        &mut self,
        name: &'static str,
        handler: fn(&mut CommandExecContext, String) -> Result<String, CommandError>,
    ) {
        if let TreeNode::Module(ref mut module) = self.root {
            module.add_child(TreeNode::Command(CommandNode::new(name, handler)));
        }
    }

    /// Dispatches a command line string while enforcing `CommandOrigin` sandboxing.
    pub fn execute(
        &self,
        command_line: &str,
        origin: CommandOrigin,
    ) -> Result<String, CommandError> {
        let mut parts = command_line.split_whitespace();
        let Some(cmd) = parts.next() else {
            return Err(CommandError::EmptyCommand);
        };
        let cmd_lower = cmd.to_ascii_lowercase();

        if origin == CommandOrigin::ServerStuffText
            && BLOCKED_STUFFTEXT_COMMANDS.contains(&cmd_lower.as_str())
        {
            tracing::warn!(command = %cmd_lower, "blocked ServerStuffText slowhack command");
            return Err(CommandError::SlowhackBlocked(cmd_lower));
        }

        let args = parts.collect::<Vec<_>>().join(" ");
        let mut ctx = CommandExecContext {
            origin,
            last_executed: None,
        };
        let segments = [cmd_lower.as_str()];
        dispatch(&self.root, &segments, &mut ctx, args)
            .map_err(|e| CommandError::Routing(format!("{e:?}")))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_command_router_blocks_stufftext_slowhack() {
        let router = CommandRouter::new();
        let err = router
            .execute("bind mouse1 quit", CommandOrigin::ServerStuffText)
            .unwrap_err();
        assert_eq!(err, CommandError::SlowhackBlocked("bind".to_string()));

        let ok = router
            .execute("echo hello world", CommandOrigin::LocalUser)
            .unwrap();
        assert_eq!(ok, "hello world");
    }
}
