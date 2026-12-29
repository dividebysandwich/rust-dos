/* What stands in the four bytes in front of a block of MSVCRT's malloc,
   which MechCommander 2 reads as a card's flags when its list of cards
   has no line for the card. Log: C:\PRB\PRB.TXT */
#include <windows.h>
#include <stdio.h>
#include <stdlib.h>

static HANDLE out;

static void line(const char *text)
{
    DWORD n;
    WriteFile(out, text, lstrlenA(text), &n, NULL);
}

static void show(const char *what, unsigned size, const void *block)
{
    char text[160];
    if (block == NULL) {
        wsprintfA(text, "%s size %04X: no block\r\n", what, size);
    } else {
        DWORD word = ((const DWORD *)block)[-1];
        wsprintfA(text, "%s size %04X: before %08X, flag 0800 %s\r\n",
                  what, size, word, word & 0x800 ? "set" : "clear");
    }
    line(text);
}

/* As the game does: count the lines of a file, then take a block for
   them while the file is open. */
static void table(unsigned lines)
{
    char text[64];
    void *block;
    FILE *file = fopen("C:\\PRB\\LIST.CSV", "w+");
    if (file != NULL) {
        fputs("a,b\n", file);
        rewind(file);
        fgets(text, sizeof text, file);
    }
    block = malloc(lines * 36);
    show("table ", lines * 36, block);
    if (file != NULL)
        fclose(file);
    show("closed", lines * 36, block);
    free(block);
}

int main(void)
{
    static const unsigned sizes[] = {0x10, 0x3F8, 0x3F9, 0x400, 0x7F0, 0x800,
        0x1000, 0x1800, 0x1A04, 0x1A10, 0x2000, 0x4000};
    char text[MAX_PATH + 40], path[MAX_PATH];
    OSVERSIONINFOA version;
    unsigned i, lines;
    void *kept[64], *first, *second;

    out = CreateFileA("C:\\PRB\\PRB.TXT", GENERIC_WRITE, FILE_SHARE_READ, NULL,
                      CREATE_ALWAYS, FILE_ATTRIBUTE_NORMAL, NULL);
    version.dwOSVersionInfoSize = sizeof version;
    GetVersionExA(&version);
    wsprintfA(text, "Windows %lu.%lu.%lu %s\r\n", version.dwMajorVersion,
              version.dwMinorVersion, version.dwBuildNumber & 0xFFFF,
              version.szCSDVersion);
    line(text);
    GetModuleFileNameA(GetModuleHandleA("MSVCRT.DLL"), path, sizeof path);
    wsprintfA(text, "%s\r\n", path);
    line(text);

    /* The list in the game's folder has 185 lines: 1A04h bytes. */
    for (lines = 183; lines <= 187; lines++)
        table(lines);
    /* Among blocks in use, and in the place of a freed one. */
    for (i = 0; i < 64; i++)
        kept[i] = malloc(16 + 40 * i);
    table(185);
    for (i = 0; i < 64; i += 2)
        free(kept[i]);
    table(185);
    first = malloc(0x3000);
    second = malloc(0x3000);
    if (first != NULL)
        FillMemory(first, 0x3000, 0x55);
    free(first);
    table(185);
    free(second);
    for (i = 0; i < sizeof sizes / sizeof sizes[0]; i++) {
        void *block = malloc(sizes[i]);
        show("malloc", sizes[i], block);
        free(block);
    }
    for (i = 0; i < sizeof sizes / sizeof sizes[0]; i++) {
        void *block = HeapAlloc(GetProcessHeap(), 0, sizes[i]);
        show("heap  ", sizes[i], block);
        HeapFree(GetProcessHeap(), 0, block);
    }
    line("done\r\n");
    CloseHandle(out);
    return 0;
}
