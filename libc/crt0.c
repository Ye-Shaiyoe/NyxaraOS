#include <stdlib.h>

char **environ;

extern int main(int argc, char **argv, char **envp);

void __libc_start(int argc, char **argv, char **envp)
{
    environ = envp;
    exit(main(argc, argv, envp));
}
