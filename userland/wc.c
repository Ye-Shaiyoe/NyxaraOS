#include <fcntl.h>
#include <string.h>
#include <unistd.h>

static int is_space(unsigned char c)
{
    return c == ' ' || c == '\t' || c == '\n' || c == '\r' || c == '\v' || c == '\f';
}

static void write_u32(unsigned int val)
{
    char buf[12];
    size_t i = sizeof(buf);
    if (val == 0) {
        write(STDOUT_FILENO, "0", 1);
        return;
    }
    while (val > 0 && i > 0) {
        buf[--i] = (char)('0' + (val % 10));
        val /= 10;
    }
    write(STDOUT_FILENO, buf + i, sizeof(buf) - i);
}

static void print_counts(unsigned int lines, unsigned int words, unsigned int bytes, const char *label)
{
    write_u32(lines);
    write(STDOUT_FILENO, " ", 1);
    write_u32(words);
    write(STDOUT_FILENO, " ", 1);
    write_u32(bytes);
    if (label != NULL) {
        write(STDOUT_FILENO, " ", 1);
        write(STDOUT_FILENO, label, strlen(label));
    }
    write(STDOUT_FILENO, "\n", 1);
}

static int count_fd(int fd, unsigned int *out_lines, unsigned int *out_words, unsigned int *out_bytes)
{
    char buf[512];
    unsigned int lines = 0;
    unsigned int words = 0;
    unsigned int bytes = 0;
    int in_word = 0;

    for (;;) {
        ssize_t n = read(fd, buf, sizeof(buf));
        if (n == 0) {
            break;
        }
        if (n < 0) {
            return -1;
        }
        for (ssize_t i = 0; i < n; i++) {
            unsigned char c = (unsigned char)buf[i];
            bytes++;
            if (c == '\n') {
                lines++;
            }
            if (is_space(c)) {
                in_word = 0;
            } else if (!in_word) {
                in_word = 1;
                words++;
            }
        }
    }

    *out_lines = lines;
    *out_words = words;
    *out_bytes = bytes;
    return 0;
}

int main(int argc, char **argv, char **envp)
{
    (void)envp;

    if (argc <= 1) {
        unsigned int l = 0, w = 0, b = 0;
        if (count_fd(STDIN_FILENO, &l, &w, &b) < 0) {
            return 1;
        }
        print_counts(l, w, b, NULL);
        return 0;
    }

    unsigned int total_l = 0, total_w = 0, total_b = 0;
    int status = 0;
    int opened_any = 0;

    for (int i = 1; i < argc; i++) {
        int fd = open(argv[i], O_RDONLY);
        if (fd < 0) {
            static const char prefix[] = "wc: cannot open '";
            static const char suffix[] = "'\n";
            write(STDERR_FILENO, prefix, sizeof(prefix) - 1);
            write(STDERR_FILENO, argv[i], strlen(argv[i]));
            write(STDERR_FILENO, suffix, sizeof(suffix) - 1);
            status = 1;
            continue;
        }

        unsigned int l = 0, w = 0, b = 0;
        if (count_fd(fd, &l, &w, &b) < 0) {
            status = 1;
        } else {
            print_counts(l, w, b, argv[i]);
            total_l += l;
            total_w += w;
            total_b += b;
            opened_any++;
        }
        close(fd);
    }

    if (argc > 2 && opened_any > 1) {
        print_counts(total_l, total_w, total_b, "total");
    }

    return status;
}
