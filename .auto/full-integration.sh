#!/usr/bin/env bash
# Full antt integration-test regression: every tests/*.rs target, one at a time, single-threaded.
# Usage: full-integration.sh [start_index] ["release_target1 release_target2 ..."] [log_path] [end_index]
#   start_index (1-based) resumes an interrupted log by truncating it at that target.
#   release_targets are run with `--release` and a 3600 s timeout (e.g. incremental_oracle).
#   A lock file prevents two concurrent runs from colliding on link.exe temp files / the log.
set -u
g="/c/Program Files/Git/usr/bin"; [ -d "$g" ] || g="/cygdrive/c/Program Files/Git/usr/bin"
c="/c/Users/ASUS/.cargo/bin"; [ -d "$c" ] || c="/cygdrive/c/Users/ASUS/.cargo/bin"
export PATH="$g:$c:$PATH"
t="/c/Users/ASUS/AppData/Local/Temp"; [ -d "$t" ] || t="/cygdrive/c/Users/ASUS/AppData/Local/Temp"
export TMPDIR="$t"
# MSVC link.exe reads Windows TMP/TEMP, not MSYS TMPDIR; /tmp makes it try C:\Windows\lnk*.tmp (LNK1104).
wintmp="$(cygpath -w "$t")"
export TMP="$wintmp"
export TEMP="$TMP"
root="$(cd "$(dirname "$0")/.." && pwd)"
out="${3:-$root/.auto/full-integration.txt}"
lock="$root/.auto/.full-integration.lock"
start="${1:-1}"
release_targets=" ${2:-} "
end="${4:-9999}"
if ! mkdir "$lock" 2>/dev/null; then
    echo "full-integration: another run holds $lock" >&2
    exit 1
fi
trap 'rmdir "$lock" 2>/dev/null || true' EXIT
cd "$root/antt" || exit 1
targets="$(ls crates/antt/tests/*.rs | sed 's#.*/##; s#\.rs$##' | grep -v '^common$')"
if [ "$start" -gt 1 ] && [ -f "$out" ]; then
    first="$(printf '%s\n' "$targets" | sed -n "${start}p")"
    line="$(grep -a -n -m1 "^=== $first ===$" "$out" | cut -d: -f1)"
    if [ -n "$line" ]; then
        head -n $((line - 1)) "$out" > "$out.resume" && mv "$out.resume" "$out"
    fi
else
    : > "$out"
fi
# Group redirect: per-command `>> "$out" 2>&1` on `timeout ... env ... cargo` truncates the
# Windows C:/ path on each invocation in this MSYS bash; group redirect keeps all sections.
{
for test in $targets; do
    idx="$(printf '%s\n' "$targets" | grep -n -m1 "^$test$" | cut -d: -f1)"
    if [ "$idx" -lt "$start" ] || [ "$idx" -gt "$end" ]; then continue; fi
    cargo_test="$test"
    [ "$cargo_test" = "report" ] && cargo_test="antt_report"
    profile=""
    limit=1800
    case "$release_targets" in
        *" $test "*) profile="--release"; limit=3600 ;;
    esac
    echo "=== $test ==="
    # MSYS timeout strips TMP/TEMP/TMPDIR from the child environment; link.exe then falls back
    # to C:\Windows\lnk{GUID}.tmp (LNK1104). Re-inject Windows TMP after timeout via env.
    CARGO_TERM_COLOR=never timeout "$limit" env TMP="$wintmp" TEMP="$wintmp" cargo \
        --config 'source.crates-io.replace-with="ustc"' \
        --config 'source.ustc.registry="sparse+https://mirrors.ustc.edu.cn/crates.io-index/"' \
        test $profile --test "$cargo_test" --locked -p antt -- --test-threads=1 2>&1
    rc=$?
    grep -aE '^test result:' "$out" | tail -n 1
    f=$(grep -aE '^test result:' "$out" | tail -n 1 | sed -nE 's/.* ([0-9]+) failed;.*/\1/p')
    [ -z "${f:-}" ] && f=0
    [ "$rc" -ne 0 ] && [ "$f" -eq 0 ] && f=1
    echo "rc=$rc failed=$f"
done
} >> "$out" 2>&1
total="$(grep -a '^rc=' "$out" | sed -nE 's/^rc=[0-9]+ failed=([0-9]+)$/\1/p' | awk '{s+=$1} END {print s+0}')"
echo "TOTAL_FAILURES=$total" >> "$out"
echo DONE >> "$out"
