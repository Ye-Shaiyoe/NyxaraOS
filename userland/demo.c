#include <errno.h>
#include <fcntl.h>
#include <stdio.h>
#include <string.h>
#include <sys/stat.h>
#include <unistd.h>

static int cow_global = 111;

static void fail(const char *msg)
{
    static const char prefix[] = "demo FAIL: ";
    write(STDERR_FILENO, prefix, sizeof(prefix) - 1);
    write(STDERR_FILENO, msg, strlen(msg));
    write(STDERR_FILENO, "\n", 1);
    _exit(1);
}

#define CHECK(cond, msg) do { if (!(cond)) fail(msg); } while (0)

static int env_contains(char **envp, const char *prefix)
{
    size_t len = strlen(prefix);
    for (char **item = envp; *item != NULL; item++) {
        if (strncmp(*item, prefix, len) == 0) {
            return 1;
        }
    }
    return 0;
}

static int exec_child_mode(int argc, char **argv, char **envp)
{
    CHECK(argc == 3, "--exec-child argc");
    CHECK(strcmp(argv[0], "demo") == 0, "--exec-child argv[0]");
    CHECK(strcmp(argv[1], "--exec-child") == 0, "--exec-child argv[1]");
    CHECK(strcmp(argv[2], "from-exec") == 0, "--exec-child argv[2]");
    CHECK(env_contains(envp, "PWD="), "--exec-child envp");
    puts("demo: execve argv/envp OK");
    return 0;
}

int main(int argc, char **argv, char **envp)
{
    if (argc >= 2 && strcmp(argv[1], "--exec-child") == 0) {
        return exec_child_mode(argc, argv, envp);
    }

    CHECK(argc == 3, "usage: run demo alpha beta");
    CHECK(strcmp(argv[0], "demo") == 0, "argv[0]");
    CHECK(strcmp(argv[1], "alpha") == 0, "argv[1]");
    CHECK(strcmp(argv[2], "beta") == 0, "argv[2]");
    CHECK(env_contains(envp, "PWD="), "envp PWD");
    puts("demo: argv/envp OK");

    char cwd[128];
    char cwd_now[128];
    CHECK(getcwd(cwd, sizeof(cwd)) == cwd, "getcwd initial");
    CHECK(cwd[0] == '/', "getcwd absolute");
    CHECK(chdir("/tmp") == 0, "chdir /tmp");
    CHECK(getcwd(cwd_now, sizeof(cwd_now)) == cwd_now, "getcwd /tmp");
    CHECK(strcmp(cwd_now, "/tmp") == 0, "cwd is /tmp");
    CHECK(getcwd(cwd_now, 2) == NULL && errno == ERANGE, "getcwd ERANGE");
    puts("demo: chdir/getcwd OK");

    struct stat st;
    CHECK(stat("/", &st) == 0 && st.st_type == ST_TYPE_DIR, "stat /");
    CHECK(stat("/motd", &st) == 0 && st.st_type == ST_TYPE_FILE && st.st_size > 0,
          "stat /motd");
    CHECK(fstat(STDOUT_FILENO, &st) == 0 && st.st_type == ST_TYPE_CHAR, "fstat stdout");
    CHECK(lseek(STDOUT_FILENO, 0, SEEK_SET) == -1 && errno == ESPIPE, "lseek stdout");

    int fd = open("demo_file.txt", O_CREAT | O_RDWR | O_TRUNC);
    CHECK(fd >= 3, "open create");
    const char text[] = "hello-nyxara";
    size_t text_len = strlen(text);
    CHECK(write(fd, text, text_len) == (ssize_t)text_len, "write file");
    CHECK(lseek(fd, 0, SEEK_SET) == 0, "lseek set");
    char buf[32];
    CHECK(read(fd, buf, sizeof(buf)) == (ssize_t)text_len, "read file");
    CHECK(memcmp(buf, text, text_len) == 0, "read content");
    CHECK(lseek(fd, -1, SEEK_SET) == -1 && errno == EINVAL, "lseek negative");
    CHECK(lseek(fd, 2, SEEK_SET) == 2, "lseek 2");
    CHECK(read(fd, buf, 4) == 4 && memcmp(buf, "llo-", 4) == 0, "read offset");
    CHECK(lseek(fd, 0, SEEK_END) == (off_t)text_len, "lseek end");
    CHECK(write(fd, "!", 1) == 1, "append char");
    CHECK(lseek(fd, -1, SEEK_END) == (off_t)text_len, "lseek end -1");
    CHECK(read(fd, buf, 1) == 1 && buf[0] == '!', "read last");
    CHECK(fstat(fd, &st) == 0, "fstat file");
    CHECK(st.st_type == ST_TYPE_FILE && st.st_size == text_len + 1 &&
          st.st_offset == text_len + 1, "fstat fields");
    CHECK(close(fd) == 0, "close file");
    CHECK(close(fd) == -1 && errno == EBADF, "double close");
    CHECK(stat("demo_file.txt", &st) == 0 && st.st_type == ST_TYPE_FILE &&
          st.st_size == text_len + 1, "stat relative file");

    fd = open("demo_file.txt", O_WRONLY | O_APPEND);
    CHECK(fd >= 3, "open append");
    CHECK(write(fd, "END", 3) == 3, "write append");
    CHECK(close(fd) == 0, "close append write");

    fd = open("demo_file.txt", O_RDONLY);
    CHECK(fd >= 3, "open readback");
    memset(buf, 0, sizeof(buf));
    CHECK(read(fd, buf, sizeof(buf)) == (ssize_t)(text_len + 4), "readback len");
    CHECK(memcmp(buf, "hello-nyxara!", text_len + 1) == 0, "readback body");
    CHECK(memcmp(buf + text_len + 1, "END", 3) == 0, "readback append");
    CHECK(close(fd) == 0, "close readback");

    CHECK(open("demo_missing", O_RDONLY) == -1 && errno == ENOENT, "open ENOENT");
    CHECK(open(".", O_RDONLY) == -1 && errno == EISDIR, "open EISDIR");
    puts("demo: open/read/write/lseek/stat OK");

    int p[2];
    CHECK(pipe(p) == 0 && p[0] >= 3 && p[1] >= 3 && p[0] != p[1], "pipe");
    CHECK(write(p[1], "pipe-data", 9) == 9, "pipe write");
    CHECK(fstat(p[0], &st) == 0 && st.st_type == ST_TYPE_FIFO && st.st_size == 9,
          "fstat pipe");
    CHECK(dup2(p[0], 11) == 11, "dup2 pipe");
    CHECK(close(p[0]) == 0, "close pipe read orig");
    char pbuf[16];
    CHECK(read(11, pbuf, sizeof(pbuf)) == 9 && memcmp(pbuf, "pipe-data", 9) == 0,
          "pipe read dup");
    CHECK(close(p[1]) == 0, "close pipe writer");
    CHECK(read(11, pbuf, 1) == 0, "pipe EOF");
    CHECK(close(11) == 0, "close dup fd");
    puts("demo: pipe/dup2 OK");

    cow_global = 111;
    int cow_stack = 222;
    char cow_buf[32] = "parent-buffer";
    pid_t child = fork();
    CHECK(child >= 0, "fork failed");
    if (child == 0) {
        char cwd_buf[64];
        cow_global = 333;
        cow_stack = 444;
        if (getcwd(cwd_buf, sizeof(cwd_buf)) != cwd_buf || cwd_buf[0] != '/') {
            _exit(98);
        }
        if (getcwd(cow_buf, sizeof(cow_buf)) != cow_buf || cow_buf[0] != '/') {
            _exit(99);
        }
        if (strcmp(cow_buf, "parent-buffer") == 0) {
            _exit(100);
        }
        if (getpid() <= 1) {
            _exit(101);
        }
        puts("demo: fork child updated memory");
        _exit(7);
    }
    int status = -1;
    CHECK(waitpid(child, &status, 0) == child, "waitpid child");
    CHECK(status == 7, "fork child status");
    CHECK(cow_global == 111, "fork COW global");
    CHECK(cow_stack == 222, "fork COW stack");
    CHECK(strcmp(cow_buf, "parent-buffer") == 0, "fork COW syscall buffer");
    puts("demo: fork/COW/waitpid OK");

    int sharefd = open("fd_share.txt", O_CREAT | O_RDWR | O_TRUNC);
    CHECK(sharefd >= 3, "open share fd");
    CHECK(write(sharefd, "abcdef", 6) == 6, "write share fd");
    CHECK(lseek(sharefd, 0, SEEK_SET) == 0, "rewind share fd");
    char two[3];
    CHECK(read(sharefd, two, 2) == 2 && memcmp(two, "ab", 2) == 0, "parent read ab");
    pid_t fd_child = fork();
    CHECK(fd_child >= 0, "fork fd child");
    if (fd_child == 0) {
        char half[3];
        if (read(sharefd, half, 2) != 2 || memcmp(half, "cd", 2) != 0) {
            _exit(41);
        }
        _exit(0);
    }
    status = -1;
    CHECK(waitpid(fd_child, &status, 0) == fd_child, "waitpid fd child");
    CHECK(status == 0, "fd child status");
    CHECK(read(sharefd, two, 2) == 2 && memcmp(two, "ef", 2) == 0,
          "shared fd offset after fork");
    CHECK(close(sharefd) == 0, "close share fd");
    puts("demo: fork fd inherit/shared offset OK");

    char *exec_argv[] = {"demo", "--exec-child", "from-exec", NULL};
    pid_t exec_pid = fork();
    CHECK(exec_pid >= 0, "fork exec failed");
    if (exec_pid == 0) {
        execve("/bin/demo", exec_argv, envp);
        fail("execve returned");
    }
    status = -1;
    CHECK(waitpid(exec_pid, &status, 0) == exec_pid, "waitpid exec");
    CHECK(status == 0, "exec child status");
    puts("demo: execve OK");

    CHECK(chdir(cwd) == 0, "chdir restore");
    CHECK(getcwd(cwd_now, sizeof(cwd_now)) == cwd_now && strcmp(cwd_now, cwd) == 0,
          "getcwd restore");
    puts("demo: ALL PASSED");
    return 0;
}
