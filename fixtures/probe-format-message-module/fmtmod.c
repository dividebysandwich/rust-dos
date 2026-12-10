/* FMTMOD.EXE: how FormatMessageA reads a module's own message table
   (FORMAT_MESSAGE_FROM_HMODULE), for #3649. The program's message tables
   (msgtable.py) have English (409h), French (40Ch) and German (407h)
   ones; the probe asks for messages in those languages and others, for
   ids that some or none of them have, for a Unicode entry, and with the
   flags a program combines with FROM_HMODULE. Each line gives the
   result, the last error (set to 1234 before each call) and the text,
   with \r, \n and bytes above 7Eh escaped. Writes C:\PRB\FMTMOD.TXT.
   Built without the C runtime (build.cmd). */
#include <windows.h>

#define HM FORMAT_MESSAGE_FROM_HMODULE

static HANDLE log;

static void put(const char *fmt, ...)
{
    char line[1024];
    DWORD w;
    int n;
    va_list ap;
    va_start(ap, fmt);
    n = wvsprintfA(line, fmt, ap);
    va_end(ap);
    SetFilePointer(log, 0, 0, FILE_END);
    WriteFile(log, line, n, &w, 0);
    FlushFileBuffers(log);
}

/* `text` (`n` bytes) with \r, \n and bytes outside 20h-7Eh escaped. */
static void show(const char *text, int n)
{
    char out[600];
    int i, o = 0;
    for (i = 0; i < n && o < 590; i++) {
        unsigned char c = text[i];
        if (c == '\r') {
            out[o++] = '\\';
            out[o++] = 'r';
        } else if (c == '\n') {
            out[o++] = '\\';
            out[o++] = 'n';
        } else if (c < 0x20 || c > 0x7E || c == '\\') {
            o += wsprintfA(out + o, "\\x%02X", c);
        } else {
            out[o++] = c;
        }
    }
    out[o] = 0;
    put(" \"%s\"\r\n", out);
}

static DWORD_PTR args[2];

/* FormatMessageA(flags, source, id, language) into a 200-byte buffer
   that starts as "#####", with the array `args`. */
static void call(const char *what, DWORD flags, void *source, DWORD id, DWORD lang)
{
    char buf[200];
    DWORD r, i;
    for (i = 0; i < sizeof buf; i++)
        buf[i] = '#';
    buf[5] = 0;
    SetLastError(1234);
    r = FormatMessageA(flags | FORMAT_MESSAGE_ARGUMENT_ARRAY, source, id, lang, buf,
                       sizeof buf, (va_list *)args);
    put("%s: ret %u err %u", what, r, GetLastError());
    show(buf, r ? r : lstrlenA(buf));
}

void start(void)
{
    HMODULE self = GetModuleHandleA(0);
    char tiny[8];
    char *alloc = 0;
    DWORD r;

    CreateDirectoryA("C:\\PRB", 0);
    log = CreateFileA("C:\\PRB\\FMTMOD.TXT", GENERIC_WRITE, 0, 0, CREATE_ALWAYS, 0, 0);
    put("GetVersion %08X, user language %04X, system language %04X, thread locale %08X\r\n",
        GetVersion(), GetUserDefaultLangID(), GetSystemDefaultLangID(), GetThreadLocale());
    args[0] = (DWORD_PTR) "pilot";
    args[1] = 42;

    call("id 1 lang 409", HM, self, 1, 0x409);
    call("id 1 lang 40C", HM, self, 1, 0x40C);
    call("id 1 lang 407", HM, self, 1, 0x407);
    call("id 1 lang 0", HM, self, 1, 0);
    call("id 1 lang 9 (English, primary only)", HM, self, 1, 0x9);
    call("id 1 lang 809 (UK English, not in the table)", HM, self, 1, 0x809);
    call("id 1 lang C0C (Canadian French, not in the table)", HM, self, 1, 0xC0C);
    call("id 1 lang 411 (Japanese, not in the table)", HM, self, 1, 0x411);
    call("id 1 lang 400 (user default)", HM, self, 1, 0x400);
    call("id 1 lang 800 (system default)", HM, self, 1, 0x800);
    call("id 2 lang 409 (Unicode entry)", HM, self, 2, 0x409);
    call("id 2 lang 40C (Unicode entry)", HM, self, 2, 0x40C);
    call("id 3 lang 409 (no line end)", HM, self, 3, 0x409);
    call("id 100 lang 409", HM, self, 100, 0x409);
    call("id 100 lang 40C (English table only)", HM, self, 100, 0x40C);
    call("id 100 lang 0 (English table only)", HM, self, 100, 0);
    call("id 2 lang 407 (not in the German table)", HM, self, 2, 0x407);
    call("id 200 lang 0 (French table only)", HM, self, 200, 0);
    call("id 300 lang 0 (German table only)", HM, self, 300, 0);
    call("id 300 lang 7 (German, primary only)", HM, self, 300, 7);
    call("id 99 lang 409 (in no table)", HM, self, 99, 0x409);
    call("id 99 lang 0 (in no table)", HM, self, 99, 0);
    call("id 4 lang 409 (after a block)", HM, self, 4, 0x409);
    call("source NULL id 1 lang 409", HM, 0, 1, 0x409);
    call("source NULL id 2 lang 0", HM, 0, 2, 0);
    call("KERNEL32 id 87 lang 0", HM, GetModuleHandleA("KERNEL32"), 87, 0);
    call("KERNEL32 id 2 lang 0", HM, GetModuleHandleA("KERNEL32"), 2, 0);
    call("USER32 id 87 lang 0", HM, GetModuleHandleA("USER32"), 87, 0);
    call("FROM_HMODULE|FROM_SYSTEM id 1 lang 409", HM | FORMAT_MESSAGE_FROM_SYSTEM, self, 1,
         0x409);
    call("FROM_HMODULE|FROM_SYSTEM id 87 lang 0 (system only)", HM | FORMAT_MESSAGE_FROM_SYSTEM,
         self, 87, 0);
    call("FROM_HMODULE|FROM_SYSTEM id 99 lang 0 (in neither)", HM | FORMAT_MESSAGE_FROM_SYSTEM,
         self, 99, 0);
    call("FROM_HMODULE|FROM_SYSTEM id 100 lang 0", HM | FORMAT_MESSAGE_FROM_SYSTEM, self, 100,
         0);
    call("IGNORE_INSERTS id 1 lang 409", HM | FORMAT_MESSAGE_IGNORE_INSERTS, self, 1, 0x409);
    call("MAX_WIDTH_MASK id 1 lang 409", HM | FORMAT_MESSAGE_MAX_WIDTH_MASK, self, 1, 0x409);
    call("FROM_STRING|FROM_HMODULE id 1 lang 409", HM | FORMAT_MESSAGE_FROM_STRING,
         "string %1\r\n", 1, 0x409);

    SetLastError(1234);
    r = FormatMessageA(HM | FORMAT_MESSAGE_ARGUMENT_ARRAY, self, 1, 0x409, tiny, sizeof tiny,
                       (va_list *)args);
    put("8-byte buffer id 1 lang 409: ret %u err %u\r\n", r, GetLastError());

    SetLastError(1234);
    r = FormatMessageA(HM | FORMAT_MESSAGE_ARGUMENT_ARRAY | FORMAT_MESSAGE_ALLOCATE_BUFFER, self,
                       1, 0x409, (char *)&alloc, 0, (va_list *)args);
    put("ALLOCATE_BUFFER id 1 lang 409: ret %u err %u", r, GetLastError());
    if (alloc) {
        show(alloc, r);
        LocalFree(alloc);
    } else {
        put(" (no buffer)\r\n");
    }

    put("done\r\n");
    CloseHandle(log);
    ExitProcess(0);
}
