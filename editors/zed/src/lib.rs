use zed_extension_api::{self as zed, Command, LanguageServerId, Result, Worktree};

struct MoteExtension;

impl zed::Extension for MoteExtension {
    fn new() -> Self {
        Self
    }

    fn language_server_command(
        &mut self,
        _language_server_id: &LanguageServerId,
        worktree: &Worktree,
    ) -> Result<Command> {
        if let Some(bin) = worktree.which("mote-lsp") {
            return Ok(Command {
                command: bin,
                args: Vec::new(),
                env: Vec::new(),
            });
        }
        let mote = worktree
            .which("mote")
            .ok_or_else(|| "neither `mote-lsp` nor `mote` found on PATH".to_string())?;
        Ok(Command {
            command: mote,
            args: vec!["lsp".to_string()],
            env: Vec::new(),
        })
    }
}

zed::register_extension!(MoteExtension);
