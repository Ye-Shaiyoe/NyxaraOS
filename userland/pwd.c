#include <stdio.h>
#include <string.h>
#include <unistd.h>

int main(int argc, char **argv, char **envp)
{
    (void)argc;
    (void)argv;
    (void)envp;

    char cwd[256];
    if (getcwd(cwd, sizeof(cwd)) == NULL) {
        const char err[] = "pwd: failed to get current working directory\n";
        write(STDERR_FILENO, err, sizeof(err) - 1);
        return 1;
    }

    puts(cwd);
    return 0;
}
