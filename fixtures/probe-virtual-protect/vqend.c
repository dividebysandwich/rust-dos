/* What Windows 98 SE has after the end of a program's image: VirtualQuery
   and IsBadReadPtr at the image's base + SizeOfImage and the pages after
   it, up to the next 64 KB boundary and one page beyond. Writes
   C:\VQEND\VQEND.TXT, then shuts Windows down. */
#define WIN32_LEAN_AND_MEAN
#include <windows.h>

static char text[8192];
static char *out = text;

static void save(void)
{
    DWORD written;
    HANDLE file;
    CreateDirectoryA("C:\\VQEND", NULL);
    file = CreateFileA("C:\\VQEND\\VQEND.TXT", GENERIC_WRITE, 0, NULL,
                       CREATE_ALWAYS, FILE_ATTRIBUTE_NORMAL, NULL);
    if (file != INVALID_HANDLE_VALUE) {
        WriteFile(file, text, (DWORD)(out - text), &written, NULL);
        CloseHandle(file);
    }
}

static void query(const char *what, DWORD at)
{
    MEMORY_BASIC_INFORMATION m;
    DWORD n = VirtualQuery((void *)at, &m, sizeof m);
    out += wsprintfA(out, "%s %08lx: VirtualQuery = %lu, base %08lx, alloc %08lx, "
                     "alloc prot %lx, size %lx, state %lx, prot %lx, type %lx; "
                     "IsBadReadPtr %d\r\n",
                     what, at, n, (DWORD)m.BaseAddress, (DWORD)m.AllocationBase,
                     m.AllocationProtect, m.RegionSize, m.State, m.Protect, m.Type,
                     IsBadReadPtr((void *)at, 1));
    save();
}

void entry(void)
{
    DWORD base = (DWORD)GetModuleHandleA(NULL);
    IMAGE_NT_HEADERS *nt =
        (IMAGE_NT_HEADERS *)(base + ((IMAGE_DOS_HEADER *)base)->e_lfanew);
    DWORD size = nt->OptionalHeader.SizeOfImage;
    DWORD end = base + size;
    DWORD at;
    out += wsprintfA(out, "GetVersion %08lx\r\nimage %08lx, SizeOfImage %lx, end %08lx\r\n",
                     GetVersion(), base, size, end);
    query("last page", end - 0x1000);
    for (at = end; at <= ((end + 0xFFFF) & ~0xFFFFu); at += 0x1000)
        query("after", at);
    out += wsprintfA(out, "done\r\n");
    save();
    ExitWindowsEx(EWX_SHUTDOWN | EWX_FORCE, 0);
    ExitProcess(0);
}
