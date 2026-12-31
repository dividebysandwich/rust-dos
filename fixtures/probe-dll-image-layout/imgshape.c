/* Logs what the loaded images of four system DLLs look like in memory:
   the header fields a program can read through a module handle, the
   section table, whether every page can be read, and for each export by
   name its RVA, whether GetProcAddress gives that address, and the
   section it is in. It prints numbers and names only. The log is
   IMGSHAPE.TXT in the program's folder. */
#include <windows.h>

static HANDLE out;

static void say(const char *format, ...)
{
    char line[512];
    DWORD wrote;
    va_list args;
    va_start(args, format);
    WriteFile(out, line, wvsprintfA(line, format, args), &wrote, NULL);
    va_end(args);
}

static void image(const char *dll)
{
    HMODULE module = LoadLibraryA(dll);
    BYTE *base = (BYTE *)module;
    IMAGE_NT_HEADERS *nt;
    IMAGE_SECTION_HEADER *section;
    IMAGE_EXPORT_DIRECTORY *exports;
    DWORD *functions, *names, i, s, page, unreadable = 0, differ = 0;
    DWORD first = 0xFFFFFFFF, last = 0;
    WORD *ordinals;
    if (!module) {
        say("%s: not loaded, error %lu\r\n", dll, GetLastError());
        return;
    }
    nt = (IMAGE_NT_HEADERS *)(base + ((IMAGE_DOS_HEADER *)base)->e_lfanew);
    say("%s base %08lX\r\n", dll, (DWORD)base);
    say(" code %lX data %lX code-base %lX data-base %lX image %lX headers %lX\r\n",
        nt->OptionalHeader.SizeOfCode,
        nt->OptionalHeader.SizeOfInitializedData,
        nt->OptionalHeader.BaseOfCode, nt->OptionalHeader.BaseOfData,
        nt->OptionalHeader.SizeOfImage, nt->OptionalHeader.SizeOfHeaders);
    for (i = 0; i < 2; i++)
        say(" directory %lu rva %lX size %lX\r\n", i,
            nt->OptionalHeader.DataDirectory[i].VirtualAddress,
            nt->OptionalHeader.DataDirectory[i].Size);
    section = IMAGE_FIRST_SECTION(nt);
    for (s = 0; s < nt->FileHeader.NumberOfSections; s++) {
        char name[9];
        for (i = 0; i < 8; i++)
            name[i] = section[s].Name[i];
        name[8] = 0;
        say(" section %s rva %lX size %lX flags %08lX\r\n", name,
            section[s].VirtualAddress, section[s].Misc.VirtualSize,
            section[s].Characteristics);
    }
    for (page = 0; page < nt->OptionalHeader.SizeOfImage; page += 0x1000)
        if (IsBadReadPtr(base + page, 0x1000)) {
            say(" unreadable page %lX\r\n", page);
            unreadable++;
        }
    exports = (IMAGE_EXPORT_DIRECTORY *)
        (base + nt->OptionalHeader.DataDirectory[0].VirtualAddress);
    functions = (DWORD *)(base + exports->AddressOfFunctions);
    names = (DWORD *)(base + exports->AddressOfNames);
    ordinals = (WORD *)(base + exports->AddressOfNameOrdinals);
    for (i = 0; i < exports->NumberOfNames; i++) {
        const char *name = (const char *)(base + names[i]);
        DWORD rva = functions[ordinals[i]];
        DWORD found = (DWORD)GetProcAddress(module, name);
        const char *where = "-";
        char in[9];
        if (found != (DWORD)base + rva)
            differ++;
        for (s = 0; s < nt->FileHeader.NumberOfSections; s++)
            if (rva >= section[s].VirtualAddress &&
                rva - section[s].VirtualAddress < section[s].Misc.VirtualSize) {
                DWORD c;
                for (c = 0; c < 8; c++)
                    in[c] = section[s].Name[c];
                in[8] = 0;
                where = in;
            }
        if (rva < first)
            first = rva;
        if (rva > last)
            last = rva;
        say(" export %s rva %lX%s in %s\r\n", name, rva,
            found == (DWORD)base + rva ? "" : " (GetProcAddress differs)",
            where);
    }
    say(" %lu names, rva %lX to %lX, %lu differ, %lu pages unreadable\r\n",
        exports->NumberOfNames, first, last, differ, unreadable);
}

void start(void)
{
    char path[MAX_PATH];
    int i, slash = 0;
    GetModuleFileNameA(NULL, path, MAX_PATH);
    for (i = 0; path[i]; i++)
        if (path[i] == '\\')
            slash = i + 1;
    lstrcpyA(path + slash, "IMGSHAPE.TXT");
    out = CreateFileA(path, GENERIC_WRITE, FILE_SHARE_READ, NULL,
                      CREATE_ALWAYS, FILE_ATTRIBUTE_NORMAL, NULL);
    if (out == INVALID_HANDLE_VALUE)
        ExitProcess(1);
    say("version %08lX\r\n", GetVersion());
    image("KERNEL32.DLL");
    image("USER32.DLL");
    image("GDI32.DLL");
    image("ADVAPI32.DLL");
    say("done\r\n");
    CloseHandle(out);
    ExitProcess(0);
}
