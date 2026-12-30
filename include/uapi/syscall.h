#ifndef NYXARA_UAPI_SYSCALL_H
#define NYXARA_UAPI_SYSCALL_H

/*
 * NyxaraOS syscall ABI contract (int 0x80).
 * Keep synchronized with rust/src/uapi.rs.
 */

#define NYX_SYSCALL_VECTOR 0x80

#define SYS_EXIT    1
#define SYS_FORK    2
#define SYS_READ    3
#define SYS_WRITE   4
#define SYS_OPEN    5
#define SYS_CLOSE   6
#define SYS_WAITPID 7
#define SYS_EXECVE  11
#define SYS_CHDIR   12
#define SYS_LSEEK   19
#define SYS_GETPID  20
#define SYS_PIPE    42
#define SYS_DUP2    63
#define SYS_STAT        106
#define SYS_FSTAT       108
#define SYS_GETDENTS    141
#define SYS_GETCWD      183
#define SYS_POLL_EVENT  240
#define SYS_CONSOLE_CTL 241
#define SYS_KERNEL_EXEC 242

#endif /* NYXARA_UAPI_SYSCALL_H */
