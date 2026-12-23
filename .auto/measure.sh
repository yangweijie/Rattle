#!/usr/bin/env bash
# Autoresearch benchmark for "AnTT runs natively on Windows x86-64": elab deep long-numeral goal test.
# Runs tests::deep::a_goal_with_a_long_numeral_is_read_in_a_loop single-threaded; counts failed tests.
# Prints: METRIC deep_failures=<n>   lower is better; 0 = all pass.
# FROZEN: never edit this file during a session (start a new segment instead).
set -u
g="/c/Program Files/Git/usr/bin"; [ -d "$g" ] || g="/cygdrive/c/Program Files/Git/usr/bin"
c="/c/Users/ASUS/.cargo/bin"; [ -d "$c" ] || c="/cygdrive/c/Users/ASUS/.cargo/bin"
export PATH="$g:$c:$PATH"
t="/c/Users/ASUS/AppData/Local/Temp"; [ -d "$t" ] || t="/cygdrive/c/Users/ASUS/AppData/Local/Temp"
export TMPDIR="$t"
root="$(cd "$(dirname "$0")/.." && pwd)"
out="$root/.auto/last-deep-tests.txt"
: > "$out"
cd "$root/antt" || { echo "measure: no antt directory" >&2; exit 1; }
CARGO_TERM_COLOR=never cargo \
    --config 'source.crates-io.replace-with="ustc"' \
    --config 'source.ustc.registry="sparse+https://mirrors.ustc.edu.cn/crates.io-index/"' \
    test --lib -p antt-elab --locked -- tests::deep::a_goal_with_a_long_numeral_is_read_in_a_loop --exact --test-threads=1 >> "$out" 2>&1
rc=$?
line=$(grep -aE '^test result:' "$out" | tail -n 1)
if [ -z "$line" ]; then
    echo "measure: cargo test did not report a result (exit $rc); tail of $out:" >&2
    tail -n 25 "$out" >&2
    exit 1
fi
f=$(printf '%s\n' "$line" | sed -nE 's/.* ([0-9]+) failed;.*/\1/p')
n=${f:-0}
if [ "$rc" -ne 0 ] && [ "$n" -eq 0 ]; then n=1; fi
echo "METRIC deep_failures=$n"
