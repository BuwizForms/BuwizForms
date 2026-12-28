# Proof

[`E2E.md`](E2E.md) is the manual of the runner that drives the real app. The other files here are inputs of tests and
scripts:

| File | Read by |
|---|---|
| `524/v0.2.0-release-produced.db` | the migration tests of `bir-core`, `scripts/e2e/runner.py` |
| `814/mshta-rounding.md` | the rounding tests of `bir-core` and `tools/official-xml` |
| `print-oracle/blank-v2-manifest.json` | `nsh/tests/print_oracle.rs`, `scripts/ci_plan.py` |
| `print-uniform-amount-sections/GROUPS.md` | a test of `bir-print` |

Pictures, recordings and reports of a proof are posted on its pull request, from a throw-away branch that is
never merged ([`UI-PROOF.md`](UI-PROOF.md)).

## Earlier proof media and reports, in git history

| What | Last commit that holds it |
|---|---|
| `docs/proof/1157` to `docs/proof/1236`, `form-review/`, `evidence/sign-in/` | `40824ba34` |
| `docs/proof/oracle/` (the capture queue and its input steps), the reports of `docs/proof/814/`, `docs/proof/print-oracle/zero-defaults.md`, `docs/handover/` | `662b8bb24` |
| every other folder of `docs/proof/`, `proof/`, `evidence/accounts-and-lock/` | `884dfcb0a` |

```sh
git show <commit>:<path> > <file>
```
