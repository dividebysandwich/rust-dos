#include <windows.h>
#include <ver.h>
#include <stdio.h>
#include <string.h>

static FILE *log_file;

typedef struct {
    UINT size;
    UINT sentinel;
} output_size;

static void query(const char *label, UINT flags, LPCSTR name, LPCSTR app,
                  UINT cur_size, UINT dest_size)
{
    char cur[128], dest[128];
    output_size cur_len = {0, 0xabcd};
    output_size dest_len = {0, 0xdcba};
    UINT result;
    cur_len.size = cur_size;
    dest_len.size = dest_size;
    memset(cur, '.', sizeof(cur));
    memset(dest, '.', sizeof(dest));
    cur[sizeof(cur) - 1] = dest[sizeof(dest) - 1] = '\0';
    result = VerFindFile(flags, name, NULL, app, cur, &cur_len.size,
                         dest, &dest_len.size);
    cur[36] = dest[36] = '\0';
    fprintf(log_file, "%s: flags=%u cur=%u/%04x [%s] dest=%u/%04x [%s]\n",
            label, result, cur_len.size, cur_len.sentinel, cur,
            dest_len.size, dest_len.sentinel, dest);
    fflush(log_file);
}

int WINAPI WinMain(HINSTANCE inst, HINSTANCE prev, LPSTR cmd, int show)
{
    (void)inst;
    (void)prev;
    (void)cmd;
    (void)show;
    log_file = fopen("C:\\PRB\\PRB16.TXT", "w");
    if (!log_file)
        return 1;
    query("shared absent", 1, "VFFABS.TMP", "C:\\WINDOWS", 128, 128);
    query("private absent", 0, "VFFABS.TMP", "C:\\WINDOWS", 128, 128);
    query("shared missing app", 1, "VFFABS.TMP", "C:\\VFFABS", 128, 128);
    query("shared null app", 1, "VFFABS.TMP", NULL, 128, 128);
    query("shared short dest", 1, "VFFABS.TMP", "C:\\WINDOWS", 128, 5);
    query("shared short both", 1, "VFFABS.TMP", "C:\\WINDOWS", 0, 5);
    query("shared present", 1, "VER.DLL", "C:\\WINDOWS", 128, 128);

    query("private missing app", 0, "VFFABS.TMP", "C:\\VFFABS", 128, 128);
    query("private null app", 0, "VFFABS.TMP", NULL, 128, 128);
    query("private empty app", 0, "VFFABS.TMP", "", 128, 128);
    query("shared empty app", 1, "VFFABS.TMP", "", 128, 128);
    query("private root app", 0, "VFFABS.TMP", "C:\\", 128, 128);
    query("private slash app", 0, "VFFABS.TMP", "C:/WINDOWS/", 128, 128);
    query("private empty name", 0, "", "C:\\WINDOWS", 128, 128);
    query("private null name", 0, NULL, "C:\\WINDOWS", 128, 128);
    query("private system file, null app", 0, "VER.DLL", NULL, 128, 128);
    query("shared short cur", 1, "VER.DLL", "C:\\WINDOWS", 17, 18);
    query("shared short dest in system", 1, "VER.DLL", "C:\\WINDOWS", 18, 17);

    query("private empty app short cur", 0, "VFFABS.TMP", "", 0, 128);
    fputs("done\n", log_file);
    fclose(log_file);
    return 0;
}
