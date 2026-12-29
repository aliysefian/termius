//! No filesystem, no network, no new processes. Landlock denies every file and TCP operation; a seccomp allow-list
//! permits only what copying lines between open descriptors needs, so no socket can be created and nothing executed.
//! Either everything is enforced or [`enter`] fails.

use std::collections::BTreeMap;

use landlock::{Access, AccessFs, AccessNet, CompatLevel, Compatible, Ruleset, RulesetAttr, RulesetStatus, ABI};
use seccompiler::{BpfProgram, SeccompAction, SeccompCmpArgLen, SeccompCmpOp, SeccompCondition, SeccompFilter, SeccompRule};

/// Linux 6.7: the first with Landlock's network rules.
const LANDLOCK: ABI = ABI::V4;

/// Restrict the calling process for good. It must have only one thread: the rules apply per thread.
pub fn enter() -> Result<(), String> {
    let threads = std::fs::read_dir("/proc/self/task").map_err(|e| e.to_string())?.count();
    if threads != 1 {
        return Err(format!("expected one thread, found {threads}"));
    }
    // Not dumpable: other processes of this user cannot attach to it or read its memory.
    // SAFETY: plain prctl calls with integer arguments.
    let ok = unsafe { libc::prctl(libc::PR_SET_DUMPABLE, 0, 0, 0, 0) == 0 && libc::prctl(libc::PR_SET_NO_NEW_PRIVS, 1, 0, 0, 0) == 0 };
    if !ok {
        return Err("prctl failed".into());
    }
    let filter = seccomp().map_err(|e| format!("seccomp: {e}"))?;
    landlock().map_err(|e| format!("Landlock (Linux 6.7 or newer is needed): {e}"))?;
    seccompiler::apply_filter(&filter).map_err(|e| format!("seccomp: {e}"))
}

fn landlock() -> Result<(), String> {
    let status = Ruleset::default()
        .set_compatibility(CompatLevel::HardRequirement)
        .handle_access(AccessFs::from_all(LANDLOCK))
        .and_then(|r| r.handle_access(AccessNet::from_all(LANDLOCK)))
        .and_then(|r| r.create())
        // No rules are added, so everything handled is denied.
        .and_then(|r| r.restrict_self())
        .map_err(|e| e.to_string())?;
    if status.ruleset != RulesetStatus::FullyEnforced {
        return Err("not fully enforced".into());
    }
    Ok(())
}

fn seccomp() -> Result<BpfProgram, seccompiler::BackendError> {
    let mut allow: BTreeMap<i64, Vec<SeccompRule>> = [
        libc::SYS_read,
        libc::SYS_write,
        libc::SYS_readv,
        libc::SYS_writev,
        libc::SYS_recvfrom,
        libc::SYS_close,
        libc::SYS_fcntl,
        libc::SYS_ppoll,
        #[cfg(target_arch = "x86_64")]
        libc::SYS_poll,
        libc::SYS_brk,
        libc::SYS_mmap,
        libc::SYS_munmap,
        libc::SYS_mremap,
        libc::SYS_mprotect,
        libc::SYS_madvise,
        libc::SYS_futex,
        libc::SYS_getrandom,
        libc::SYS_clock_gettime,
        libc::SYS_clock_nanosleep,
        libc::SYS_nanosleep,
        libc::SYS_sched_yield,
        libc::SYS_sigaltstack,
        libc::SYS_rt_sigaction,
        libc::SYS_rt_sigprocmask,
        libc::SYS_rt_sigreturn,
        libc::SYS_restart_syscall,
        libc::SYS_rseq,
        libc::SYS_getpid,
        libc::SYS_gettid,
        libc::SYS_exit,
        libc::SYS_exit_group,
    ]
    .into_iter()
    .map(|call| (call, Vec::new()))
    .collect();
    let only = |arg: u8, width: SeccompCmpArgLen, value: u64| SeccompRule::new(vec![SeccompCondition::new(arg, width, SeccompCmpOp::Eq, value)?]);
    // `send` on the connected socket, never to an address.
    allow.insert(libc::SYS_sendto, vec![only(4, SeccompCmpArgLen::Qword, 0)?]);
    // Aborting after a panic signals this process and no other.
    allow.insert(libc::SYS_tgkill, vec![only(0, SeccompCmpArgLen::Dword, u64::from(std::process::id()))?]);
    let arch = std::env::consts::ARCH.try_into()?;
    SeccompFilter::new(allow, SeccompAction::Errno(libc::EPERM as u32), SeccompAction::Allow, arch)?.try_into()
}
