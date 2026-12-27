# Playbook: proof of anything on a screen

A claim about a screen (a page, a dialog, a print, a layout, a flow on a phone, tablet or desktop) is proven by driving the real app through gpui-agent. `docs/proof/E2E.md` is the full description of the runner.

## The proof ladder

1. **A gpui-agent recipe drives the real app.**
   ```sh
   just e2e check <suite>                       # no app: is every recipe sound?
   just e2e <target> <suite> [--record]          # target: macos, linux, windows, ios, android
   ```
   The runner launches a debug build in the dry-run test environment on a scratch database, finds each element in the app's own tree, and proves with a hit test that nothing covers it. Typing goes one key at a time (`type` with `key_delay_ms`). A new flow is a new recipe in `agent-recipes/e2e/`.
2. **gpui-agent cannot do a step.** Do not fall back to OS-level input: no real mouse, CGEvent, `adb shell input`, uiautomator, osascript, simctl taps, xdotool, UI Automation or a script of your own. Mark the step `known_gap` in the suite with the issue number, add your evidence to that issue, and send it to the `driver` role. The driver is patched, and the proof runs again.
3. **The app's own tree ends.** An OS file picker, a system permission sheet, a store's web page: only there may an OS-level tool act.

A fault seen only under injected input at machine speed, or only from a driver of your own, and contradicted by real use, is not a finding. Re-run it through `just e2e` before reporting it.

Queue, Send and Submit run only with `--allow-send`, in the dry-run test environment, against an app that reports its test database. Never in a release build.

## Pictures and a recording

Every UI task also returns:
- screenshots of each state it changed, before and after where there is a before;
- one screen recording of the flow from start to end, as a person would do it, under two minutes, `.mp4`. Phones: `--record`. Desktops: the machine's own recorder. A recorder is a camera, not a hand, so any recorder is fine.

Never record the maintainer's own screen: a system recording captures whatever else is on it, and the file is posted on a public pull request.

## Print proofs

Render print proofs through the app's own print path (`staticize` in `crates/bir-app-api/src/static_html.rs`, then `print_sheet.rs`), never from the raw frozen HTML: the raw sheet is not what the filer prints. Use the demo taxpayer and invented values only.

## The acceptance rule for a proof

The branch holds the recipe files that drove the app, under `agent-recipes/`. Everything else is posted on the pull request (below). `main`, and every branch that is merged, hold no picture, recording or report. A machine without a pull request hands the files over with its report.

A proof is accepted only when the pull request holds all of these:

1. The recipes, by path and commit.
2. The `report.json` and `report.md` that `just e2e` or `gpui-agent-cli` wrote.
3. A proof comment whose first line is `driver: gpui-agent-cli <version>`, which names the recipe, the app commit, and for phones the NSH commits and runtime hash; then one line per file saying what it shows and what it does not.
4. The pictures and the recording.

A proof comment that mentions real mouse, real keys, CGEvent, Simulator input, `adb shell input`, uiautomator, osascript, simctl taps, xdotool, UI Automation or any tool of the machine's own is not accepted, whatever it shows.

### How to post the files from the command line

The files go on a throw-away branch named `evidence/<pull request number>`. It is never merged and never the head of a pull request, and it starts no workflow. Make it in a folder of its own that holds only the proof files, outside the checkout, so that it carries no code:

```sh
cd <folder with the proof files only>
git init -b evidence/<number> . && git add . && git commit -m "Proof of #<number>"
git push https://github.com/eBIRForms/eBIRForms.git evidence/<number>
git rev-parse HEAD                              # the commit for the links
gh pr comment <number> -R eBIRForms/eBIRForms --body-file <proof comment>
```

- The proof comment links every file by that commit, never by the branch, so a later push does not change what a link shows: `https://github.com/eBIRForms/eBIRForms/blob/<commit>/<file>`. A picture shows in the comment with `![what it shows](https://github.com/eBIRForms/eBIRForms/raw/<commit>/<file>)`.
- A second round of proof is a new commit on the same branch and a new comment.
- The repository is public: demo taxpayers and invented values only.
- Whoever merges or closes the pull request deletes the branch 30 days later: `git push https://github.com/eBIRForms/eBIRForms.git --delete evidence/<number>`. The links may stop working then. What remains is the comment, with its one line per file.

The role that ordered the proof looks at the pictures and the recording itself before it accepts the work. A text report alone is not proof for UI work.
