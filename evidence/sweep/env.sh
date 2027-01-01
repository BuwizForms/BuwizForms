# The pretend clock: libfaketime, moved by a fixed distance, for whatever runs after this file is sourced. The monotonic clock and
# the times of files stay real. `D` is the day wanted, at noon UTC.
now=$(date +%s); want=$(date -d "$D 12:00:00 UTC" +%s)
FT="LD_PRELOAD=/usr/lib/x86_64-linux-gnu/faketime/libfaketimeMT.so.1 FAKETIME=$(printf '%+d' $((want-now)))s DONT_FAKE_MONOTONIC=1 FAKETIME_DONT_FAKE_MONOTONIC=1 NO_FAKE_STAT=1"
export FT
echo "pretend: $(env $FT date -u), real: $(date -u)"
