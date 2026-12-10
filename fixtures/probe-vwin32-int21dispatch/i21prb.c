/* I21PRB.EXE: what Windows 98 SE's VWIN32 does for Int21Dispatch,
   VxDCall0(002A0010h, EAX, ECX), DOS's INT 21h for a Win32 program.
   Battle Isle: The Andosia War's protection calls it with AX=5200h.
   Writes I21PRB.TXT next to itself. Built without the C runtime
   (build.cmd). */
#include <windows.h>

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
    WriteFile(log, line, n, &w, 0);
    FlushFileBuffers(log);
}

static FARPROC vxdcall0;

/* The registers before and after a call. */
static DWORD in_eax, in_ebx, in_ecx, in_edx, in_esi, in_edi;
static DWORD out_eax, out_ebx, out_ecx, out_edx, out_esi, out_edi;
static DWORD out_flags, out_esp_diff, saved_esp;
static WORD out_ds, out_es;

static void call21(void)
{
    __asm {
        pushad
        mov ebx, in_ebx
        mov edx, in_edx
        mov esi, in_esi
        mov edi, in_edi
        mov saved_esp, esp
        push in_ecx
        push in_eax
        push 002A0010h
        call vxdcall0
        pushfd
        pop out_flags
        mov out_eax, eax
        mov out_ebx, ebx
        mov out_ecx, ecx
        mov out_edx, edx
        mov out_esi, esi
        mov out_edi, edi
        mov ax, ds
        mov out_ds, ax
        mov ax, es
        mov out_es, ax
        mov eax, esp
        sub eax, saved_esp
        mov out_esp_diff, eax
        mov esp, saved_esp
        push ds
        pop es
        popad
    }
}

static void probe(const char *what, DWORD eax, DWORD ebx, DWORD ecx,
                  DWORD edx, DWORD esi, DWORD edi)
{
    in_eax = eax;
    in_ebx = ebx;
    in_ecx = ecx;
    in_edx = edx;
    in_esi = esi;
    in_edi = edi;
    call21();
    put("%s: in eax=%08X ebx=%08X ecx=%08X edx=%08X esi=%08X edi=%08X\r\n",
        what, eax, ebx, ecx, edx, esi, edi);
    put("  out eax=%08X ebx=%08X ecx=%08X edx=%08X esi=%08X edi=%08X "
        "cf=%d ds=%04X es=%04X stack=%d\r\n",
        out_eax, out_ebx, out_ecx, out_edx, out_esi, out_edi,
        (int)(out_flags & 1), out_ds, out_es, (int)out_esp_diff);
}

static void dump(const char *what, const void *p, int n)
{
    const BYTE *b = (const BYTE *)p;
    char line[200];
    int i, k = 0;
    if (IsBadReadPtr(p, n)) {
        put("  %s at %08X: not readable\r\n", what, (DWORD)p);
        return;
    }
    for (i = 0; i < n; i++)
        k += wsprintfA(line + k, "%02X ", b[i]);
    put("  %s at %08X: %s\r\n", what, (DWORD)p, line);
}

/* A child's fault: logged, and the child ends. */
static LONG WINAPI faulted(EXCEPTION_POINTERS *e)
{
    put("  faults (%08X at %08X)\r\n",
        e->ExceptionRecord->ExceptionCode,
        (DWORD)e->ExceptionRecord->ExceptionAddress);
    CloseHandle(log);
    ExitProcess(1);
    return EXCEPTION_EXECUTE_HANDLER;
}

/* The children, one read of the first megabyte each, as the argument
   says: whether it reads before any Int21Dispatch call and after one. */
static void child(char mode)
{
    static const DWORD at[] = {0x0CB6, 0x0000, 0x0CB6, 0x0000, 0x9000,
                               0x0CB6, 0x0CB6, 0x0CB6};
    static const DWORD call[] = {0, 0, 0x3000, 0x3000, 0x3000, 0x5200,
                                 0x3000, 0};
    int k = mode - 'a';
    volatile BYTE *p = (volatile BYTE *)at[k];
    BYTE v;
    SetUnhandledExceptionFilter(faulted);
    if (call[k]) {
        probe("child call", call[k], 0x11112222, 0, 0x55556666, 0x77778888,
              0x9999AAAA);
    }
    /* g: 30h then 52h, as the parent; h: IsBadReadPtr first. */
    if (mode == 'g')
        probe("child call", 0x5200, 0x11112222, 0, 0x55556666, 0x77778888,
              0x9999AAAA);
    if (mode == 'h')
        put("  IsBadReadPtr %d\r\n", IsBadReadPtr((void *)p, 32));
    put("  read %08X after %s:\r\n", at[k],
        call[k] ? "a call" : "no call");
    v = *p;
    put("  reads %02X\r\n", v);
}

/* Run the child of `mode` and copy its log into this one. */
static void run_child(const char *self, const char *dir, char mode)
{
    char cmd[MAX_PATH + 8], file[MAX_PATH], text[2048];
    STARTUPINFOA si;
    PROCESS_INFORMATION pi;
    HANDLE h;
    DWORD got = 0, i;
    wsprintfA(cmd, "\"%s\" %c", self, mode);
    wsprintfA(file, "%sI21PRB%c.TXT", dir, mode);
    for (i = 0; i < sizeof si; i++)
        ((BYTE *)&si)[i] = 0;
    si.cb = sizeof si;
    put("child %c\r\n", mode);
    if (!CreateProcessA(0, cmd, 0, 0, FALSE, 0, 0, 0, &si, &pi)) {
        put("  CreateProcess fails %d\r\n", GetLastError());
        return;
    }
    if (WaitForSingleObject(pi.hProcess, 20000) != WAIT_OBJECT_0) {
        put("  still running: ended\r\n");
        TerminateProcess(pi.hProcess, 2);
    }
    CloseHandle(pi.hProcess);
    CloseHandle(pi.hThread);
    h = CreateFileA(file, GENERIC_READ, 0, 0, OPEN_EXISTING, 0, 0);
    if (h != INVALID_HANDLE_VALUE) {
        ReadFile(h, text, sizeof text, &got, 0);
        CloseHandle(h);
        WriteFile(log, text, got, &i, 0);
    }
}

void start(void)
{
    char path[MAX_PATH];
    char buf[80];
    int n, i;
    WORD ds_sel;
    BYTE *k32;
    IMAGE_NT_HEADERS *nt;
    IMAGE_EXPORT_DIRECTORY *ex;
    char c;

    char self[MAX_PATH], dir[MAX_PATH];
    const char *line = GetCommandLineA();
    char mode = line[lstrlenA(line) - 1];
    int child_mode = mode >= 'a' && mode <= 'h';

    n = GetModuleFileNameA(0, path, sizeof path);
    lstrcpyA(self, path);
    while (n > 0 && path[n - 1] != '\\')
        n--;
    path[n] = 0;
    lstrcpyA(dir, path);
    if (child_mode)
        wsprintfA(path + n, "I21PRB%c.TXT", mode);
    else
        lstrcpyA(path + n, "I21PRB.TXT");
    log = CreateFileA(path, GENERIC_WRITE, 0, 0, CREATE_ALWAYS, 0, 0);

    /* Windows 98's GetProcAddress gives no KERNEL32 export by ordinal,
       so VxDCall0 (ordinal 1) is read from the export table, as
       protections do. */
    k32 = (BYTE *)GetModuleHandleA("KERNEL32");
    SetLastError(0x1234);
    vxdcall0 = GetProcAddress((HMODULE)k32, (LPCSTR)1);
    put("GetProcAddress(KERNEL32, #1) %08X error %d\r\n", (DWORD)vxdcall0,
        GetLastError());
    nt = (IMAGE_NT_HEADERS *)(k32 + ((IMAGE_DOS_HEADER *)k32)->e_lfanew);
    ex = (IMAGE_EXPORT_DIRECTORY *)(k32 +
        nt->OptionalHeader.DataDirectory[IMAGE_DIRECTORY_ENTRY_EXPORT]
            .VirtualAddress);
    vxdcall0 = (FARPROC)(k32 + ((DWORD *)(k32 + ex->AddressOfFunctions))
                                   [1 - ex->Base]);
    if (child_mode) {
        child(mode);
        CloseHandle(log);
        ExitProcess(0);
    }
    put("VxDCall0 %08X\r\n", (DWORD)vxdcall0);
    __asm {
        mov ax, ds
        mov ds_sel, ax
    }
    put("ds=%04X\r\n", ds_sel);
    {
        DWORD tib, pdb;
        __asm {
            mov eax, fs:[18h]
            mov tib, eax
            mov eax, fs:[30h]
            mov pdb, eax
        }
        DWORD gm_eax, gm_ecx, gm_edx;
        __asm {
            mov ecx, 0CCCCCCCCh
            mov edx, 0DDDDDDDDh
            push 0
            call dword ptr GetModuleHandleA
            mov gm_eax, eax
            mov gm_ecx, ecx
            mov gm_edx, edx
        }
        put("GetModuleHandleA(NULL) eax=%08X ecx=%08X edx=%08X\r\n",
            gm_eax, gm_ecx, gm_edx);
        if (gm_edx & 0x80000000)
            dump("edx", (void *)gm_edx, 32);
        put("fs:[18h] %08X fs:[30h] %08X GetCommandLineA %08X "
            "GetCurrentProcessId %08X\r\n", tib, pdb,
            (DWORD)GetCommandLineA(), GetCurrentProcessId());
    }

    /* No pointers. */
    probe("30h version", 0x3000, 0x11112222, 0x33334444, 0x55556666,
          0x77778888, 0x9999AAAA);
    probe("52h list of lists", 0x5200, 0x11112222, 0, 0x55556666,
          0x77778888, 0x9999AAAA);
    /* ES:BX as a real-mode address, and EBX as a flat one. */
    dump("es:bx real-mode", (void *)((out_es << 4) + (out_ebx & 0xFFFF)), 32);
    dump("ebx flat", (void *)out_ebx, 32);
    dump("ebx-12 flat", (void *)(out_ebx - 12), 32);
    probe("19h current drive", 0x1900, 0x11112222, 0x33334444, 0x55556666,
          0x77778888, 0x9999AAAA);
    probe("2Ah date", 0x2A00, 0x11112222, 0x33334444, 0x55556666,
          0x77778888, 0x9999AAAA);
    probe("36h free space C", 0x3600, 0x11112222, 0x33334444, 0x55550003,
          0x77778888, 0x9999AAAA);
    probe("4400h stdout info", 0x4400, 0x00000001, 0x33334444, 0x55556666,
          0x77778888, 0x9999AAAA);
    probe("FFh none", 0xFF00, 0x11112222, 0x33334444, 0x55556666,
          0x77778888, 0x9999AAAA);
    probe("high words", 0xABCD3000, 0x11112222, 0xABCD4444, 0x55556666,
          0x77778888, 0x9999AAAA);

    /* A flat buffer in DS:SI. */
    for (i = 0; i < (int)sizeof buf; i++)
        buf[i] = '.';
    probe("47h cwd C to flat buffer", 0x4700, 0x11112222, 0x33334444,
          0x55550003, (DWORD)buf, 0x9999AAAA);
    dump("buffer", buf, 24);

    /* The first megabyte, in children: before any call and after one. */
    for (c = 'a'; c <= 'h'; c++)
        run_child(self, dir, c);

    put("done\r\n");
    CloseHandle(log);
    ExitProcess(0);
}
