#include <stdio.h>
#include <string.h>
#include <unistd.h>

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

int main(int argc, char **argv, char **envp)
{
    (void)envp;

    const char greeting[] = "Hello from NyxaraOS userland (pid=";
    write(STDOUT_FILENO, greeting, sizeof(greeting) - 1);
    write_u32((unsigned int)getpid());
    puts(")");

    if (argc > 1) {
        const char label[] = "Args:";
        write(STDOUT_FILENO, label, sizeof(label) - 1);
        for (int i = 1; i < argc; i++) {
            write(STDOUT_FILENO, " ", 1);
            write(STDOUT_FILENO, argv[i], strlen(argv[i]));
        }
        write(STDOUT_FILENO, "\n", 1);
    }

    return 0;
}
