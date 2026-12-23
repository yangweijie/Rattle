#!/usr/bin/env bash
# Correctness gate for "AnTT builds natively on Windows x86-64" (frozen; run after a passing benchmark).
# The change must stay inside antt/, keep the lockfile (no new deps), keep the unsafe_code
# settings, and add no placeholder panics.
set -u
root="$(cd "$(dirname "$0")/.." && pwd)"
cd "$root" || exit 1
fail=0
changed="$(git diff --name-only HEAD -- . 2>/dev/null || true)"
outside="$(printf '%s\n' "$changed" | grep -v '^antt/' | grep -v '^\.auto/' | grep -v '^$' || true)"
if [ -n "$outside" ]; then
    echo "checks: changed outside antt/: $outside"
    fail=1
fi
untracked="$(git ls-files --others --exclude-standard 2>/dev/null | grep -v '^antt/' | grep -v '^\.auto/' | grep -v '^$' || true)"
if [ -n "$untracked" ]; then
    echo "checks: new files outside antt/: $untracked"
    fail=1
fi
if ! git diff --quiet HEAD -- antt/Cargo.lock 2>/dev/null; then
    echo "checks: antt/Cargo.lock changed (new dependencies are not allowed)"
    fail=1
fi
added="$(git diff -U0 HEAD -- '*.rs' 2>/dev/null | grep '^+' | grep -v '^+++' || true)"
if printf '%s\n' "$added" | grep -qE 'allow\(unsafe_code\)|forbid\(unsafe_code\)'; then
    echo "checks: unsafe_code attribute changed"
    fail=1
fi
if printf '%s\n' "$added" | grep -qE '(todo!|unimplemented!)\('; then
    echo "checks: placeholder panic added (todo!/unimplemented!)"
    fail=1
fi
exit $fail
