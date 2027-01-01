#!/usr/bin/env bash
# cargo's runner: only the test programs get the pretend clock, never cargo or the compiler.
exec timeout 1500 env $FT "$@"
