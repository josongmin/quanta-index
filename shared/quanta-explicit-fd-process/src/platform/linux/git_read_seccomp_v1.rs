//! Post-fork syscall limits for a pinned Git reader with pipe stdio.
//!
//! Landlock owns filesystem grants. This filter denies the listed kernel IPC
//! channels and separate child processes, while preserving index read threads.

#[cfg(target_arch = "x86_64")]
const AUDIT_ARCH: u32 = 0xc000_003e;
#[cfg(target_arch = "aarch64")]
const AUDIT_ARCH: u32 = 0xc000_00b7;

const SYSCALL_NUMBER: u32 = 0;
const SYSCALL_ARCH: u32 = 4;
const ARG0_LOW: u32 = 16;
const ARG0_HIGH: u32 = 20;
const ARG4_LOW: u32 = 48;
const ARG4_HIGH: u32 = 52;
const X32_SYSCALL_BIT: u32 = 0x4000_0000;

const KILL: u32 = 0x8000_0000;
const ALLOW: u32 = 0x7fff_0000;
const NO_SYSCALL: u32 = 0x0005_0000 | libc::ENOSYS as u32;

const THREAD_REQUIRED: u32 = (libc::CLONE_VM | libc::CLONE_SIGHAND | libc::CLONE_THREAD) as u32;
// musl supplies CLONE_DETACHED to legacy clone. The kernel ignores that bit
// for this syscall, and the same thread-group requirements still apply.
const THREAD_ALLOWED: u32 = THREAD_REQUIRED
    | (libc::CLONE_FS
        | libc::CLONE_FILES
        | libc::CLONE_SYSVSEM
        | libc::CLONE_SETTLS
        | libc::CLONE_PARENT_SETTID
        | libc::CLONE_CHILD_SETTID
        | libc::CLONE_CHILD_CLEARTID
        | libc::CLONE_DETACHED) as u32;

const DENIED: &[libc::c_long] = &[
    libc::SYS_socket,
    libc::SYS_socketpair,
    libc::SYS_bind,
    libc::SYS_listen,
    libc::SYS_connect,
    libc::SYS_accept,
    libc::SYS_accept4,
    libc::SYS_sendto,
    libc::SYS_recvfrom,
    libc::SYS_sendmsg,
    libc::SYS_recvmsg,
    libc::SYS_sendmmsg,
    libc::SYS_recvmmsg,
    libc::SYS_io_uring_setup,
    libc::SYS_io_uring_enter,
    libc::SYS_io_uring_register,
    libc::SYS_shmget,
    libc::SYS_shmat,
    libc::SYS_shmdt,
    libc::SYS_shmctl,
    libc::SYS_semget,
    libc::SYS_semop,
    libc::SYS_semtimedop,
    libc::SYS_semctl,
    libc::SYS_msgget,
    libc::SYS_msgsnd,
    libc::SYS_msgrcv,
    libc::SYS_msgctl,
    libc::SYS_mq_open,
    libc::SYS_mq_unlink,
    libc::SYS_mq_timedsend,
    libc::SYS_mq_timedreceive,
    libc::SYS_mq_notify,
    libc::SYS_mq_getsetattr,
    libc::SYS_ptrace,
    libc::SYS_process_vm_readv,
    libc::SYS_process_vm_writev,
    libc::SYS_pidfd_open,
    libc::SYS_pidfd_getfd,
    libc::SYS_pidfd_send_signal,
    libc::SYS_kill,
    libc::SYS_tkill,
    libc::SYS_tgkill,
    libc::SYS_rt_sigqueueinfo,
    libc::SYS_rt_tgsigqueueinfo,
    libc::SYS_open_by_handle_at,
    libc::SYS_memfd_create,
    libc::SYS_unshare,
    libc::SYS_setns,
    libc::SYS_execve,
    #[cfg(target_arch = "x86_64")]
    libc::SYS_fork,
    #[cfg(target_arch = "x86_64")]
    libc::SYS_vfork,
];

const ABI_LEN: usize = 6;
const CLONE_LEN: usize = 13;
const EXEC_LEN: usize = 15;
const FILTER_LEN: usize = ABI_LEN + DENIED.len() * 2 + CLONE_LEN + EXEC_LEN;

const fn op(code: u16, k: u32) -> libc::sock_filter {
    libc::sock_filter {
        code,
        jt: 0,
        jf: 0,
        k,
    }
}

const fn jump(code: u16, k: u32, jt: u8, jf: u8) -> libc::sock_filter {
    libc::sock_filter { code, jt, jf, k }
}

const LOAD: u16 = 0x20;
const EQ: u16 = 0x15;
const TEST_BITS: u16 = 0x45;
const AND: u16 = 0x54;
const RET: u16 = 0x06;

pub(super) fn filter_v1(executable_fd: libc::c_int) -> [libc::sock_filter; FILTER_LEN] {
    let mut program = [op(RET, KILL); FILTER_LEN];
    let mut offset = 0;
    let mut emit = |instructions: &[libc::sock_filter]| {
        let end = offset + instructions.len();
        program[offset..end].copy_from_slice(instructions);
        offset = end;
    };
    emit(&[
        op(LOAD, SYSCALL_ARCH),
        jump(EQ, AUDIT_ARCH, 1, 0),
        op(RET, KILL),
        op(LOAD, SYSCALL_NUMBER),
        jump(TEST_BITS, X32_SYSCALL_BIT, 0, 1),
        op(RET, KILL),
    ]);
    for syscall in DENIED {
        emit(&[jump(EQ, *syscall as u32, 0, 1), op(RET, KILL)]);
    }
    emit(&[
        // clone3's flags are in user memory. Give libc its legacy fallback;
        // the following gate permits only thread-group clones.
        jump(EQ, libc::SYS_clone3 as u32, 0, 1),
        op(RET, NO_SYSCALL),
        jump(EQ, libc::SYS_clone as u32, 0, 10),
        op(LOAD, ARG0_HIGH),
        jump(EQ, 0, 1, 0),
        op(RET, KILL),
        op(LOAD, ARG0_LOW),
        jump(TEST_BITS, !THREAD_ALLOWED, 0, 1),
        op(RET, KILL),
        op(AND, THREAD_REQUIRED),
        jump(EQ, THREAD_REQUIRED, 0, 1),
        op(RET, ALLOW),
        op(RET, KILL),
    ]);
    emit(&[
        // The launcher enters its sealed image with these FD and flag values.
        // The argument check is not a consumable, one-use exec authorization.
        jump(EQ, libc::SYS_execveat as u32, 0, 13),
        op(LOAD, ARG0_HIGH),
        jump(EQ, 0, 1, 0),
        op(RET, KILL),
        op(LOAD, ARG0_LOW),
        jump(EQ, executable_fd as u32, 1, 0),
        op(RET, KILL),
        op(LOAD, ARG4_HIGH),
        jump(EQ, 0, 1, 0),
        op(RET, KILL),
        op(LOAD, ARG4_LOW),
        jump(EQ, libc::AT_EMPTY_PATH as u32, 1, 0),
        op(RET, KILL),
        op(RET, ALLOW),
        // Other operations remain subject to the kernel and the filesystem ruleset.
        op(RET, ALLOW),
    ]);
    debug_assert_eq!(offset, program.len());
    program
}

#[cfg(test)]
mod tests {
    use super::*;

    fn verdict(
        program: &[libc::sock_filter],
        arch: u32,
        syscall: libc::c_long,
        arg0: u64,
        arg4: u64,
    ) -> u32 {
        let mut pc = 0;
        let mut accumulator = 0;
        loop {
            let item = program[pc];
            pc += 1;
            match item.code {
                LOAD => {
                    accumulator = match item.k {
                        SYSCALL_NUMBER => syscall as u32,
                        SYSCALL_ARCH => arch,
                        ARG0_LOW => arg0 as u32,
                        ARG0_HIGH => (arg0 >> 32) as u32,
                        ARG4_LOW => arg4 as u32,
                        ARG4_HIGH => (arg4 >> 32) as u32,
                        _ => panic!("unexpected seccomp data offset"),
                    };
                }
                EQ => {
                    pc += usize::from(if accumulator == item.k {
                        item.jt
                    } else {
                        item.jf
                    })
                }
                TEST_BITS => {
                    pc += usize::from(if accumulator & item.k != 0 {
                        item.jt
                    } else {
                        item.jf
                    });
                }
                AND => accumulator &= item.k,
                RET => return item.k,
                _ => panic!("unexpected BPF opcode"),
            }
        }
    }

    #[test]
    fn git_read_filter_blocks_kernel_ipc_and_helper_processes_v1() {
        let program = filter_v1(31);
        let decide = |syscall, arg0, arg4| verdict(&program, AUDIT_ARCH, syscall, arg0, arg4);
        for syscall in [libc::SYS_read, libc::SYS_write, libc::SYS_openat] {
            assert_eq!(decide(syscall, 0, 0), ALLOW);
        }
        for syscall in [
            libc::SYS_socket,
            libc::SYS_socketpair,
            libc::SYS_connect,
            libc::SYS_recvmsg,
            libc::SYS_io_uring_setup,
            libc::SYS_shmat,
            libc::SYS_mq_open,
            libc::SYS_ptrace,
            libc::SYS_pidfd_getfd,
            libc::SYS_execve,
        ] {
            assert_eq!(decide(syscall, 0, 0), KILL);
        }
        assert_eq!(verdict(&program, 0, libc::SYS_read, 0, 0), KILL);
        let x32_read = libc::SYS_read | libc::c_long::from(X32_SYSCALL_BIT);
        assert_eq!(decide(x32_read, 0, 0), KILL);

        let thread = (libc::CLONE_VM
            | libc::CLONE_FS
            | libc::CLONE_FILES
            | libc::CLONE_SIGHAND
            | libc::CLONE_THREAD
            | libc::CLONE_SYSVSEM
            | libc::CLONE_SETTLS
            | libc::CLONE_PARENT_SETTID
            | libc::CLONE_CHILD_CLEARTID) as u64;
        assert_eq!(decide(libc::SYS_clone3, 0, 0), NO_SYSCALL);
        assert_eq!(decide(libc::SYS_clone, thread, 0), ALLOW);
        assert_eq!(
            decide(libc::SYS_clone, thread | libc::CLONE_DETACHED as u64, 0),
            ALLOW
        );
        assert_eq!(decide(libc::SYS_clone, 17, 0), KILL);
        assert_eq!(decide(libc::SYS_clone, thread | (1 << 32), 0), KILL);
        assert_eq!(
            decide(libc::SYS_clone, thread | libc::CLONE_NEWNS as u64, 0),
            KILL
        );

        let flags = libc::AT_EMPTY_PATH as u64;
        assert_eq!(decide(libc::SYS_execveat, 31, flags), ALLOW);
        assert_eq!(decide(libc::SYS_execveat, 32, flags), KILL);
        assert_eq!(decide(libc::SYS_execveat, 31, 0), KILL);
        assert_eq!(decide(libc::SYS_execveat, 31, flags | (1 << 32)), KILL);
    }
}
