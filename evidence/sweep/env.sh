# The pretend clock (shift.c), moved by a fixed distance, for the programs started with `env $FT`. `D` is the day wanted, at noon UTC.
[ -f /tmp/shift.so ] || gcc -shared -fPIC -O2 -o /tmp/shift.so "$here/shift.c" -ldl
now=$(date +%s); want=$(date -d "$D 12:00:00 UTC" +%s)
FT="LD_PRELOAD=/tmp/shift.so SHIFT=$((want-now))"
export FT
echo "pretend: $(env $FT date -u), real: $(date -u)"
