#include <string.h>
#include <unistd.h>

int main(int argc, char **argv, char **envp)
{
    (void)envp;

    int newline = 1;
    int start = 1;

    if (argc > 1 && strcmp(argv[1], "-n") == 0) {
        newline = 0;
        start = 2;
    }

    for (int i = start; i < argc; i++) {
        if (i > start) {
            write(STDOUT_FILENO, " ", 1);
        }
        write(STDOUT_FILENO, argv[i], strlen(argv[i]));
    }

    if (newline) {
        write(STDOUT_FILENO, "\n", 1);
    }

    return 0;
}
