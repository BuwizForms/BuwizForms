# Notes on the official Offline eBIRForms package

`forms/` holds notes on how the official Offline eBIRForms package, version 7.9.6.0, behaves: one folder for each form
revision, with its fields, validations, calculations, saved file and open questions, and where each finding came from.
`index.json` lists the 43 forms that were studied.

- They describe one package version and record what it does, right or wrong. They are not the BIR's rules and not
  advice.
- The app does not load them. Tests in `crates/bir-app-api` read some of the files, so a change here can fail those. Nothing
  here updates the notes for a newer package or proves them again.
- The app's own validations and calculations are in `crates/bir-core/src/forms/`, with their tests.
- A path or command in a note names the place it had when the note was written; some of those files are not in this
  repository.
- Where a form's `gaps.md` lists a question, the notes do not answer it.
- `guides/<form>.txt` holds the words of the guide BIR prints with a form, for the 11 forms whose rules or messages quote
  it ("BIR's 1707-2021 guide").
