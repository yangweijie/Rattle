#!/usr/bin/env bash
set -u
g="/c/Program Files/Git/usr/bin"; [ -d "$g" ] || g="/cygdrive/c/Program Files/Git/usr/bin"
c="/c/Users/ASUS/.cargo/bin"; [ -d "$c" ] || c="/cygdrive/c/Users/ASUS/.cargo/bin"
export PATH="$g:$c:$PATH"
t="/c/Users/ASUS/AppData/Local/Temp"; [ -d "$t" ] || t="/cygdrive/c/Users/ASUS/AppData/Local/Temp"
export TMPDIR="$t"
root="$(cd "$(dirname "$0")/.." && pwd)"
out="$root/.auto/close-integration.txt"
: > "$out"
cd "$root/antt" || exit 1
run() {
    local profile="$1" test="$2" lim="$3"
    echo "=== $test ($profile) ===" >> "$out"
    CARGO_TERM_COLOR=never timeout "$lim" cargo \
        --config 'source.crates-io.replace-with="ustc"' \
        --config 'source.ustc.registry="sparse+https://mirrors.ustc.edu.cn/crates.io-index/"' \
        test "$profile" --test "$test" --locked -p antt -- --test-threads=1 >> "$out" 2>&1
    echo "rc=$?" >> "$out"
    grep -aE '^test result:' "$out" | tail -n 1 >> "$out" 2>/dev/null || true
}
run "" antt_report 600
run "" search_omega 600
run --release incremental_oracle 3600
echo DONE >> "$out"
