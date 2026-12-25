//! Linux: a seccomp filter. Refused calls fail with an error (the plug-in sees "permission
//! denied" and goes on), except that a process started for another CPU mode is ended.
//!
//! Refused: starting programs (`execve`), tracing or reading other processes, signalling other
//! processes, mounting, loading kernel modules and BPF, new namespaces, changing the clock or
//! the identity, and, when strict, every socket that is not local (`AF_UNIX`, which X11, D-Bus
//! and the sound servers use).

use libc::{sock_filter, sock_fprog};

/// `AUDIT_ARCH_*` of the CPU this is built for (`linux/audit.h`).
#[cfg(target_arch = "x86_64")]
const ARCH: Option<u32> = Some(0xC000_003E);
#[cfg(target_arch = "aarch64")]
const ARCH: Option<u32> = Some(0xC000_00B7);
#[cfg(not(any(target_arch = "x86_64", target_arch = "aarch64")))]
const ARCH: Option<u32> = None;

/// Offsets in `struct seccomp_data` (`linux/seccomp.h`), little-endian.
const NR: u32 = 0;
const ARCH_OFFSET: u32 = 4;
const ARG0: u32 = 16;

/// The calls refused whatever their arguments.
fn refused() -> Vec<libc::c_long> {
    let mut list = vec![
        libc::SYS_execve,
        libc::SYS_execveat,
        libc::SYS_ptrace,
        libc::SYS_process_vm_readv,
        libc::SYS_process_vm_writev,
        libc::SYS_mount,
        libc::SYS_umount2,
        libc::SYS_pivot_root,
        libc::SYS_chroot,
        libc::SYS_unshare,
        libc::SYS_setns,
        libc::SYS_reboot,
        libc::SYS_kexec_load,
        libc::SYS_init_module,
        libc::SYS_finit_module,
        libc::SYS_delete_module,
        libc::SYS_bpf,
        libc::SYS_perf_event_open,
        libc::SYS_swapon,
        libc::SYS_swapoff,
        libc::SYS_setuid,
        libc::SYS_setgid,
        libc::SYS_setreuid,
        libc::SYS_setregid,
        libc::SYS_setresuid,
        libc::SYS_setresgid,
        libc::SYS_setgroups,
        libc::SYS_settimeofday,
        libc::SYS_clock_settime,
        libc::SYS_adjtimex,
        libc::SYS_acct,
        libc::SYS_quotactl,
        libc::SYS_keyctl,
        libc::SYS_add_key,
        libc::SYS_request_key,
        libc::SYS_open_by_handle_at,
        libc::SYS_tkill,
    ];
    #[cfg(target_arch = "x86_64")]
    list.extend([libc::SYS_iopl, libc::SYS_ioperm]);
    list
}

const fn statement(code: u32, k: u32) -> sock_filter {
    sock_filter {
        code: code as u16,
        jt: 0,
        jf: 0,
        k,
    }
}

const fn jump(code: u32, k: u32, jt: u8, jf: u8) -> sock_filter {
    sock_filter {
        code: code as u16,
        jt,
        jf,
        k,
    }
}

fn load(offset: u32) -> sock_filter {
    statement(libc::BPF_LD | libc::BPF_W | libc::BPF_ABS, offset)
}

fn give(value: u32) -> sock_filter {
    statement(libc::BPF_RET | libc::BPF_K, value)
}

/// Skips the next instruction unless the loaded value equals `k`.
fn unless_equal_skip(k: u32) -> sock_filter {
    jump(libc::BPF_JMP | libc::BPF_JEQ | libc::BPF_K, k, 0, 1)
}

fn deny(errno: libc::c_int) -> u32 {
    libc::SECCOMP_RET_ERRNO | (errno as u32 & libc::SECCOMP_RET_DATA)
}

/// The filter for a process whose id is `pid`.
fn program(arch: u32, pid: u32, strict: bool) -> Vec<sock_filter> {
    let allow = libc::SECCOMP_RET_ALLOW;
    let mut code = vec![
        load(ARCH_OFFSET),
        jump(libc::BPF_JMP | libc::BPF_JEQ | libc::BPF_K, arch, 1, 0),
        give(libc::SECCOMP_RET_KILL_PROCESS),
        load(NR),
    ];
    // x86_64's x32 calls share the architecture number but set bit 30.
    #[cfg(target_arch = "x86_64")]
    code.extend([
        jump(
            libc::BPF_JMP | libc::BPF_JGE | libc::BPF_K,
            0x4000_0000,
            0,
            1,
        ),
        give(deny(libc::EPERM)),
    ]);
    for call in refused() {
        code.push(unless_equal_skip(call as u32));
        code.push(give(deny(libc::EPERM)));
    }
    // Sockets: local ones only, when strict.
    if strict {
        code.extend([
            jump(
                libc::BPF_JMP | libc::BPF_JEQ | libc::BPF_K,
                libc::SYS_socket as u32,
                0,
                4,
            ),
            load(ARG0),
            jump(
                libc::BPF_JMP | libc::BPF_JEQ | libc::BPF_K,
                libc::AF_UNIX as u32,
                1,
                0,
            ),
            give(deny(libc::EAFNOSUPPORT)),
            give(allow),
        ]);
    }
    // Signals: to this process only (`abort` and threads use `tgkill` on it).
    for call in [libc::SYS_kill, libc::SYS_tgkill] {
        code.extend([
            jump(
                libc::BPF_JMP | libc::BPF_JEQ | libc::BPF_K,
                call as u32,
                0,
                4,
            ),
            load(ARG0),
            jump(libc::BPF_JMP | libc::BPF_JEQ | libc::BPF_K, pid, 1, 0),
            give(deny(libc::EPERM)),
            give(allow),
        ]);
    }
    code.push(give(allow));
    code
}

pub(super) fn apply(strict: bool) -> Result<(), String> {
    let Some(arch) = ARCH else {
        return Err("no seccomp filter for this processor".to_string());
    };
    let mut code = program(arch, std::process::id(), strict);
    let filter = sock_fprog {
        len: code.len() as u16,
        filter: code.as_mut_ptr(),
    };
    // SAFETY: `no_new_privs` takes plain numbers; the filter program lives for the call and the
    // kernel copies it. Failure leaves the process as it was.
    let done = unsafe {
        libc::prctl(libc::PR_SET_NO_NEW_PRIVS, 1, 0, 0, 0) == 0
            && libc::prctl(
                libc::PR_SET_SECCOMP,
                libc::SECCOMP_MODE_FILTER,
                std::ptr::from_ref(&filter),
            ) == 0
    };
    done.then_some(())
        .ok_or_else(|| format!("seccomp: {}", std::io::Error::last_os_error()))
}
