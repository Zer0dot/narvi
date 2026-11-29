//! Shader file write (atomic) + `decoration:screen_shader` apply via hyprctl.
//!
//! Hyprland compiles the shader when the option is SET, not on file change,
//! so every write is followed by a re-set.

use std::io::Write;
use std::path::Path;

use anyhow::{Context, Result};

/// Literal token that clears `decoration:screen_shader`.
pub const EMPTY_SHADER: &str = "[[EMPTY]]";

/// Atomic write: `.tmp` + fsync + rename, so Hyprland never reads a partial file.
pub fn write_shader(path: &Path, text: &str) -> Result<()> {
    let dir = path.parent().context("shader path has no parent dir")?;
    std::fs::create_dir_all(dir)?;
    let tmp = path.with_extension("frag.tmp");
    let mut f = std::fs::File::create(&tmp)?;
    f.write_all(text.as_bytes())?;
    f.sync_all()?;
    std::fs::rename(&tmp, path)?;
    Ok(())
}

/// Set `decoration:screen_shader` to `arg` (a path or [`EMPTY_SHADER`]).
///
/// Hyprland 0.57+ (Lua config) takes `eval`; older versions only `keyword`.
pub async fn set_screen_shader(arg: &str) -> Result<()> {
    let lua = format!(
        "hl.config({{ decoration = {{ screen_shader = {} }} }})",
        lua_string(arg)
    );
    match hyprctl(&["eval", &lua]).await? {
        Reply::Ok => Ok(()),
        Reply::UnknownRequest => {
            match hyprctl(&["keyword", "decoration:screen_shader", arg]).await? {
                Reply::Ok => Ok(()),
                Reply::UnknownRequest => anyhow::bail!("hyprctl keyword failed: unknown request"),
            }
        }
    }
}

enum Reply {
    Ok,
    UnknownRequest,
}

/// Run hyprctl; `Ok` only on an "ok" reply, distinguishing unsupported requests.
async fn hyprctl(args: &[&str]) -> Result<Reply> {
    let out = tokio::process::Command::new("hyprctl")
        .args(args)
        .output()
        .await
        .context("failed to run hyprctl")?;
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stdout = stdout.trim();
    if out.status.success() && stdout == "ok" {
        return Ok(Reply::Ok);
    }
    if stdout == "unknown request" {
        return Ok(Reply::UnknownRequest);
    }
    anyhow::bail!(
        "hyprctl {} failed: {} {}",
        args[0],
        stdout,
        String::from_utf8_lossy(&out.stderr).trim()
    )
}

/// Quote `s` as a Lua string literal.
fn lua_string(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            c if c.is_control() => out.push_str(&format!("\\{}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

#[cfg(test)]
mod tests {
    use super::lua_string;

    #[test]
    fn lua_string_escapes() {
        assert_eq!(lua_string("/a/b.frag"), r#""/a/b.frag""#);
        assert_eq!(lua_string(r#"a"b\c"#), r#""a\"b\\c""#);
        assert_eq!(lua_string("a\nb\t"), r#""a\nb\9""#);
    }
}
