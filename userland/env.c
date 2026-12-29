#include <stdio.h>
#include <stddef.h>

int main(int argc, char **argv, char **envp)
{
    (void)argc;
    (void)argv;

    if (envp == NULL) {
        return 0;
    }

    for (char **item = envp; *item != NULL; item++) {
        puts(*item);
    }

    return 0;
}
