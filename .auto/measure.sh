#!/usr/bin/env bash
# Autoresearch benchmark for "AnTT runs natively on Windows x86-64": antt-core integration tests.
# Runs antt_core_alone and antt_core_with_elab single-threaded; counts failed tests.
# Prints: METRIC antt_core_integration_failures=<n>   lower is better; 0 = all pass.
# FROZEN: never edit this file during a session (start a new segment instead).
set -u
g="/c/Program Files/Git/usr/bin"; [ -d "$g" ] || g="/cygdrive/c/Program Files/Git/usr/bin"
c="/c/Users/ASUS/.cargo/bin"; [ -d "$c" ] || c="/cygdrive/c/Users/ASUS/.cargo/bin"
export PATH="$g:$c:$PATH"
t="/c/Users/ASUS/AppData/Local/Temp"; [ -d "$t" ] || t="/cygdrive/c/Users/ASUS/AppData/Local/Temp"
export TMPDIR="$t"
root="$(cd "$(dirname "$0")/.." && pwd)"
out="$root/.auto/last-antt-core-tests.txt"
: > "$out"
cd "$root/antt" || { echo "measure: no antt directory" >&2; exit 1; }
CARGO_TERM_COLOR=never cargo \
    --config 'source.crates-io.replace-with="ustc"' \
    --config 'source.ustc.registry="sparse+https://mirrors.ustc.edu.cn/crates.io-index/"' \
    test -p antt-core --test antt_core_alone --test antt_core_with_elab --no-fail-fast --locked -- --test-threads=1 >> "$out" 2>&1
rc=$?
lines=$(grep -aE '^test result:' "$out" || true)
if [ -z "$lines" ]; then
    echo "measure: cargo test did not report a result (exit $rc); tail of $out:" >&2
    tail -n 25 "$out" >&2
    exit 1
fi
n=$(printf '%s\n' "$lines" | sed -nE 's/.* ([0-9]+) failed;.*/\1/p' | awk '{s+=$1} END{print s+0}')
if [ "$rc" -ne 0 ] && [ "$n" -eq 0 ]; then n=1; fi
echo "METRIC antt_core_integration_failures=$n"
