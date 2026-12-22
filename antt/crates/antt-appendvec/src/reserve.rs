// Copyright 2026 Anthropic PBC
// SPDX-License-Identifier: Apache-2.0

//! The reservation under an [`AppendVec`](crate::AppendVec): `cap` bytes of address space
//! mapped `PROT_NONE` — committed nowhere, charged against no overcommit limit in any Linux
//! mode or on macOS — and made readable-writable in chunks, by the writer, as the written
//! prefix approaches the writable frontier. A too-small
//! address-space limit (`ulimit -v`) shows HERE, at reservation, as an error the caller reports
//! and exits on; nothing faults later on that account.
//!
//! On Windows the same reservation is `VirtualAlloc(MEM_RESERVE)` of `PAGE_NOACCESS` pages,
//! committed in chunks with `VirtualAlloc(MEM_COMMIT)`, and released with `VirtualFree`.

use std::ptr::NonNull;
use std::sync::atomic::{AtomicUsize, Ordering};

/// How much of the reservation is made writable at a time. On Unix pages made writable are charged
/// only when written, so one call per 64 MiB written is rare enough; on Windows a commit charges
/// the whole range up front, so the chunk is small enough that a table that writes a little
/// commits a little.
#[cfg(not(windows))]
const CHUNK: usize = 64 << 20;
#[cfg(windows)]
const CHUNK: usize = 1 << 20;

/// True only under Miri (`cargo miri` alone sets `cfg(miri)`), which checks the crate's `unsafe`
/// against Rust's aliasing and memory models (docs/parallelism.md, "Tested how"). Miri models an
/// anonymous mapping only as readable and writable, and has no `mprotect`; so under it a
/// reservation is mapped accessible at once and [`Region::ensure_writable`] only moves the
/// frontier. `false` in every other build, where its two uses fold away — and harmless were it
/// ever true of one.
const MIRI: bool = cfg!(miri);

/// Why a reservation failed.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ReserveError {
    /// `mmap` refused: usually the process's address-space limit (`RLIMIT_AS`, `ulimit -v`) is
    /// below what was asked; `errno` says.
    Refused { bytes: usize, errno: i32 },
    /// `mprotect` refused to make a tier of an interner index writable (its first tier when it
    /// is made, or a later one just before it is first filled): usually the system's commit
    /// limit under strict overcommit accounting, or a memory limit on the process; `errno` says.
    CommitRefused { bytes: usize, errno: i32 },
    /// the sizes asked for overflow the address computations
    TooLarge,
    /// the owner could not put in what it puts into every new reservation: a table was sized too
    /// small, the operating system would not commit the memory, or the owner met another limit of
    /// its own on the way. No function of this crate returns it: the owner does.
    NoRoom,
}

impl std::fmt::Display for ReserveError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match *self {
            ReserveError::Refused { bytes, errno } => {
                if bytes >= 1 << 30 {
                    write!(
                        f,
                        "cannot reserve {:.1} GiB",
                        bytes as f64 / (1u64 << 30) as f64
                    )?;
                } else {
                    write!(f, "cannot reserve {} MiB", bytes.div_ceil(1 << 20))?;
                }
                write!(
                    f,
                    " of address space: {}{}",
                    std::io::Error::from_raw_os_error(errno),
                    if errno == libc::ENOMEM {
                        " — an address-space limit such as ulimit -v is the usual cause"
                    } else {
                        ""
                    }
                )
            }
            ReserveError::CommitRefused { bytes, errno } => write!(
                f,
                "cannot commit {} MiB for an interner index: {} — the system's commit limit under \
                 strict overcommit accounting, or a memory limit on the process, is the usual cause",
                bytes.div_ceil(1 << 20),
                std::io::Error::from_raw_os_error(errno)
            ),
            ReserveError::TooLarge => write!(
                f,
                "a table size does not fit: more than 2147483647 entries (term ids and offsets \
                 are 32-bit), or a byte size that overflows"
            ),
            ReserveError::NoRoom => write!(
                f,
                "there is no room for the kernel's built-in definitions: a table is sized too small, \
                 the operating system would not commit its memory, or the thread's stack budget is \
                 all but spent"
            ),
        }
    }
}

impl std::error::Error for ReserveError {}

/// The process's address-space limit (`RLIMIT_AS`, what `ulimit -v` sets), in bytes, if it
/// has a finite one: what every reservation here counts against. For a caller sizing its
/// reservations to fit (antt's default arena under a limit).
#[cfg(unix)]
pub fn address_space_limit() -> Option<usize> {
    let mut rl = libc::rlimit {
        rlim_cur: 0,
        rlim_max: 0,
    };
    // SAFETY: getrlimit only writes the rlimit struct passed to it; RLIMIT_AS exists on every
    // unix this builds for.
    let rc = unsafe { libc::getrlimit(libc::RLIMIT_AS, &mut rl) };
    if rc != 0 || rl.rlim_cur == libc::RLIM_INFINITY {
        return None;
    }
    usize::try_from(rl.rlim_cur).ok()
}

/// Windows has no per-process address-space rlimit a reservation here would count against (job
/// objects can carry limits, but none are reported), so there is no finite limit to return.
#[cfg(windows)]
pub fn address_space_limit() -> Option<usize> {
    None
}

/// The Win32 virtual-memory calls the reservation uses on Windows, and the constants with them.
#[cfg(windows)]
mod win {
    use std::ffi::c_void;

    pub const MEM_COMMIT: u32 = 0x0000_1000;
    pub const MEM_RESERVE: u32 = 0x0000_2000;
    pub const MEM_RELEASE: u32 = 0x0000_8000;
    pub const PAGE_NOACCESS: u32 = 0x01;
    pub const PAGE_READWRITE: u32 = 0x04;

    /// `SYSTEM_INFO`, whose first field is a union of one `DWORD` and a pair of `WORD`s.
    #[repr(C)]
    pub struct SystemInfo {
        pub dwOemId: u32,
        pub dwPageSize: u32,
        pub lpMinimumApplicationAddress: *mut c_void,
        pub lpMaximumApplicationAddress: *mut c_void,
        pub dwActiveProcessorMask: usize,
        pub dwNumberOfProcessors: u32,
        pub dwProcessorType: u32,
        pub dwAllocationGranularity: u32,
        pub dwProcessorLevel: u16,
        pub dwProcessorRevision: u16,
    }

    #[link(name = "kernel32")]
    unsafe extern "system" {
        pub fn VirtualAlloc(
            address: *mut c_void,
            size: usize,
            allocation_type: u32,
            protect: u32,
        ) -> *mut c_void;
        pub fn VirtualFree(address: *mut c_void, size: usize, free_type: u32) -> i32;
        pub fn GetSystemInfo(info: *mut SystemInfo);
    }
}

/// One anonymous private mapping: `len` bytes (whole pages) from `start`, of which the first
/// `writable` (a multiple of `CHUNK`, or `len`) are `PROT_READ | PROT_WRITE` and the rest
/// `PROT_NONE` (under Miri all of it is accessible: see `MIRI`). Unmapped on drop.
pub(crate) struct Region {
    start: NonNull<u8>,
    len: usize,
    /// bytes from `start` that are readable and writable; only grows; advanced by the one
    /// writer (ensure_writable takes &self because the Region sits in the shared AppendVec, but
    /// only the Writer calls it — a relaxed atomic is enough for its own later reads, and
    /// readers never consult it: they stay below the published length, which is below it)
    writable: AtomicUsize,
}

impl Region {
    /// Reserve `bytes` (rounded up to whole pages) aligned to at least `align`.
    #[cfg(unix)]
    pub(crate) fn reserve(bytes: usize, align: usize) -> Result<Region, ReserveError> {
        let page = page_size();
        assert!(
            align <= page,
            "alignment {align} above the page size {page}: mmap cannot guarantee it"
        );
        // ensure_writable advances the frontier by whole CHUNKs and mprotect wants page-aligned
        // addresses (it returns EINVAL otherwise — every later push would be refused, no UB)
        assert_eq!(CHUNK % page, 0, "CHUNK is not a whole number of pages");
        // at least one page, a whole number of pages
        let len = bytes
            .max(1)
            .checked_add(page - 1)
            .ok_or(ReserveError::TooLarge)?
            / page
            * page;
        // offsets into one allocation must fit an isize (`ptr::add`, `slice::from_raw_parts`); a
        // 64-bit mmap refuses such a size anyway, a 32-bit one might not
        if len > isize::MAX as usize {
            return Err(ReserveError::TooLarge);
        }
        let access = if MIRI {
            libc::PROT_READ | libc::PROT_WRITE
        } else {
            libc::PROT_NONE
        };
        // SAFETY: an anonymous private mapping at an address of the kernel's choosing, with no
        // access rights, so touching it before ensure_writable faults (which is the point) —
        // except under Miri, where it is accessible at once (see MIRI). It aliases nothing. The
        // arguments are valid for mmap(2).
        let p = unsafe {
            libc::mmap(
                std::ptr::null_mut(),
                len,
                access,
                libc::MAP_PRIVATE | libc::MAP_ANONYMOUS,
                -1,
                0,
            )
        };
        if p == libc::MAP_FAILED {
            return Err(ReserveError::Refused {
                bytes: len,
                errno: errno(),
            });
        }
        let start = NonNull::new(p.cast::<u8>()).expect("mmap returned null without MAP_FAILED");
        Ok(Region {
            start,
            len,
            writable: AtomicUsize::new(0),
        })
    }

    /// Reserve `bytes` (rounded up to whole pages) aligned to at least `align`.
    #[cfg(windows)]
    pub(crate) fn reserve(bytes: usize, align: usize) -> Result<Region, ReserveError> {
        let page = page_size();
        assert!(
            align <= page,
            "alignment {align} above the page size {page}: VirtualAlloc cannot guarantee it"
        );
        // ensure_writable advances the frontier by whole CHUNKs and VirtualAlloc wants
        // page-aligned addresses (it refuses others and every later push would be refused, no UB)
        assert_eq!(CHUNK % page, 0, "CHUNK is not a whole number of pages");
        // at least one page, a whole number of pages
        let len = bytes
            .max(1)
            .checked_add(page - 1)
            .ok_or(ReserveError::TooLarge)?
            / page
            * page;
        // offsets into one allocation must fit an isize (`ptr::add`, `slice::from_raw_parts`)
        if len > isize::MAX as usize {
            return Err(ReserveError::TooLarge);
        }
        let access = if MIRI {
            win::PAGE_READWRITE
        } else {
            win::PAGE_NOACCESS
        };
        // SAFETY: a private reservation at an address of the system's choosing, with no access
        // rights, so touching it before ensure_writable faults (which is the point) — except
        // under Miri, where it is accessible at once (see MIRI). It aliases nothing.
        let p = unsafe { win::VirtualAlloc(std::ptr::null_mut(), len, win::MEM_RESERVE, access) };
        if p.is_null() {
            return Err(ReserveError::Refused {
                bytes: len,
                errno: errno(),
            });
        }
        let start = NonNull::new(p.cast::<u8>()).expect("VirtualAlloc returned null without failing");
        Ok(Region {
            start,
            len,
            writable: AtomicUsize::new(0),
        })
    }

    pub(crate) fn start(&self) -> NonNull<u8> {
        self.start
    }

    /// Make at least the first `upto` bytes writable (no-op if they already are). Called by the
    /// one writer before it writes below `upto`. `Err(errno)` if the system will not commit
    /// more (strict overcommit accounting, or a resident-memory limit).
    #[inline]
    pub(crate) fn ensure_writable(&self, upto: usize) -> Result<(), i32> {
        let have = self.writable.load(Ordering::Relaxed);
        if upto <= have {
            return Ok(());
        }
        // (checked only past the early return, which most calls take; that return needs no check, since
        // `have` never exceeds `len`)
        assert!(
            upto <= self.len,
            "asked to make bytes writable past the reservation's end"
        );
        // advance by whole chunks, never past the reservation
        let want = upto.div_ceil(CHUNK).saturating_mul(CHUNK).min(self.len);
        if !MIRI {
            commit_more(self.start, have, want)?;
        }
        self.writable.store(want, Ordering::Relaxed);
        Ok(())
    }

    /// Make at least the first `upto` bytes writable, in whole pages (no-op if they already are).
    /// For the interner indexes, whose tiers grow by factors of sixteen: each tier is committed
    /// when it is first filled, not the whole index when it is made.
    #[inline]
    pub(crate) fn make_writable(&self, upto: usize) -> Result<(), i32> {
        let have = self.writable.load(Ordering::Relaxed);
        if upto <= have {
            return Ok(());
        }
        assert!(
            upto <= self.len,
            "asked to make bytes writable past the reservation's end"
        );
        let page = page_size();
        let want = upto.div_ceil(page).saturating_mul(page).min(self.len);
        if !MIRI {
            commit_more(self.start, have, want)?;
        }
        self.writable.store(want, Ordering::Relaxed);
        Ok(())
    }
}

/// Make the pages `[have, want)` of the reservation at `start` readable and writable, or say
/// why the system refused.
#[cfg(unix)]
fn commit_more(start: NonNull<u8>, have: usize, want: usize) -> Result<(), i32> {
    // SAFETY: [start + have, start + want) lies inside this mapping (want <= len), is
    // page-aligned at both ends (have and want are multiples of CHUNK or equal len, all
    // multiples of the page size), and making our own anonymous pages accessible affects
    // no other memory.
    let r = unsafe {
        libc::mprotect(
            start.as_ptr().add(have).cast(),
            want - have,
            libc::PROT_READ | libc::PROT_WRITE,
        )
    };
    if r != 0 { Err(errno()) } else { Ok(()) }
}

/// Make the pages `[have, want)` of the reservation at `start` readable and writable, or say
/// why the system refused.
#[cfg(windows)]
fn commit_more(start: NonNull<u8>, have: usize, want: usize) -> Result<(), i32> {
    // SAFETY: [start + have, start + want) lies inside this reservation, is page-aligned at
    // both ends (have and want are multiples of CHUNK or equal len, all multiples of the page
    // size), and committing our own reserved pages affects no other memory.
    let r = unsafe {
        win::VirtualAlloc(
            start.as_ptr().add(have).cast(),
            want - have,
            win::MEM_COMMIT,
            win::PAGE_READWRITE,
        )
    };
    if r.is_null() { Err(errno()) } else { Ok(()) }
}

impl Drop for Region {
    fn drop(&mut self) {
        #[cfg(unix)]
        {
            // SAFETY: start/len are exactly the mapping reserve made; it is unmapped once, here,
            // when the last owner (the AppendVec, dropped after every Reader and the Writer, which
            // hold Arcs to it) goes.
            let r = unsafe { libc::munmap(self.start.as_ptr().cast(), self.len) };
            debug_assert_eq!(r, 0, "munmap failed: errno {}", errno());
        }
        #[cfg(windows)]
        {
            // SAFETY: start/len are exactly the reservation reserve made; it is released once,
            // here, when the last owner (the AppendVec, dropped after every Reader and the
            // Writer, which hold Arcs to it) goes. MEM_RELEASE takes a size of zero.
            let r = unsafe { win::VirtualFree(self.start.as_ptr().cast(), 0, win::MEM_RELEASE) };
            debug_assert_ne!(r, 0, "VirtualFree failed: error {}", errno());
        }
    }
}

#[cfg(unix)]
fn page_size() -> usize {
    // SAFETY: sysconf has no preconditions.
    let p = unsafe { libc::sysconf(libc::_SC_PAGESIZE) };
    usize::try_from(p).ok().filter(|&p| p > 0).unwrap_or(4096)
}

#[cfg(windows)]
fn page_size() -> usize {
    let mut info = std::mem::MaybeUninit::<win::SystemInfo>::uninit();
    // SAFETY: GetSystemInfo initializes the struct it is given.
    unsafe { win::GetSystemInfo(info.as_mut_ptr()) };
    // SAFETY: GetSystemInfo initialized it.
    let info = unsafe { info.assume_init() };
    usize::try_from(info.dwPageSize)
        .ok()
        .filter(|&p| p > 0)
        .unwrap_or(4096)
}

fn errno() -> i32 {
    std::io::Error::last_os_error().raw_os_error().unwrap_or(0)
}
