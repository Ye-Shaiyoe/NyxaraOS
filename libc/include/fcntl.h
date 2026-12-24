#ifndef NYXARA_FCNTL_H
#define NYXARA_FCNTL_H

#define O_RDONLY 0x000
#define O_WRONLY 0x001
#define O_RDWR   0x002
#define O_CREAT  0x040
#define O_TRUNC  0x200
#define O_APPEND 0x400

int open(const char *path, int flags, ...);

#endif
