# Claim audit for Microsoft Store text

Audit base: `origin/main` `2da3729cc` (`2da3729cc319b7ff5caf101ceb02d228e8682853`), with server behavior taken from the relay/account protocol and PRs A1-A8/#1155. `TRUE` means directly backed by this app repository. `PROTOCOL` means server behavior documented/implemented outside this repository. `OWNER` means a Partner Center or operations fact. No Partner Center page was opened.

## Listing

| Claim | Evidence | Verdict |
|---|---|---|
| App name “Buwiz Forms” | `nsh/nsh.json` names the app `Buwiz Forms`; the lock screen says `Unlock Buwiz Forms`. | TRUE |
| Search keywords exactly “BIR forms, eBIRForms, Philippines tax, tax returns filing, 2551Q, 1701Q, ITR” | `docs/stores/microsoft/listing.md` has exactly that keyword line. | TRUE |
| Prepares, validates, prints and files Philippine BIR returns on Windows | Form, validation, print and send paths are in `crates/bir-core`, `crates/bir-print` and `crates/bir-submit`; Windows packaging is in `scripts/package_nsh_windows.ps1` and `justfile`. | TRUE for the repository; re-check the exact release artifact |
| Covers 44 BIR forms in this release | `docs/FORMS.md` lists the 43 forms in the official eBIRForms package, and the app registry adds BIR Form 2307 as an additional print-only form for 44 total; merged `cf86c8c07` says every one of the 44 frozen BIR forms prints. 39 can be filed from the app (`docs/FORMS.md`, Counts; `queue_submission` in `crates/bir-core/src/forms/support_level.rs`): 2200A, 2200AN, 2200M and 2200P cannot, and 2307 is only printed. | TRUE |
| Drafts/returns stay on the device and filing starts only at Queue | Local profile/draft rows are in `crates/bir-core`; the worker sends only after queueing and seals in `crates/bir-submit/src/client.rs`. | TRUE |
| Email-code sign-in, no password | `crates/bir-core/src/email_sign_in.rs`. | TRUE |
| Once a TIN is on the account, its registration details sync and come back on other devices | `crates/bir-core/src/account_profile_sync.rs` reads and applies account rows; `crates/bir-core/src/account_details_sync.rs` queues nothing for a TIN the account does not list; complete versioned details writes/merges are the A8 protocol. | TRUE for the read side; PROTOCOL for the complete encrypted sync |
| Synced detail fields are encrypted before storage, while registered/trade names are also held with the TIN verification record; PINs/keys/mailbox secrets are not synced | The account protocol encrypts the details object at rest as `tax-profile-details` and keeps the two names on the TIN row. It refuses fields outside the explicit registration list. | PROTOCOL |
| Verification is optional for preparing; a TIN must be approved before filing | `nsh/screens/taxpayer/VerificationSection.tsx` says verification can be skipped for prepare/print; `queueNow` in `nsh/screens/form/session.ts` stops Queue for a TIN that cannot send; the account server decides. | TRUE for the app side; PROTOCOL for the account server |
| Verification photos/papers can be picked or handed to a phone, including ID papers and a selfie | `nsh/screens/taxpayer/VerificationSection.tsx` and `crates/bir-submit/src/verification.rs`. | TRUE |
| Papers are encrypted for storage and deleted when the review or the later staff check ends; unsent drafts are deleted after 30 days | Verification-server protocol behavior. | PROTOCOL |
| Sharing is owner-controlled: the owner answers an Ask to file; view cannot send, file can send while approved | Owner actions are in `nsh/screens/home/AccessRequests.tsx`; ask/grant semantics are the A4 protocol. Neither the app nor the Buwiz account website offers an invitation, so no text names one. | TRUE for visible owner actions; PROTOCOL for full enforcement |
| Asking does not show the owner's email address | A4 sharing protocol. | PROTOCOL |
| The listing makes no claim about Mail, the Buwiz confirmation address or the confirmation copy | Those parts are in the app and show only where the account service turns them on: today for no account. The listing and the What's New text name Mail once it is on for everybody, in a change of their own. The reviewer notes say that the build contains it and that it is off; the data answers and the privacy policy name it from the start. | TRUE for omission |
| Outlook, Hotmail, Live and Microsoft 365 mailboxes cannot be used | `nsh/screens/taxpayer/mailProviders.ts` switches that provider off. | TRUE |
| Receipt tracking can still read a user-chosen mailbox from the device | `crates/bir-core/src/email/fetcher.rs`. | TRUE |
| Preparing, checking and printing work offline after signing in | Forms, checks and sheets are in the app (`crates/bir-core`, `crates/bir-sheet`); only the background worker, sign-in, sync and mail use the network. | TRUE |
| No analytics, advertising, crash reporting or usage tracking | No such sender exists in the repository; logging is local. | TRUE |
| Photos are used only for chosen verification papers | Windows verification uses file picking or the phone hand-off; verification controls are in `nsh/screens/taxpayer/VerificationSection.tsx`. | TRUE |

## What's New text

| Claim | Evidence | Verdict |
|---|---|---|
| “Add to my calendar” saves the open deadlines the page shows as one calendar file, with a reminder three days before each; no TIN and no amounts | `nsh/screens/calendar/AddToCalendar.tsx` and `ics.ts`. | TRUE |
| Home offers each taxpayer the new tax year in one press, with the forms of the latest year | `nsh/shell/MissingYear.tsx`; merged #1475. | TRUE |
| The Calendar list holds the returns of earlier years still to file; New return also offers last year's December, fourth-quarter or annual return | `nsh/screens/calendar/rows.ts`; `offeredPeriods` in `nsh/lib/periods.ts`. | TRUE |
| “Mark as paid” on a return that the BIR confirmed, on its page and its card in Filings; “Mark as unpaid” takes it back | `nsh/screens/returns/PaidButton.tsx`. | TRUE |
| Check takes the name, address and line of business at any length where the BIR's page files them whole, and counts the characters of a text that is too long | `docs/releases/v1.0.4.md`; `crates/bir-app-api/src/screen_form_module.rs`. | TRUE |
| An old return fills the tax profile with every detail of the taxpayer it holds, and the whole address | `docs/releases/v1.0.4.md`. | TRUE |
| The text leaves out the returns and tax facts kept on the account and the returns another account filed | The account service offers them to no account. | TRUE for omission |
| The text names no account feature: no account sync, verification, sharing, Buwiz confirmation address or copy | The text itself; `test_store_texts.py` refuses “confirmation” and “copy” in it. | TRUE |

## Forbidden/brand wording

- The listing uses “Buwiz Forms” as the app name and keeps `eBIRForms` only in the exact keyword line.
- The keyword line has exactly seven terms: `BIR forms, eBIRForms, Philippines tax, tax returns filing, 2551Q, 1701Q, ITR`.
- No reviewer note says “Unlock eBIRForms” or “Skip for now”.

## Reviewer notes

| Quoted text or behavior | Evidence | Verdict |
|---|---|---|
| “Continue with email” / “Check your email” | `nsh/screens/auth/signInCards.tsx` | TRUE |
| “Just me or my business” | `nsh/screens/auth/Setup.tsx` | TRUE |
| “Set a PIN for this device” and “Done” | `nsh/screens/auth/SetPinPage.tsx` | TRUE |
| “Unlock Buwiz Forms” | `nsh/screens/auth/LockPage.tsx` | TRUE |
| “Unlock faster next time” with “Not now”, only where the device offers a face, a fingerprint or Windows Hello | `nsh/screens/auth/BiometricOffer.tsx` | TRUE |
| “New tax profile”, “Create taxpayer”, “Choose taxpayer type”, “New return”, “Open form”, “Check”, “No problems found.”, “Print preview”, “Queue”, “Queue this return?”, “Continue”, “Cancel queue” | `nsh/screens/taxpayer/NewTaxpayer.tsx`, `FormsTab.tsx` and `TaxpayerPage.tsx`; `nsh/shell/NewReturn.tsx`; `nsh/screens/form/FormPage.tsx` and `session.ts`. `test_store_texts.py` looks for every quoted text of the notes in the app. | TRUE |
| “Verify this TIN”, “Use my phone”, “Choose files” | `nsh/screens/taxpayer/VerificationSection.tsx` | TRUE |
| Windows TIN verification uses no camera; it offers Choose files or the phone link | `pressTile` in `nsh/screens/taxpayer/VerificationSection.tsx` takes the camera path only on iOS/Android and the desktop dialog offers the hand-off/Choose files. | TRUE |
| The practice account refuses papers and sharing | Practice verification writes are refused by `crates/bir-app-api/src/tax_profile_module.rs`; practice sharing/copy behavior is account-protocol enforcement. | TRUE for papers; PROTOCOL for sharing refusal |
| The exact practice verification refusal “This is a practice account: Buwiz never reviews its papers.” | `crates/bir-app-api/src/tax_profile_module.rs` | TRUE |
| The review account carries the reserved test TIN 111-111-114 marked “Test TIN”, and Queue practice uses it | The account protocol reserves `000-000-000` and `111-111-114` as test roots for test-labelled accounts; an active test TIN is sendable, while `account_practice` is refused first. | PROTOCOL for the test-TIN mechanism; OWNER for provisioning the review account with it and its details |
| After the practice refusal the return is a draft again, and the page shows the server's sentence without its code “(account_practice)” | `crates/bir-core/src/background_cron.rs` practice-worker tests assert status `Draft` and the exact `account_practice` sentence. `split_reason` in `crates/bir-app-api/src/send_state.rs` takes the code off. | TRUE for the app side |
| Queue starts the real filing path but practice is refused before sealing/sending | `crates/bir-core/src/background_cron.rs` and `crates/bir-core/src/relay.rs` | TRUE for the app side; PROTOCOL for production enforcement |
| Nothing from the practice account reaches the BIR | The refusal happens before seal/upload. | TRUE for the app side; PROTOCOL for production enforcement |
| The TIN 000-123-453 passes the check digit | `official_tin_check_code` in `crates/bir-core/src/validation.rs`; `test_store_texts.py` works it out. | TRUE |
| For a taxpayer that is not on the account Queue ends at “This TIN is not activated”, after it asks for what is missing | `queue` and `queueNow` in `nsh/screens/form/session.ts`; `nsh/screens/form/FormPage.tsx`. | TRUE |
| No sign-in email is sent for the review account, and its code can be used again | The account server. | PROTOCOL; try it on the final build before the notes are pasted |
| The build contains a page named Mail, which shows the emails in which the BIR confirms a return | `nsh/screens/mail/`; `PRIVACY_POLICY.md` section 4 | TRUE for the app side; PROTOCOL for the account server |
| Mail is turned off for every account, the review account included, and a reviewer does not see it | The account server says for each account whether Mail is on; without that the app shows no Mail. | PROTOCOL; look at the review account on the final build before the notes are pasted |
| Keeping returns and yearly tax facts on the account, and getting returns another account filed, are in the build and turned off for every account | `nsh/screens/returns/online.ts` (`NOT_OFFERED`): the app shows nothing of them until the account service offers them. | TRUE for the app side; PROTOCOL for the account server |
| Fixed review email/code | Partner Center/server provisioning. | OWNER |
| Certification/review notes are plain text and under 2,000 characters | `docs/stores/microsoft/review-notes.md` is paste-ready plain text and is guarded by `scripts/tests/test_store_texts.py`. | TRUE |

## Data-safety and age-rating consistency

- `docs/stores/microsoft/data-safety.md` covers account/contact/profile data, the verification photos/documents, and the BIR's letters in Mail and which of them the person opened, although Mail is off for every account. Server-side retention remains PROTOCOL/OWNER-confirmed rather than independently proven by this app repository.
- `docs/stores/microsoft/age-rating.md` now answers user-generated content as limited account sharing: no public posts or chat, but an owner-approved share can expose the shared TIN, its registered name and the profile details synced for it (with Mail on, the TIN's letters too once the owner allows that; Mail is off for every account), and a request shows the asker's email address to the owner.
- `PRIVACY_POLICY.md` covers account sync, verification papers/selfies, encrypted storage, 30-day unsent drafts, synced/sealed profile details, sharing visibility, practice accounts, Mail with the letters at the Buwiz confirmation address (what they hold, who reads them, for how long) and the optional copy. Publishing the website policy page is an owner step.

## Remaining owner-only steps

Enter the app name, listing, exact keywords, reviewer notes, data-safety answers and age-rating answers in Partner Center against the exact 1.0.5 package, then publish them. This audit enters nothing and submits nothing.
