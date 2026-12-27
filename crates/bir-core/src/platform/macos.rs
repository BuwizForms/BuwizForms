//! macOS-specific implementations for bir-core platform services.
#![allow(unexpected_cfgs)]

use std::path::PathBuf;

// ── Data Directory ───────────────────────────────────────────────────────────

/// The data folder of the SQLCipher app (0.1.x): the App Group container. This app only reads the
/// earlier database there ([`crate::sqlcipher_import`]), never writes it.
pub(super) fn sqlcipher_data_dir_path() -> Option<PathBuf> {
    let home = crate::test_env::var_os("HOME")?;
    Some(
        PathBuf::from(home)
            .join("Library")
            .join("Group Containers")
            .join("group.dev.goldcoders.bir"),
    )
}

/// Returns the macOS application data directory of the NSH app: `~/Library/Application Support/dev.goldcoders.bir`. Never the
/// group container of the old app.
pub(super) fn data_dir_path() -> Option<PathBuf> {
    let home = crate::test_env::var_os("HOME")?;
    Some(
        PathBuf::from(home)
            .join("Library")
            .join("Application Support")
            .join(super::NSH_APP_ID),
    )
}

/// [`data_dir_path`], created if missing. Without `HOME` (should never happen
/// on macOS): `.taxman-ebir`, not created.
pub fn data_dir() -> PathBuf {
    super::create_data_dir(data_dir_path())
}

/// Returns the temporary directory.
pub fn temp_dir() -> PathBuf {
    std::env::temp_dir()
}

// ── Shell Execution ──────────────────────────────────────────────────────────

/// Execute a shell command using the platform's native shell.
///
/// Absent from the Mac App Store build (`mas_build`): App Review rejects
/// arbitrary code execution and the sandbox would block it anyway.
#[cfg(not(feature = "mas_build"))]
pub async fn run_shell_command(
    cmd: &str,
    capture_cap: usize,
) -> Result<std::process::Output, std::io::Error> {
    let mut command = tokio::process::Command::new("sh");
    command.arg("-c").arg(cmd);
    super::run_capped(&mut command, capture_cap).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_plain_build_keeps_its_data_in_the_nsh_app_folder() {
        let home = tempfile::tempdir().expect("temporary home");
        crate::test_env::with_var("HOME", Some(home.path()), || {
            let path = data_dir();
            assert_eq!(
                path,
                home.path()
                    .join("Library")
                    .join("Application Support")
                    .join("dev.goldcoders.bir")
            );
            assert!(path.is_dir());
            assert!(!path.to_string_lossy().contains("Group Containers"));
        });
    }
}
