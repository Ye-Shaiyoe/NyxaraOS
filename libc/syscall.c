#include <errno.h>
#include <fcntl.h>
#include <sys/stat.h>
#include <unistd.h>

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
#define SYS_STAT    106
#define SYS_FSTAT   108
#define SYS_GETCWD  183

int errno;

static int syscall3(int number, int arg1, int arg2, int arg3)
{
    int ret;
    __asm__ volatile(
        "int $0x80"
        : "=a"(ret)
        : "a"(number), "b"(arg1), "c"(arg2), "d"(arg3)
        : "memory"
    );
    return ret;
}

static int checked(int ret)
{
    if (ret < 0) {
        errno = -ret;
        return -1;
    }
    return ret;
}

ssize_t read(int fd, void *buf, size_t count)
{
    return checked(syscall3(SYS_READ, fd, (int)buf, (int)count));
}

ssize_t write(int fd, const void *buf, size_t count)
{
    return checked(syscall3(SYS_WRITE, fd, (int)buf, (int)count));
}

int open(const char *path, int flags, ...)
{
    return checked(syscall3(SYS_OPEN, (int)path, flags, 0));
}

int close(int fd)
{
    return checked(syscall3(SYS_CLOSE, fd, 0, 0));
}

pid_t fork(void)
{
    return checked(syscall3(SYS_FORK, 0, 0, 0));
}

pid_t waitpid(pid_t pid, int *status, int options)
{
    return checked(syscall3(SYS_WAITPID, pid, (int)status, options));
}

int execve(const char *path, char *const argv[], char *const envp[])
{
    return checked(syscall3(SYS_EXECVE, (int)path, (int)argv, (int)envp));
}

pid_t getpid(void)
{
    return checked(syscall3(SYS_GETPID, 0, 0, 0));
}

int pipe(int fds[2])
{
    return checked(syscall3(SYS_PIPE, (int)fds, 0, 0));
}

int dup2(int oldfd, int newfd)
{
    return checked(syscall3(SYS_DUP2, oldfd, newfd, 0));
}

off_t lseek(int fd, off_t offset, int whence)
{
    return checked(syscall3(SYS_LSEEK, fd, offset, whence));
}

int chdir(const char *path)
{
    return checked(syscall3(SYS_CHDIR, (int)path, 0, 0));
}

char *getcwd(char *buf, size_t size)
{
    int ret = syscall3(SYS_GETCWD, (int)buf, (int)size, 0);
    if (ret < 0) {
        errno = -ret;
        return NULL;
    }
    return buf;
}

int stat(const char *path, struct stat *buf)
{
    return checked(syscall3(SYS_STAT, (int)path, (int)buf, 0));
}

int fstat(int fd, struct stat *buf)
{
    return checked(syscall3(SYS_FSTAT, fd, (int)buf, 0));
}

void _exit(int status)
{
    for (;;) {
        syscall3(SYS_EXIT, status, 0, 0);
    }
}

void exit(int status)
{
    _exit(status);
}
