// Copyright 2026 Anthropic PBC
// SPDX-License-Identifier: Apache-2.0

//! The process-level system calls that std does not offer safely: an exit status in place of an abort where memory runs out
//! ([`exit_where_memory_ran_out`]), no huge pages ([`no_huge_pages`]), an exit that runs nothing more ([`exit_now`]), and two
//! questions about processes. Each unsafe block carries its safety argument; nothing here touches antt's own data.
#![allow(unsafe_code)]
#![deny(unsafe_op_in_unsafe_fn, clippy::undocumented_unsafe_blocks)]

/// End this process NOW with `code`: no destructors, no atexit handlers, no flushing beyond what
/// the caller did. For a thread that must end the whole process (the watcher of what the process holds).
#[cfg(unix)]
pub fn exit_now(code: u8) -> ! {
    // SAFETY: _exit never returns and touches no Rust state.
    unsafe { libc::_exit(i32::from(code)) }
}

/// End this process NOW with `code` (Windows: `TerminateProcess`, which runs no Rust or CRT
/// cleanup): no destructors, no atexit handlers, no flushing beyond what the caller did.
#[cfg(windows)]
pub fn exit_now(code: u8) -> ! {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetCurrentProcess() -> *mut core::ffi::c_void;
        fn TerminateProcess(process: *mut core::ffi::c_void, code: u32) -> i32;
    }
    // SAFETY: terminating the current process touches no Rust state; the arguments are the
    // current process's pseudo-handle and a plain status code.
    unsafe {
        TerminateProcess(GetCurrentProcess(), u32::from(code));
    }
    // TerminateProcess returns only when it failed; end the process the CRT way then.
    std::process::abort()
}

/// Install `handler` for `sig` (SIG_IGN, SIG_DFL or a function), asserting in debug builds that the
/// kernel accepted it.
#[cfg(unix)]
fn set_signal(sig: libc::c_int, handler: libc::sighandler_t) {
    // SAFETY: signal(2) with a valid disposition; installing one has no memory preconditions
    // (what a HANDLER may do is argued where the handler is defined).
    let previous = unsafe { libc::signal(sig, handler) };
    debug_assert_ne!(previous, libc::SIG_ERR, "signal({sig}) refused");
}

/// From now on, a thread that aborts the process while its `errno` says "out of memory" writes `says` to standard error
/// and ends the process with status `code`, where the process would die of SIGABRT (a shell shows that as 134).
///
/// Where code that cannot go on without memory is refused it (a `Vec` that grows, a `Box`, a `String`), Rust prints
/// "memory allocation of N bytes failed" and aborts. Stable Rust offers no hook there, so the abort's signal is caught.
/// `abort(3)` raises it on the thread that calls it. What tells this abort from another is that thread's `errno`: the
/// system call that refused the allocator memory left ENOMEM there, and between the refusal and the abort Rust as a
/// rule only writes its line. To look at each allocation's result instead can be made exact, and was measured: about one
/// instruction in a hundred more, in every run.
///
/// Any other abort kills the process by the signal, as before: a bug in the program, a SIGABRT sent from outside.
///
/// The test is not exact, either way. It can miss: if Rust's line cannot be written (standard error is closed, or its
/// reader has gone), or Rust prints a backtrace after it (RUST_BACKTRACE is set), or the allocator refuses a size without asking the system, `errno` says something else, and the
/// process dies of the signal as before. And it can take too much: `errno` keeps its value until something else on the
/// thread sets it, so an abort after a refusal that the thread recovered from (a `try_reserve` that failed) is taken
/// for want of memory if nothing has set it in between. Rust's own line above `says`, or its absence, still tells the
/// two apart.
///
/// Forked children inherit the handler, and the forking thread's `errno`. Call it once; a second call changes nothing.
#[cfg(unix)]
pub fn exit_where_memory_ran_out(code: u8, says: &'static str) {
    static ENDS: std::sync::OnceLock<(u8, &'static str)> = std::sync::OnceLock::new();
    if ENDS.set((code, says)).is_err() {
        return;
    }
    extern "C" fn on_abort(_: libc::c_int) {
        // (it reads the calling thread's errno and allocates nothing)
        let refused = std::io::Error::last_os_error().raw_os_error() == Some(libc::ENOMEM);
        if refused && let Some((code, says)) = ENDS.get() {
            // SAFETY: write and _exit are async-signal-safe (OnceLock::get is an acquire load of an initialized
            // cell); `says` is a static string, read for its own length; _exit never returns.
            unsafe {
                libc::write(2, says.as_ptr().cast(), says.len());
                libc::_exit(i32::from(*code));
            }
        }
        // SAFETY: signal and raise are async-signal-safe. The signal takes its default course.
        unsafe {
            libc::signal(libc::SIGABRT, libc::SIG_DFL);
            libc::raise(libc::SIGABRT);
        }
    }
    set_signal(
        libc::SIGABRT,
        on_abort as extern "C" fn(libc::c_int) as libc::sighandler_t,
    );
}

/// On Windows there is no SIGABRT handler that catches the abort Rust's allocator raises when
/// the system refuses memory, so this does nothing; the arguments stay for the callers' sake.
#[cfg(windows)]
pub fn exit_where_memory_ran_out(_code: u8, _says: &'static str) {}

/// From now on the system gives this process no transparent huge pages, even where its allocator asks for them.
/// Children inherit this. Where the system refuses the call, or is not Linux, nothing changes.
pub fn no_huge_pages() {
    #[cfg(target_os = "linux")]
    {
        let (on, unused): (libc::c_ulong, libc::c_ulong) = (1, 0);
        // SAFETY: the call takes and returns plain numbers and touches no memory of ours.
        unsafe { libc::prctl(libc::PR_SET_THP_DISABLE, on, unused, unused, unused) };
    }
}

/// Whether another process group is in the foreground of standard error's terminal.
#[cfg(unix)]
pub fn is_a_background_job() -> bool {
    // SAFETY: both calls take and return plain numbers and touch no memory of ours.
    let (in_front, own) = unsafe { (libc::tcgetpgrp(libc::STDERR_FILENO), libc::getpgrp()) };
    in_front != -1 && in_front != own
}

/// Whether another process group is in the foreground of standard error's terminal. Windows has
/// no POSIX foreground process groups, so progress output is never taken for a background job.
#[cfg(windows)]
pub fn is_a_background_job() -> bool {
    false
}

/// Whether a process with this id exists right now (`kill(pid, 0)`: no signal is sent). A process
/// of another user's counts as existing (EPERM).
#[cfg(unix)]
pub fn pid_alive(pid: u32) -> bool {
    let Ok(pid) = libc::pid_t::try_from(pid) else {
        return false;
    };
    if pid <= 0 {
        return false;
    }
    // SAFETY: kill with signal 0 performs only the existence and permission check.
    let r = unsafe { libc::kill(pid, 0) };
    r == 0 || std::io::Error::last_os_error().raw_os_error() == Some(libc::EPERM)
}

/// Whether a process with this id exists right now (`OpenProcess` with limited query rights: no
/// handle to the process's memory or threads is taken). A process of another user's counts as
/// existing (access denied).
#[cfg(windows)]
pub fn pid_alive(pid: u32) -> bool {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn OpenProcess(access: u32, inherit: i32, pid: u32) -> *mut core::ffi::c_void;
        fn CloseHandle(handle: *mut core::ffi::c_void) -> i32;
        fn GetLastError() -> u32;
        fn GetExitCodeProcess(handle: *mut core::ffi::c_void, code: *mut u32) -> i32;
    }
    const PROCESS_QUERY_LIMITED_INFORMATION: u32 = 0x1000;
    const ERROR_ACCESS_DENIED: u32 = 5;
    const STILL_ACTIVE: u32 = 259;
    if pid == 0 {
        return false;
    }
    // SAFETY: OpenProcess only opens (or fails to open) a handle; a null answer leaves the last
    // error readable, and a non-null answer is closed again.
    unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if !handle.is_null() {
            // (a process that has ended stays openable while a handle to it lives: its exit code tells)
            let mut code: u32 = 0;
            let asked = GetExitCodeProcess(handle, &mut code);
            CloseHandle(handle);
            return asked == 0 || code == STILL_ACTIVE;
        }
        GetLastError() == ERROR_ACCESS_DENIED
    }
}

/// The memory of this process and of the machine, on Windows: the working set and its
/// peak, the committed bytes (`PageFileUsage`), and the physical memory total and
/// available. `None` where the system call fails.
#[cfg(windows)]
pub fn memory() -> Option<(u64, u64, u64, u64, u64)> {
    #[repr(C)]
    struct Counters {
        cb: u32,
        page_fault_count: u32,
        peak_working_set: usize,
        working_set: usize,
        quota_peak_paged_pool: usize,
        quota_paged_pool: usize,
        quota_peak_nonpaged_pool: usize,
        quota_nonpaged_pool: usize,
        pagefile_usage: usize,
        peak_pagefile_usage: usize,
    }
    #[repr(C)]
    struct Status {
        dw_length: u32,
        dw_memory_load: u32,
        total_phys: u64,
        avail_phys: u64,
        total_pagefile: u64,
        avail_pagefile: u64,
        total_virtual: u64,
        avail_virtual: u64,
        avail_extended_virtual: u64,
    }
    #[link(name = "psapi")]
    unsafe extern "system" {
        fn GetProcessMemoryInfo(
            process: *mut core::ffi::c_void,
            counters: *mut Counters,
            size: u32,
        ) -> i32;
    }
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetCurrentProcess() -> *mut core::ffi::c_void;
        fn GlobalMemoryStatusEx(status: *mut Status) -> i32;
    }
    // SAFETY: the two calls only read this process's and the machine's figures; each
    // struct is written by the call, with its size first, and read after the call says
    // it succeeded.
    unsafe {
        let mut counters = Counters {
            cb: core::mem::size_of::<Counters>() as u32,
            page_fault_count: 0,
            peak_working_set: 0,
            working_set: 0,
            quota_peak_paged_pool: 0,
            quota_paged_pool: 0,
            quota_peak_nonpaged_pool: 0,
            quota_nonpaged_pool: 0,
            pagefile_usage: 0,
            peak_pagefile_usage: 0,
        };
        let asked = GetProcessMemoryInfo(
            GetCurrentProcess(),
            &mut counters,
            core::mem::size_of::<Counters>() as u32,
        );
        if asked == 0 {
            return None;
        }
        let mut status = Status {
            dw_length: core::mem::size_of::<Status>() as u32,
            dw_memory_load: 0,
            total_phys: 0,
            avail_phys: 0,
            total_pagefile: 0,
            avail_pagefile: 0,
            total_virtual: 0,
            avail_virtual: 0,
            avail_extended_virtual: 0,
        };
        if GlobalMemoryStatusEx(&mut status) == 0 {
            return None;
        }
        Some((
            counters.working_set as u64,
            counters.peak_working_set as u64,
            counters.pagefile_usage as u64,
            status.total_phys,
            status.avail_phys,
        ))
    }
}

/// This process's resident bytes (`WorkingSetSize`), on Windows.
#[cfg(windows)]
pub fn working_set() -> Option<u64> {
    memory().map(|(working_set, _, _, _, _)| working_set)
}

/// This process's peak resident bytes, on Windows.
#[cfg(windows)]
pub fn peak_working_set() -> Option<u64> {
    memory().map(|(_, peak, _, _, _)| peak)
}

/// The machine's total physical memory, on Windows.
#[cfg(windows)]
pub fn total_phys() -> Option<u64> {
    memory().map(|(_, _, _, total, _)| total)
}

/// The machine's available physical memory, on Windows.
#[cfg(windows)]
pub fn avail_phys() -> Option<u64> {
    memory().map(|(_, _, _, _, avail)| avail)
}

