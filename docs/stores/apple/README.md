# Apple store material for 1.0.5

## Owner-only steps before submission

1. Re-check every line of this folder against the exact 1.0.5 tag.
2. Publish the updated privacy policy page at `https://forms.buwiz.com/privacy` from `PRIVACY_POLICY.md`; this repository does not publish it.
3. Enter the app name `Buwiz Forms: BIR Tax Filing`, the subtitle, listing text, reviewer notes, privacy-policy URL, age-rating answers and App Privacy answers in App Store Connect.
4. Answer user-generated content as limited account sharing: no public posts or chat, but an owner-approved share can expose the shared TIN, its registered name and the profile details synced for it. The reviewer notes name Mail only as a page that is turned off for every account; they and the sharing answers change before it is turned on. They also name the returns and yearly tax facts kept on the account, and the returns another account filed, as parts that are turned off; the App Privacy and age-rating answers change before one of them is turned on.
5. Submit the apps for review. This job never opens App Store Connect and never presses Submit.

## Files

- `listing.md` — app name, subtitle, paste-ready promotional text, description and keywords for the iPhone, iPad and Mac listings. It covers account sync, optional photo/PDF verification and sharing.
- `whats-new.md` — paste-ready iPhone/iPad and Mac `What's New in Version 1.0.5` texts, within Apple's 4,000-character limit.
- `review-notes-plain.txt` — paste-ready reviewer notes, with no real sign-in code or taxpayer identity.
- `review-notes.md` — the same notes with a short explanation of the plain-text file.
- `privacy-answers.md` — App Privacy answer sheet beside the privacy manifest.
- `age-rating.md` — factual age-rating answer sheet, updated for limited account sharing.
- `claim-audit.md` — claim-by-claim TRUE / PROTOCOL / OWNER audit for the 1.0.5 claims.

Owner-only inputs not in these files: App Store Connect test-account provisioning with its fixed sign-in code and its reserved test TIN 111-111-114, prepared and tried on the final build as step 5 of `docs/stores/google/README.md` says, screenshots, exact server-side App Privacy confirmations, the signed builds, and the actual App Store Connect submission.

The audit base is `origin/main` `2da3729cc319b7ff5caf101ceb02d228e8682853`.
