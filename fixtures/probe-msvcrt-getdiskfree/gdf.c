/* What MSVCRT's _getdiskfree gives on Windows 98 SE: its return, errno,
   _doserrno and the four fields of _diskfree_t, for the current drive,
   C:, a letter with no drive, and numbers past Z:, next to what
   GetDiskFreeSpaceA gives for the same drive. The log is
   C:\GDF\GDF.TXT; its last line is "done". */
#include <windows.h>

struct diskfree {
    unsigned total_clusters;
    unsigned avail_clusters;
    unsigned sectors_per_cluster;
    unsigned bytes_per_sector;
};

__declspec(dllimport) unsigned __cdecl _getdiskfree(unsigned drive,
                                                    struct diskfree *d);
/* _errno and __doserrno are declared by the headers windows.h
   includes. */

static HANDLE out;

/* Each line opens the log, appends and closes it, so a call that ends
   the program leaves the lines before it on the disk. */
static void put(const char *s)
{
    DWORD n;
    out = CreateFileA("C:\\GDF\\GDF.TXT", GENERIC_WRITE, 0, NULL,
                      OPEN_ALWAYS, 0, NULL);
    SetFilePointer(out, 0, NULL, FILE_END);
    WriteFile(out, s, lstrlenA(s), &n, NULL);
    CloseHandle(out);
}

static void gdf(unsigned drive)
{
    char line[200];
    struct diskfree d;
    unsigned r;
    d.total_clusters = d.avail_clusters = 0x55555555;
    d.sectors_per_cluster = d.bytes_per_sector = 0x55555555;
    *_errno() = 0;
    *__doserrno() = 0;
    r = _getdiskfree(drive, &d);
    wsprintfA(line,
              "_getdiskfree(%u) = %u, errno %d, doserrno %lu: total %X, "
              "avail %X, sectors %X, bytes %X\r\n",
              drive, r, *_errno(), *__doserrno(), d.total_clusters,
              d.avail_clusters, d.sectors_per_cluster, d.bytes_per_sector);
    put(line);
}

static void gdfs(const char *root)
{
    char line[200];
    DWORD spc = 0, bps = 0, free = 0, total = 0;
    BOOL ok;
    SetLastError(0);
    ok = GetDiskFreeSpaceA(root, &spc, &bps, &free, &total);
    wsprintfA(line,
              "GetDiskFreeSpaceA(%s) = %d, error %lu: total %lX, avail %lX, "
              "sectors %lX, bytes %lX\r\n",
              root ? root : "NULL", ok, GetLastError(), total, free, spc,
              bps);
    put(line);
}

void start(void)
{
    CreateDirectoryA("C:\\GDF", NULL);
    DeleteFileA("C:\\GDF\\GDF.TXT");
    gdfs(NULL);
    gdf(0);
    gdfs("C:\\");
    gdf(3);
    gdfs("Q:\\");
    gdf(17);
    gdf(26);
    gdf(27);
    gdf(0xFFFFFFFF);
    put("done\r\n");
    ExitProcess(0);
}
