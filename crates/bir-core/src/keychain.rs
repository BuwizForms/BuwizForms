//! macOS keychain access, read only: the database key of version 0.1, read
//! once to take its data over ([`crate::sqlcipher_import`]).
//!
//! A read goes to the Security framework in-process first and falls
//! back to the `/usr/bin/security` CLI that earlier releases used exclusively.
//! The native call is what works under the App Store sandbox (a sandboxed
//! child `security` process may fail or prompt). The CLI fallback is what
//! keeps existing installs working: their items were created by the
//! `security` tool, so the item ACL trusts that tool and the app's own native
//! read may be refused until the user approves it.
//!
//! The decision logic is written against [`KeychainStore`] so the lookup
//! order is unit-tested without a keychain.

use std::sync::mpsc;
use std::time::Duration;

/// `OSStatus` for "the specified item could not be found in the keychain".
const ERR_SEC_ITEM_NOT_FOUND: i32 = -25300;

/// How long a native keychain call may block before it is treated as
/// unreadable. Native calls run on a helper thread so the caller (often the
/// GPUI main thread) is never parked inside Security.framework, which earlier
/// releases observed deadlocking the main run loop. Long enough for a user to
/// answer a keychain access prompt.
const NATIVE_CALL_TIMEOUT: Duration = Duration::from_secs(60);

/// `BUWIZ_NO_KEYCHAIN=1`: the two real stores answer without calling the OS.
/// Reads find nothing.
fn keychain_off() -> bool {
    crate::platform::keychain_disabled()
}

/// Result of reading one generic password.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Lookup {
    /// The item exists and its value was read.
    Found(String),
    /// The keychain answered definitively that no such item exists.
    Missing,
    /// The item may exist but could not be read (access denied, prompt
    /// dismissed, keychain locked, timed out, ...). Never treat as absent.
    Unreadable(String),
    /// This store could not be consulted at all (e.g. the `security` binary
    /// could not be launched). Carries no information about the item.
    Unavailable(String),
}

/// One way of reaching the user's keychain.
pub(crate) trait KeychainStore {
    fn name(&self) -> &'static str;
    fn read(&self, service: &str, account: &str) -> Lookup;
}

/// Read an item: native first, then the legacy CLI.
///
/// The CLI is consulted whenever the native read did not produce a value,
/// because an item created by the `security` tool may be readable only by
/// it. A [`Lookup::Missing`] result is returned only when nothing suggests the
/// item exists: the native store said "not found" and the CLI either agreed
/// or could not be launched at all (which tells us nothing new). Any other
/// combination is [`Lookup::Unreadable`].
pub(crate) fn read_with_fallback(
    native: &dyn KeychainStore,
    legacy: &dyn KeychainStore,
    service: &str,
    account: &str,
) -> Lookup {
    let native_result = native.read(service, account);
    if let Lookup::Found(value) = native_result {
        return Lookup::Found(value);
    }
    let legacy_result = legacy.read(service, account);
    match (native_result, legacy_result) {
        (_, Lookup::Found(value)) => Lookup::Found(value),
        (Lookup::Missing, Lookup::Missing | Lookup::Unavailable(_)) => Lookup::Missing,
        (Lookup::Missing, Lookup::Unreadable(error)) => {
            Lookup::Unreadable(format!("{}: {error}", legacy.name()))
        }
        (native_result, legacy_result) => Lookup::Unreadable(format!(
            "{}: {}; {}: {}",
            native.name(),
            describe(&native_result),
            legacy.name(),
            describe(&legacy_result)
        )),
    }
}

fn describe(lookup: &Lookup) -> String {
    match lookup {
        Lookup::Found(_) => "found".to_string(),
        Lookup::Missing => "not found".to_string(),
        Lookup::Unreadable(error) => error.clone(),
        Lookup::Unavailable(error) => format!("unavailable ({error})"),
    }
}

// =========================================================================
// Native: Security.framework
// =========================================================================

/// The login keychain through Security.framework, in-process. Uses the same
/// generic-password items (service + account) as `security
/// find-generic-password`, so either store sees the other's items.
pub(crate) struct NativeKeychain;

/// Run `call` on a helper thread, giving up after [`NATIVE_CALL_TIMEOUT`].
fn bounded<T: Send + 'static>(call: impl FnOnce() -> T + Send + 'static) -> Option<T> {
    let (sender, receiver) = mpsc::channel();
    std::thread::Builder::new()
        .name("keychain".to_string())
        .spawn(move || {
            let _ = sender.send(call());
        })
        .ok()?;
    receiver.recv_timeout(NATIVE_CALL_TIMEOUT).ok()
}

fn status_text(error: security_framework::base::Error) -> String {
    format!("{error} (OSStatus {})", error.code())
}

const TIMED_OUT: &str = "the Security framework did not answer in time";

impl KeychainStore for NativeKeychain {
    fn name(&self) -> &'static str {
        "Security framework"
    }

    fn read(&self, service: &str, account: &str) -> Lookup {
        if keychain_off() {
            return Lookup::Missing;
        }
        let (service, account) = (service.to_owned(), account.to_owned());
        bounded(move || {
            use security_framework::os::macos::passwords::find_generic_password;
            match find_generic_password(None, &service, &account) {
                Ok((password, _item)) => match String::from_utf8(password.to_vec()) {
                    Ok(value) => Lookup::Found(value.trim().to_string()),
                    Err(_) => Lookup::Unreadable("stored value is not UTF-8".to_string()),
                },
                Err(error) if error.code() == ERR_SEC_ITEM_NOT_FOUND => Lookup::Missing,
                Err(error) => Lookup::Unreadable(status_text(error)),
            }
        })
        .unwrap_or_else(|| Lookup::Unreadable(TIMED_OUT.to_string()))
    }
}

// =========================================================================
// Legacy: the `security` CLI
// =========================================================================

/// `/usr/bin/security`, the only store earlier releases used.
pub(crate) struct SecurityCli;

impl SecurityCli {
    /// The CLI, bounded like the native calls — but with the child in hand, not lost on a helper
    /// thread: a `security` process that does not answer in time (a locked keychain waiting on a
    /// prompt no one answers) is KILLED and reaped, so retries never leave parked `security`
    /// processes behind. Both output pipes are drained on helper threads while the child is
    /// polled: output over the pipe buffer would otherwise block the child in a write until the
    /// timeout killed it, mistaking a talkative answer for a hang.
    fn run(args: &[&str]) -> std::io::Result<std::process::Output> {
        fn drain(
            mut pipe: impl std::io::Read + Send + 'static,
        ) -> std::thread::JoinHandle<Vec<u8>> {
            std::thread::spawn(move || {
                let mut bytes = Vec::new();
                let _ = std::io::Read::read_to_end(&mut pipe, &mut bytes);
                bytes
            })
        }
        let mut child = std::process::Command::new("/usr/bin/security")
            .args(args)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .spawn()?;
        let stdout = drain(child.stdout.take().expect("stdout is piped"));
        let stderr = drain(child.stderr.take().expect("stderr is piped"));
        let deadline = std::time::Instant::now() + NATIVE_CALL_TIMEOUT;
        loop {
            match child.try_wait()? {
                Some(status) => {
                    return Ok(std::process::Output {
                        status,
                        stdout: stdout.join().unwrap_or_default(),
                        stderr: stderr.join().unwrap_or_default(),
                    });
                }
                None if std::time::Instant::now() < deadline => {
                    std::thread::sleep(std::time::Duration::from_millis(10));
                }
                None => {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(std::io::Error::new(
                        std::io::ErrorKind::TimedOut,
                        "the security tool did not answer in time",
                    ));
                }
            }
        }
    }

    fn stderr(output: &std::process::Output) -> String {
        // The `security` CLI writes its own error text; it is external text
        // for the log, so a TIN written as 13 solid digits there is masked.
        crate::logging::redact_external_stderr_bytes_for_log(&output.stderr)
    }
}

impl KeychainStore for SecurityCli {
    fn name(&self) -> &'static str {
        "security CLI"
    }

    fn read(&self, service: &str, account: &str) -> Lookup {
        if keychain_off() {
            return Lookup::Missing;
        }
        let output = match Self::run(&["find-generic-password", "-s", service, "-a", account, "-w"])
        {
            Ok(output) => output,
            Err(error) => return Lookup::Unavailable(format!("could not run: {error}")),
        };
        if output.status.success() {
            return Lookup::Found(String::from_utf8_lossy(&output.stdout).trim().to_string());
        }
        // Only exit 44 means the item is genuinely absent; see
        // `keychain_miss_is_genuine`.
        if crate::db::keychain_miss_is_genuine(output.status.code()) {
            return Lookup::Missing;
        }
        Lookup::Unreadable(format!(
            "exit {:?}: {}",
            output.status.code(),
            Self::stderr(&output)
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    const SERVICE: &str = "svc";
    const ACCOUNT: &str = "acct";
    const VALID: &str = "1111111111111111111111111111111111111111111111111111111111111111";
    const OTHER: &str = "2222222222222222222222222222222222222222222222222222222222222222";

    /// In-memory stand-in for one keychain store. Records every call.
    struct Fake {
        name: &'static str,
        read: Lookup,
        calls: RefCell<Vec<String>>,
    }

    impl Fake {
        fn new(name: &'static str, read: Lookup) -> Self {
            Self {
                name,
                read,
                calls: RefCell::new(Vec::new()),
            }
        }
        fn calls(&self) -> Vec<String> {
            self.calls.borrow().clone()
        }
    }

    impl KeychainStore for Fake {
        fn name(&self) -> &'static str {
            self.name
        }
        fn read(&self, _: &str, _: &str) -> Lookup {
            self.calls.borrow_mut().push("read".into());
            self.read.clone()
        }
    }

    fn unreadable() -> Lookup {
        Lookup::Unreadable("denied".into())
    }

    // ---- lookup order ----

    #[test]
    fn native_hit_never_consults_the_cli() {
        let native = Fake::new("native", Lookup::Found(VALID.into()));
        let legacy = Fake::new("cli", Lookup::Found(OTHER.into()));
        assert_eq!(
            read_with_fallback(&native, &legacy, SERVICE, ACCOUNT),
            Lookup::Found(VALID.into())
        );
        assert!(legacy.calls().is_empty());
    }

    #[test]
    fn cli_created_item_unreadable_natively_is_found_through_the_cli() {
        let native = Fake::new("native", unreadable());
        let legacy = Fake::new("cli", Lookup::Found(VALID.into()));
        assert_eq!(
            read_with_fallback(&native, &legacy, SERVICE, ACCOUNT),
            Lookup::Found(VALID.into())
        );
    }

    #[test]
    fn native_miss_still_asks_the_cli() {
        let native = Fake::new("native", Lookup::Missing);
        let legacy = Fake::new("cli", Lookup::Found(VALID.into()));
        assert_eq!(
            read_with_fallback(&native, &legacy, SERVICE, ACCOUNT),
            Lookup::Found(VALID.into())
        );
    }

    #[test]
    fn missing_only_when_nothing_suggests_the_item_exists() {
        for legacy_read in [Lookup::Missing, Lookup::Unavailable("no binary".into())] {
            let native = Fake::new("native", Lookup::Missing);
            let legacy = Fake::new("cli", legacy_read);
            assert_eq!(
                read_with_fallback(&native, &legacy, SERVICE, ACCOUNT),
                Lookup::Missing
            );
        }
        // Any unreadable answer, from either side, is not a miss.
        let cases = [
            (Lookup::Missing, unreadable()),
            (unreadable(), Lookup::Missing),
            (unreadable(), unreadable()),
            (unreadable(), Lookup::Unavailable("no binary".into())),
        ];
        for (native_read, legacy_read) in cases {
            let native = Fake::new("native", native_read);
            let legacy = Fake::new("cli", legacy_read);
            assert!(matches!(
                read_with_fallback(&native, &legacy, SERVICE, ACCOUNT),
                Lookup::Unreadable(_)
            ));
        }
    }

    /// `BUWIZ_NO_KEYCHAIN=1`: the two real stores answer without calling the
    /// OS. A name nobody uses, so even a broken switch would only ask for an
    /// item that does not exist.
    #[test]
    fn with_the_keychain_off_the_real_stores_find_nothing() {
        crate::test_env::with_var_scoped("BUWIZ_NO_KEYCHAIN", Some("1"), || {
            let (service, account) = ("dev.goldcoders.bir.test-keychain-off", "never-stored");
            let stores: [&dyn KeychainStore; 2] = [&NativeKeychain, &SecurityCli];
            for store in stores {
                let name = store.name();
                assert_eq!(store.read(service, account), Lookup::Missing, "{name} read");
            }
        });
    }
}
