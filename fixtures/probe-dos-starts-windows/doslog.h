/* log.h's line, from a DOS program. */
#include <dos.h>
#include <fcntl.h>
#include <io.h>
#include <share.h>
#include <stdarg.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

static void logf_(const char *format, ...)
{
    char line[512];
    va_list args;
    int h = -1, i;
    unsigned n;
    va_start(args, format);
    n = vsprintf(line, format, args);
    va_end(args);
    strcpy(line + n, "\r\n");
    for (i = 0; i < 2000 && h < 0; i++)
        if (_dos_open("C:\\WS\\WS.TXT", O_RDWR | SH_DENYNO, &h))
            h = -1;
    if (h < 0)
        return;
    lseek(h, 0, SEEK_END);
    _dos_write(h, line, n + 2, &n);
    _dos_close(h);
}

static unsigned long ticks(void)
{
    return *(volatile unsigned long __far *)MK_FP(0x40, 0x6C);
}
