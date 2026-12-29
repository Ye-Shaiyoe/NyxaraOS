#include <fcntl.h>
#include <string.h>
#include <unistd.h>

static int write_all(int fd, const char *buf, size_t len)
{
    size_t sent = 0;
    while (sent < len) {
        ssize_t n = write(fd, buf + sent, len - sent);
        if (n <= 0) {
            return -1;
        }
        sent += (size_t)n;
    }
    return 0;
}

static int dump_fd(int fd)
{
    char buf[512];
    for (;;) {
        ssize_t n = read(fd, buf, sizeof(buf));
        if (n == 0) {
            return 0;
        }
        if (n < 0) {
            return -1;
        }
        if (write_all(STDOUT_FILENO, buf, (size_t)n) < 0) {
            return -1;
        }
    }
}

static void print_open_error(const char *path)
{
    static const char prefix[] = "cat: cannot open '";
    static const char suffix[] = "'\n";
    write(STDERR_FILENO, prefix, sizeof(prefix) - 1);
    write(STDERR_FILENO, path, strlen(path));
    write(STDERR_FILENO, suffix, sizeof(suffix) - 1);
}

int main(int argc, char **argv, char **envp)
{
    (void)envp;

    if (argc <= 1) {
        return dump_fd(STDIN_FILENO) < 0 ? 1 : 0;
    }

    int status = 0;
    for (int i = 1; i < argc; i++) {
        if (strcmp(argv[i], "-") == 0) {
            if (dump_fd(STDIN_FILENO) < 0) {
                status = 1;
            }
            continue;
        }

        int fd = open(argv[i], O_RDONLY);
        if (fd < 0) {
            print_open_error(argv[i]);
            status = 1;
            continue;
        }

        if (dump_fd(fd) < 0) {
            status = 1;
        }
        close(fd);
    }

    return status;
}
