#ifndef NYXARA_SYS_STAT_H
#define NYXARA_SYS_STAT_H

#include <uapi/stat.h>

int stat(const char *path, struct stat *buf);
int fstat(int fd, struct stat *buf);

#endif
