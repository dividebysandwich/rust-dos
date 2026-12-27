/* PRFINT.EXE: what GetPrivateProfileIntA and GetProfileIntA give for
   values in hexadecimal and other forms. Star Wars: Force Commander's
   setup has `InstallSize1 = 0x07` in its SETUP.INI. The probe writes
   C:\PRFINT\T.INI with one key a value, reads each one, and logs to
   C:\PRFINT\OUT.TXT, ending with "done". Built without the C library
   (build.sh). */
#include <windows.h>

static HANDLE out;
static const char ini[] = "C:\\PRFINT\\T.INI";

static const char *const values[] = {
    "0x07", "0X1F", "0x1a2B", "0x", "0xg", "0x7fffffff", "0x80000000",
    "0xffffffff", "0x100000000", "0x123456789", "-0x10", "+0x10",
    " 0x10", "0x10 ", "\"0x10\"", "'0x10'", "00x10", "x10", "0x 10",
    "0x10abc", "0xABCDEFGH", "010", "0", "07", "12abc", "-5", "+5",
    "- 5", "4294967297", "\t0x10", "0x-1", "0x+1", "1e3", "0b101",
    "0o17", "&H10", "$10", "10h", "1x10", "12x1", "-x10", "--5", "-0x-1",
    "0x1-2", "5-", "x", "-", "0x0x10", "0xx10", "1X", " -5", "- 0x5",
    "-'5'", "'5", "5'", "\"5", "x-5", "0x5x2", "9x", "-12x3", "0xFFFFFFFF0",
    "x1-", "0X-a",
};

/* Read as strings too: what the profile does with quotes. */
static const char *const strings[] = {"\"0x10\"", "'0x10'", "'5", "\"5"};

static void put(const char *s)
{
    DWORD n;
    WriteFile(out, s, lstrlenA(s), &n, NULL);
}

void start(void)
{
    static char text[4096];
    char key[16], line[160];
    int at = 0, i;
    int count = sizeof values / sizeof values[0];
    DWORD n;
    HANDLE f;

    CreateDirectoryA("C:\\PRFINT", NULL);
    out = CreateFileA("C:\\PRFINT\\OUT.TXT", GENERIC_WRITE, 0, NULL,
                      CREATE_ALWAYS, 0, NULL);
    at = wsprintfA(text, "[s]\r\n");
    for (i = 0; i < count; i++)
        at += wsprintfA(text + at, "k%d=%s\r\n", i, values[i]);
    f = CreateFileA(ini, GENERIC_WRITE, 0, NULL, CREATE_ALWAYS, 0, NULL);
    WriteFile(f, text, at, &n, NULL);
    CloseHandle(f);

    for (i = 0; i < count; i++) {
        UINT a, b;
        wsprintfA(key, "k%d", i);
        a = GetPrivateProfileIntA("s", key, 77, ini);
        b = GetPrivateProfileIntA("s", key, -1, ini);
        wsprintfA(line, "GPPI <%s> = %u (default 77), %u (default -1)\r\n",
                  values[i], a, b);
        put(line);
    }

    for (i = 0; i < count; i++) {
        int j;
        char buf[64];
        for (j = 0; j < 4; j++)
            if (lstrcmpA(values[i], strings[j]) == 0)
                break;
        if (j == 4)
            continue;
        wsprintfA(key, "k%d", i);
        lstrcpyA(buf, "untouched");
        GetPrivateProfileStringA("s", key, "dflt", buf, sizeof buf, ini);
        wsprintfA(line, "GPPS <%s> = <%s>\r\n", values[i], buf);
        put(line);
    }

    /* WIN.INI through GetProfileIntA, written with the profile calls. */
    for (i = 0; i < 4; i++) {
        UINT a;
        wsprintfA(key, "k%d", i);
        WriteProfileStringA("prfint", key, values[i]);
        a = GetProfileIntA("prfint", key, 77);
        wsprintfA(line, "GPI <%s> = %u\r\n", values[i], a);
        put(line);
    }
    WriteProfileStringA("prfint", NULL, NULL);
    put("done\r\n");
    CloseHandle(out);
    ExitProcess(0);
}
