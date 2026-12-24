#include <stdio.h>
#include <string.h>
#include <unistd.h>

int putchar(int c)
{
    unsigned char ch = (unsigned char)c;
    return write(STDOUT_FILENO, &ch, 1) == 1 ? (int)ch : EOF;
}

int puts(const char *s)
{
    size_t len = strlen(s);
    if (write(STDOUT_FILENO, s, len) != (ssize_t)len) {
        return EOF;
    }
    if (write(STDOUT_FILENO, "\n", 1) != 1) {
        return EOF;
    }
    return 0;
}
