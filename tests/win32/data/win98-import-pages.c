/* RDATAPG: which pages of a program's own image Windows lets it write.
 *
 * For each page of each section it writes the protection VirtualQuery
 * gives and whether IsBadWritePtr finds the page writable, after where
 * the import descriptors and the import address table (IAT) are. The
 * results go to RDATAPG.TXT next to the program.
 *
 * win98-import-pages.txt has what three builds wrote on Windows 98 SE
 * (GetVersion C0000A04) in 86Box 6.0 (AX6BC, Pentium II 350), run from
 * the StartUp folder:
 *
 * - RDPG.EXE as MinGW's linker lays it out: the imports in a writable
 *   .idata section.
 * - RDPGI.EXE with the .idata input sections at the start of .rdata, as
 *   MSVC's linker places them.
 * - RDPGS.EXE with the IAT (.idata$5) at the start of .rdata and the
 *   descriptors, lookup tables and names (.idata$2, $3, $4, $6, $7) at
 *   its end, three pages later.
 *
 * Built with i686-w64-mingw32-gcc -O1 win98-import-pages.c -s
 * -Wl,--file-alignment,4096,--disable-dynamicbase,--disable-reloc-section,
 * for the last two with -Wl,-T and a linker script made from
 * `i686-w64-mingw32-ld --verbose` with the .idata output section's
 * contents moved into .rdata as above. GNU ld sets the import directory
 * only for a section named .idata, so its entry in those two was set
 * afterwards to the descriptors' address (pefile).
 *
 * The pages of .rdata that hold the IAT or the descriptors are
 * PAGE_READWRITE (4) and writable; the section's other pages, the page
 * with the lookup tables and names among them, PAGE_READONLY (2).
 *
 * win95-import-pages.txt has what the same three builds wrote on
 * Windows 95 OSR2.5 (GetVersion C0000004) in 86Box, on the same
 * machine: the same protections, page for page. */
#include <windows.h>
#include <stdio.h>
#include <string.h>

/* Three pages of constants, so .rdata has pages away from the imports. */
static const char big[3 * 4096] = "rdata constant";

int main(int argc, char **argv)
{
    char path[MAX_PATH], *slash;
    MEMORY_BASIC_INFORMATION mbi;
    IMAGE_NT_HEADERS *nt;
    IMAGE_SECTION_HEADER *s;
    IMAGE_DATA_DIRECTORY *dd;
    char *base = (char *)GetModuleHandleA(NULL);
    FILE *out;
    DWORD off;
    int i;

    GetModuleFileNameA(NULL, path, sizeof path);
    slash = strrchr(path, '\\');
    strcpy(slash ? slash + 1 : path, "RDATAPG.TXT");
    out = fopen(path, "a");
    if (!out)
        return 2;
    nt = (IMAGE_NT_HEADERS *)(base + ((IMAGE_DOS_HEADER *)base)->e_lfanew);
    dd = nt->OptionalHeader.DataDirectory;
    fprintf(out, "%s: version %08lX\n", argv[0], GetVersion());
    fprintf(out, "imports at %08lX (%lX bytes), IAT at %08lX (%lX bytes), big at %p\n",
            dd[IMAGE_DIRECTORY_ENTRY_IMPORT].VirtualAddress,
            dd[IMAGE_DIRECTORY_ENTRY_IMPORT].Size, dd[IMAGE_DIRECTORY_ENTRY_IAT].VirtualAddress,
            dd[IMAGE_DIRECTORY_ENTRY_IAT].Size, (void *)big);
    s = IMAGE_FIRST_SECTION(nt);
    for (i = 0; i < nt->FileHeader.NumberOfSections; i++, s++) {
        char name[9] = {0};
        memcpy(name, s->Name, 8);
        fprintf(out, "section %-8s %08lX size %lX characteristics %08lX\n", name,
                s->VirtualAddress, s->Misc.VirtualSize, s->Characteristics);
        for (off = 0; off < s->Misc.VirtualSize; off += 4096) {
            char *p = base + s->VirtualAddress + off;
            VirtualQuery(p, &mbi, sizeof mbi);
            fprintf(out, "  page %p protect %08lX writable %s\n", (void *)p, mbi.Protect,
                    IsBadWritePtr(p, 1) ? "no" : "yes");
        }
    }
    fclose(out);
    return big[0] == 0;
}
