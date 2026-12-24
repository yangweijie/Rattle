#!/usr/bin/env bash
# Autoresearch benchmark for "AnTT runs natively on Windows x86-64": --process-memory on Windows.
# Runs cli_process_memory and cli_report_project single-threaded; counts failed tests,
# and counts a coverage gap (cli_process_memory with no tests on Windows) as one failure.
# Prints: METRIC process_memory_failures=<n>   lower is better; 0 = all pass.
# FROZEN: never edit this file during a session (start a new segment instead).
set -u
g="/c/Program Files/Git/usr/bin"; [ -d "$g" ] || g="/cygdrive/c/Program Files/Git/usr/bin"
c="/c/Users/ASUS/.cargo/bin"; [ -d "$c" ] || c="/cygdrive/c/Users/ASUS/.cargo/bin"
export PATH="$g:$c:$PATH"
t="/c/Users/ASUS/AppData/Local/Temp"; [ -d "$t" ] || t="/cygdrive/c/Users/ASUS/AppData/Local/Temp"
export TMPDIR="$t"
root="$(cd "$(dirname "$0")/.." && pwd)"
out="$root/.auto/last-process-memory-tests.txt"
: > "$out"
cd "$root/antt" || { echo "measure: no antt directory" >&2; exit 1; }
n=0
for test in cli_process_memory cli_report_project; do
    echo "=== $test ===" >> "$out"
    CARGO_TERM_COLOR=never cargo \
        --config 'source.crates-io.replace-with="ustc"' \
        --config 'source.ustc.registry="sparse+https://mirrors.ustc.edu.cn/crates.io-index/"' \
        test --test "$test" --locked -p antt -- --test-threads=1 >> "$out" 2>&1
    rc=$?
    line=$(grep -aE '^test result:' "$out" | tail -n 1)
    if [ -z "$line" ]; then
        echo "measure: cargo test did not report a result for $test (exit $rc); tail of $out:" >&2
        tail -n 25 "$out" >&2
        n=$((n + 1))
        continue
    fi
    f=$(printf '%s\n' "$line" | sed -nE 's/.* ([0-9]+) failed;.*/\1/p')
    p=$(printf '%s\n' "$line" | sed -nE 's/.* ([0-9]+) passed;.*/\1/p')
    if [ "${f:-0}" -ne 0 ]; then n=$((n + f)); fi
    if [ "${p:-0}" -eq 0 ]; then n=$((n + 1)); fi
done
echo "METRIC process_memory_failures=$n"
