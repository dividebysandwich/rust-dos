/* PRFSAM16.EXE: PRFSAME.EXE's cases through the 16-bit KERNEL's
   WritePrivateProfileString and WriteProfileString. It logs to
   C:\PRFSAME\OUT16.TXT. Built with Open Watcom (build16.cmd). */
#include <windows.h>
#include <dos.h>
#include <stdio.h>
#include <string.h>

static FILE *out;
static char bytes[2048];
static char kept[60000U];
static const char ini[] = "C:\\PRFSAME\\T16.INI";

static void show(const char *name, long at)
{
    FILE *f = fopen(name, "rb");
    size_t n, i;
    if (!f) {
        fprintf(out, "    no file\n");
        return;
    }
    fseek(f, at, SEEK_SET);
    n = fread(bytes, 1, sizeof bytes, f);
    fclose(f);
    fprintf(out, "    %u bytes: ", (unsigned)n);
    for (i = 0; i < n; i++) {
        unsigned char c = bytes[i];
        if (c == '\r')
            fputs("\\r", out);
        else if (c == '\n')
            fputs("\\n", out);
        else if (c < ' ')
            fprintf(out, "\\%02X", c);
        else
            fputc(c, out);
    }
    fputc('\n', out);
}

static void private_file(const char *text, const char *value, int read_only)
{
    FILE *f;
    BOOL r, flush;
    WritePrivateProfileString(NULL, NULL, NULL, ini);
    _dos_setfileattr(ini, _A_NORMAL);
    remove(ini);
    f = fopen(ini, "wb");
    fwrite(text, 1, strlen(text), f);
    fclose(f);
    if (read_only)
        _dos_setfileattr(ini, _A_RDONLY);
    r = WritePrivateProfileString("s", "k", value, ini);
    flush = WritePrivateProfileString(NULL, NULL, NULL, ini);
    fprintf(out, "WritePrivateProfileString [s] k %s%s: %d, flush %d\n", value, read_only ? ", read-only" : "", r, flush);
    show(ini, 0);
}

static void win_ini(const char *text, const char *value)
{
    char name[80];
    FILE *f;
    size_t n;
    BOOL r, flush;
    GetWindowsDirectory(name, 60);
    strcat(name, "\\WIN.INI");
    WriteProfileString(NULL, NULL, NULL);
    f = fopen(name, "rb");
    n = fread(kept, 1, sizeof kept, f);
    fclose(f);
    f = fopen(name, "wb");
    fwrite(kept, 1, n, f);
    fwrite(text, 1, strlen(text), f);
    fclose(f);
    r = WriteProfileString("prfsame", "k", value);
    flush = WriteProfileString(NULL, NULL, NULL);
    fprintf(out, "WriteProfileString [prfsame] k %s: %d, flush %d\n", value, r, flush);
    show(name, (long)n);
    f = fopen(name, "wb");
    fwrite(kept, 1, n, f);
    fclose(f);
}

int PASCAL WinMain(HINSTANCE inst, HINSTANCE prev, LPSTR cmd, int show_as)
{
    static const char tidy[] = "[s]\r\nk=1\r\nl=2\r\n", spaces[] = "[s]\r\nk = 1 \r\nx = 2\r\n";
    int i;
    (void)inst; (void)prev; (void)cmd; (void)show_as;
    SetErrorMode(SEM_FAILCRITICALERRORS);
    out = fopen("C:\\PRFSAME\\OUT16.TXT", "w");
    for (i = 0; i < 2; i++) {
        private_file(tidy, "1", i);
        private_file(spaces, "1", i);
        private_file(spaces, "3", i);
    }
    win_ini("\r\n[prfsame]\r\nk=1\r\n", "1");
    win_ini("\r\n[prfsame]\r\nk = 1 \r\nx = 2\r\n", "1");
    fprintf(out, "done\n");
    fclose(out);
    return 0;
}
