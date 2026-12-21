# Working with this repository

Rattle is a Rust-like language whose contracts and proofs are written in AnTT, a proof assistant. Neither is Rust, Lean or Agda, so read the matching skill before you write any.

| To write | Read |
|---|---|
| Rattle code, contracts or proofs (`.rt` files, `specs/`, `proofs/`) | [skills/rattle/SKILL.md](skills/rattle/SKILL.md), then the one below |
| AnTT definitions or proofs (`.antt` files) | [skills/antt/SKILL.md](skills/antt/SKILL.md) |

The compiler has to be [built from source](rattle/README.md#building-from-source) first, which takes hours. Check for `rattle/build/rattle` before you start that.

## Local workspace notes (Windows checkout)

- This folder is a clone of `anthropics/rattle` at `3237c149` (single commit, research preview: not maintained, not audited, not accepting contributions). `origin` is the mirror `https://xget.fnthink.top/gh/anthropics/rattle.git`; direct GitHub is ~25 KB/s here, so use the mirror for fetch/clone.
- Rattle verifies against MIR and a formal x86/Linux model; the front end and AnTT are trusted, not verified. Read `rattle/docs/THREAT_MODEL.md` before claiming what a build guarantees.
- Four upstream paths cannot exist on NTFS and are intentionally absent from the working tree (they show as staged deletions `D` in `git status`). They are still in the object store: `git show HEAD:<path>`. Do not restore them or run `git checkout`/`git reset` over the tree. The paths:
  - `antt/crates/antt-refiner/src/con.rs`
  - `antt/mathlib/third_party/mathlib/src/Names/Con.antt`
  - `antt/port/cubical/overrides/Cubical.Hits.Pushout.Properties/pushout_iso*.antt`
  - `antt/third_party/cubical/overrides/Cubical.Hits.Pushout.Properties/pushout_iso*.antt`
- `rattle/build/rattle` does not exist and cannot be built on Windows: the toolchain and its output are x86-64 Linux only (AVX2; the backend emits Linux ELF). Use WSL2 (installed: `Ubuntu`, `Ubuntu-24.04`, `docker-desktop`, all v2) and clone inside the WSL filesystem, not `/mnt/c`. Full bootstrap: `cd rattle && ./bootstrap.sh` — 4–6 h on 12 cores, 32 GiB RAM, ~10 GB disk, while this machine has 31.5 GiB RAM total. AnTT alone builds in ~15 min with 9 GiB: `cd antt && cargo build --release -p antt -p antt-core`.
- The tree is large (~59k files, ~650 MB; most of it `.antt` under `antt/mathlib` and `antt/fixtures`). Full-tree scans (`find`, `du`) are slow on this machine; prefer `git ls-files` / `git grep -- <pathspec>`.
- Layout: `rattle/compiler` (compiler crates), `rattle/library` (`core`, `alloc`, `std`, …), `rattle/logic` (MIR semantics and program logic in AnTT), `rattle/examples` (`exprc`, `zlib`, `ray_tracer`), `rattle/tests` (small verified programs, dialect tests), `antt/` (proof assistant, Rust), `x86-model/` (Lean + AnTT model). Key docs: `rattle/docs/GUIDE.md`, `rattle/docs/REFERENCE.md`, `rattle/docs/THREAT_MODEL.md`, `antt/docs/primer.md`.
- `.serena/` is local tooling config (untracked), not part of the repo.

(Local addition for this Windows checkout; the upstream text above is unchanged, so `git status` shows `AGENTS.md` as modified.)
