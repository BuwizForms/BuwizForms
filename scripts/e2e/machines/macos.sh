#!/usr/bin/env bash
# The smoke suite, then rdo-row-press, in a real macOS window (a test Mac, never the owner's). Screen Recording must be
# granted to the app's host binary for failure screenshots; record the run with the machine's own recorder.
source "$(dirname "$0")/common.sh"
desktop_suites macos "$@"
