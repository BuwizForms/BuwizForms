# Mock BIR server

A local stand-in for the BIR's SFTP endpoint, so a whole submission
(Queue, then Submitted) can be tried without sending anything to the BIR.
The app talks to it with its real transport and its real queue worker. The
only thing that changes is where the transport sends the file.

**Never expose the mock.** It listens on 127.0.0.1 (or `::1`) and refuses any
other address. Do not forward its port, tunnel it, or run it on a shared
machine. Its username and password are deliberate fakes.

## Start it

```sh
just mock-bir                                  # port 2222, folder target/mock-bir
just mock-bir --port 2300 --dir ~/MockBIR      # another port or folder
just mock-bir --fail fail-after-store          # a failure mode (below)
just mock-bir --delay 12 --delay-at close      # be slow
```

`just mock-bir` builds and runs the `mock_bir` binary in `bir-core` (behind
the non-default `mock-bir` feature, so none of it is linked into the app).
At start it prints the folder paths, the host key fingerprint, and the
environment values the app needs. It also writes those values to
`target/mock-bir/app.env`, which `just mock-relay` reads. Ctrl-C stops it
and removes `app.env`.

It prints one line per event: connection, login (accepted or refused),
SFTP start, open, file received (name, size, SHA-256, where it was saved),
confirmation written, injected failures, errors, connection closed.

What it writes, under the folder (`target/mock-bir` by default):

| Path | Contents |
| --- | --- |
| `uploads/{form folder}/{IAF file name}` | each upload, byte for byte as received |
| `receipts/{BIR file name}.eml` | a confirmation message shaped like BIR's, one per stored upload |
| `host_key.seed` | the mock's SSH host key, kept so the fingerprint stays the same |
| `app.env` | the `BIR_SFTP_*` values, while the mock runs |
| `mock-bir.control` | optional, written by you (below) |

`open target/mock-bir` shows it in Finder. Delete the folder to start over
(a new host key and fingerprint are made).

## Failure modes

Pick one at start (`--fail`, `--delay`, `--delay-at`) or change it while the
mock and the app keep running: write `target/mock-bir/mock-bir.control`. The
file is read at every new connection and overrides the start-up flags; a
broken file is reported and ignored. Delete it to go back to the flags.

```
# target/mock-bir/mock-bir.control
fail=fail-after-store     # none | refuse-login | fail-before-store | fail-after-store
delay=12                  # seconds, 0 for none
delay_at=close            # login | open | close
```

What each one does, and what the app's rules leave the return as (the
end-to-end tests in `crates/bir-core/src/mock_bir_e2e.rs` check each row):

| Mode | The mock | The return afterwards |
| --- | --- | --- |
| none | logs in, stores the file, answers OK | **Submitted**. The file is in `uploads/`, its confirmation in `receipts/`. |
| `refuse-login` | rejects the password | **Queued, not claimed**: "session failed before upload (no PUT attempted)". It retries after 1, 2, 4 and 8 minutes; after the fifth failure it goes back to Draft. Nothing stored. |
| `fail-before-store` | logs in, refuses the `OPEN`; no byte is stored | **Queued and claimed, "Submission outcome pending"**. The app cannot tell that nothing was stored, so it never retries by itself. |
| `fail-after-store` | stores the whole file and writes its confirmation, then answers the `CLOSE` with a failure | **Queued and claimed, "Submission outcome pending"**: the ambiguous case. The file *is* in `uploads/`. |
| `--delay N --delay-at login` | waits N s before answering the password | **Submitted** once it answers. The client has no login timeout, so a very long delay keeps the job waiting (the return stays Queued, not claimed). |
| `--delay N --delay-at open` | waits N s before answering the `OPEN` | under 10 s: **Submitted**. 10 s or more: the client's SFTP request timeout fires after the claim, so **claimed, outcome pending**, nothing stored. |
| `--delay N --delay-at close` | stores the file, waits N s, then answers the `CLOSE` | under 10 s: **Submitted**. 10 s or more: **claimed, outcome pending**, and the file *is* stored. |

The 10 seconds is the SFTP client library's default per-request timeout
(`russh-sftp`), not a value the app sets.

A claimed return is meant for support-assisted reconciliation. On a test
copy of the database, throw the copy away and make a new one.

## Point the app at it

The end-to-end tests in `crates/bir-core/src/mock_bir_e2e.rs` drive the app's
own transport and queue worker against the mock. A running mock relay hands its
files on to the mock ([relay.md](relay.md)).

**Never point the installed app at the mock.** A release build ignores
`BIR_DATABASE_PATH` (single-room mode exists only in debug builds and test
environments), so it opens the live data folder, not a copy.

`just nsh-run` sends nothing to the mock: it exports `EBIR_TEST_ENV=1` and
`BIR_SFTP_DRY_RUN=1`, and either one forces the transport's dry run even when
a loopback `BIR_SFTP_HOST` is set.

## The confirmation step

In a release build, only the confirmation-inbox poll moves a return from
Submitted to Confirmed:

1. After a real (not dry-run) submission, the worker schedules a
   `bir_poll_email <inbox>` job, if the taxpayer's email tracking is on.
2. The job connects with IMAP over TLS on port 993 to the profile's IMAP
   host (app password) or Gmail (Google sign-in), selects `INBOX` and
   searches for messages from BIR's sender address in the last 30 days (the
   address is a literal in `crates/bir-core/src/email/fetcher.rs`).
3. Each message's text goes through `receipt::parse_bir_receipt_email`,
   which needs the `File name: ….xml`, `Date received by BIR: …` and
   `Time received by BIR: …` lines.
4. The receipt is saved (one per file name) and
   `Database::confirm_submission_from_receipt` confirms the return when the
   TIN, form and period in the file name (the IAF name without `#email#`)
   match a return that is **Submitted**, and the BIR time, read as Manila
   time, is no earlier than the queue authorization (2 minutes' grace) or,
   without one, the submission (15 minutes' grace).

The mock does not run an IMAP server, because the real fetcher cannot be
pointed at one: the port (993), TLS with the system's certificate trust,
and the sender filter are fixed in `email/fetcher.rs`. Reaching a local
server would need a change to that path or a locally made certificate
trusted in your login keychain, and this setup does neither.

Instead the mock writes `receipts/{BIR file name}.eml` for every stored
upload: the lines BIR's message carries, stamped with the Manila time the
mock stored the file, from a placeholder sender. The end-to-end tests feed
it through the same parse, save and confirm steps the fetcher runs, so the
receipt matching rules are exercised for real. What that leaves out: the
IMAP connection and login, the sender search, HTML-only messages, and the
delay before BIR's email arrives.

In the app, a return sent to the mock **stays Submitted**. A real
BIR email for the same period cannot confirm it either: it was received
before this queue authorization, so the timing rule ignores it.

## What this does not prove about the real BIR

- **The dispatcher.** With `BIR_SFTP_HOST` set the app skips the dispatcher
  request, its HTTPS-then-HTTP fallback and the unwrapping of the connection
  fields. Only a build with bir-core's `direct-bir` cargo feature goes through
  all of that (no build that ships has it); the mock does not.
- **Host-key handling.** The mock run pins the mock's key. The official path
  accepts any host key.
- **The real server.** Its SSH implementation and algorithms, which SFTP
  extensions it offers (the mock offers none, so the client sends no
  `fsync`), whether the form folders exist and are writable, packet and
  size limits, how it treats an existing file, server-side checks that
  reject a file, rate limits and concurrent sessions.
- **The network.** DNS, firewalls, proxies, captive portals and latency on
  the way to the BIR.
- **The email.** Its real wording and format, its sender, and how long it
  takes to arrive (minutes to hours, sometimes never).
- **The official client.** The mock follows this app's transport, not
  the official eBIRForms client.
