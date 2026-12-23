#!/usr/bin/env bash
# Full antt integration-test regression: every tests/*.rs target, one at a time, single-threaded.
set -u
g="/c/Program Files/Git/usr/bin"; [ -d "$g" ] || g="/cygdrive/c/Program Files/Git/usr/bin"
c="/c/Users/ASUS/.cargo/bin"; [ -d "$c" ] || c="/cygdrive/c/Users/ASUS/.cargo/bin"
export PATH="$g:$c:$PATH"
t="/c/Users/ASUS/AppData/Local/Temp"; [ -d "$t" ] || t="/cygdrive/c/Users/ASUS/AppData/Local/Temp"
export TMPDIR="$t"
root="$(cd "$(dirname "$0")/.." && pwd)"
out="$root/.auto/full-integration.txt"
: > "$out"
cd "$root/antt" || exit 1
targets="$(ls crates/antt/tests/*.rs | sed 's#.*/##; s#\.rs$##' | grep -v '^common$')"
total=0
for test in $targets; do
    echo "=== $test ===" >> "$out"
    CARGO_TERM_COLOR=never timeout 1800 cargo \
        --config 'source.crates-io.replace-with="ustc"' \
        --config 'source.ustc.registry="sparse+https://mirrors.ustc.edu.cn/crates.io-index/"' \
        test --test "$test" --locked -p antt -- --test-threads=1 >> "$out" 2>&1
    rc=$?
    line=$(grep -aE '^test result:' "$out" | tail -n 1)
    f=$(printf '%s\n' "$line" | sed -nE 's/.* ([0-9]+) failed;.*/\1/p')
    [ -z "${f:-}" ] && f=0
    [ "$rc" -ne 0 ] && [ "$f" -eq 0 ] && f=1
    total=$((total + f))
    echo "rc=$rc failed=$f" >> "$out"
done
echo "TOTAL_FAILURES=$total" >> "$out"
echo DONE >> "$out"
