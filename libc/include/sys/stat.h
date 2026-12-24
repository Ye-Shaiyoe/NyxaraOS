#ifndef NYXARA_SYS_STAT_H
#define NYXARA_SYS_STAT_H

#define ST_TYPE_FILE 1u
#define ST_TYPE_DIR  2u
#define ST_TYPE_CHAR 3u
#define ST_TYPE_FIFO 4u

struct stat {
    unsigned int st_type;
    unsigned int st_size;
    unsigned int st_mode;
    unsigned int st_fd;
    unsigned int st_offset;
    unsigned int st_reserved;
};

int stat(const char *path, struct stat *buf);
int fstat(int fd, struct stat *buf);

#endif
