#ifndef NYXARA_UAPI_STAT_H
#define NYXARA_UAPI_STAT_H

/*
 * NyxaraOS stat ABI contract shared between kernel (rust/src/uapi.rs)
 * and userland (libc/include/sys/stat.h).
 */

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

#endif /* NYXARA_UAPI_STAT_H */
