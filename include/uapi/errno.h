#ifndef NYXARA_UAPI_ERRNO_H
#define NYXARA_UAPI_ERRNO_H

/*
 * NyxaraOS errno codes (positive values; kernel returns negated codes).
 * Keep synchronized with rust/src/uapi.rs.
 */

#define EPERM        1
#define ENOENT       2
#define E2BIG        7
#define ENOEXEC      8
#define EBADF        9
#define ECHILD       10
#define EAGAIN       11
#define ENOMEM       12
#define EFAULT       14
#define EBUSY        16
#define EEXIST       17
#define ENOTDIR      20
#define EISDIR       21
#define EINVAL       22
#define ENFILE       23
#define EMFILE       24
#define ESPIPE       29
#define EPIPE        32
#define ERANGE       34
#define ENAMETOOLONG 36
#define ENOSYS       38
#define ENOTEMPTY    39

#endif /* NYXARA_UAPI_ERRNO_H */
