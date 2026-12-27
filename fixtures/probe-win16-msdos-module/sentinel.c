#include <windows.h>

typedef UINT (FAR PASCAL *WORD_QUERY)(HMODULE);
typedef UINT (FAR PASCAL *NAME_QUERY)(HMODULE, LPSTR, UINT);
typedef DWORD (FAR PASCAL *DWORD_QUERY)(HMODULE);

int PASCAL WinMain(HINSTANCE instance, HINSTANCE prior, LPSTR cmd, int show)
{
    static const UINT sizes[] = { 0, 1, 8 };
    HFILE result = _lcreat("C:\\SENTINEL.TXT", 0);
    HMODULE handle;
    HMODULE numeric;
    HMODULE nodata;
    UINT usage_before;
    UINT usage_after;
    FARPROC real_by_name;
    FARPROC real_by_ordinal;
    WORD_QUERY exe_ptr;
    WORD_QUERY exp_ver;
    NAME_QUERY module_name;
    DWORD_QUERY heap_spaces;
    HMODULE kernel;
    HMODULE krnl386;
    FARPROC by_name;
    FARPROC by_ordinal;
    unsigned i;
    char line[128];
    char path[8];
    UINT length;

    if (result == HFILE_ERROR)
        return 1;
    nodata = LoadLibrary("C:\\NODATA.DLL");
    if (nodata < 32)
        return 2;
    real_by_name = GetProcAddress(nodata, "MARKER");
    real_by_ordinal = GetProcAddress(nodata, MAKEINTRESOURCE(1));
    if (!real_by_name || !real_by_ordinal)
        return 3;
    usage_before = GetModuleUsage(nodata);
    handle = GetModuleHandle("MSDOS");
    numeric = GetModuleHandle(MAKEINTRESOURCE(handle));
    kernel = GetModuleHandle("KERNEL");
    krnl386 = GetModuleHandle("KRNL386.EXE");
    by_name = GetProcAddress(handle, "MARKER");
    by_ordinal = GetProcAddress(handle, MAKEINTRESOURCE(1));
    wsprintf(line, "MSDOS=%04X numeric=%04X KERNEL=%04X KRNL386.EXE=%04X\r\n",
             handle, numeric, kernel, krnl386);
    _lwrite(result, line, lstrlen(line));
    wsprintf(line, "proc_name=%lu proc_ordinal=%lu\r\n",
             (DWORD)by_name, (DWORD)by_ordinal);
    _lwrite(result, line, lstrlen(line));
    FreeLibrary(handle);
    usage_after = GetModuleUsage(nodata);
    wsprintf(line, "nodata=%04X after=%04X usage_before=%u usage_after=%u\r\n",
             nodata, GetModuleHandle("NODATA"), usage_before, usage_after);
    _lwrite(result, line, lstrlen(line));
    exe_ptr = (WORD_QUERY)GetProcAddress(kernel, MAKEINTRESOURCE(133));
    exp_ver = (WORD_QUERY)GetProcAddress(kernel, MAKEINTRESOURCE(167));
    module_name = (NAME_QUERY)GetProcAddress(kernel, MAKEINTRESOURCE(27));
    heap_spaces = (DWORD_QUERY)GetProcAddress(kernel, MAKEINTRESOURCE(138));
    if (!exe_ptr || !exp_ver || !module_name || !heap_spaces)
        return 4;
    wsprintf(line, "exe_ptr=%04X exp_ver=%04X heap=%08lX own_heap=%08lX\r\n",
             exe_ptr(handle), exp_ver(handle), heap_spaces(handle), heap_spaces(instance));
    _lwrite(result, line, lstrlen(line));
    for (i = 0; i < sizeof sizes / sizeof sizes[0]; ++i) {
        lstrcpy(path, "abcdefg");
        length = GetModuleFileName(handle, path, sizes[i]);
        wsprintf(line, "filename size=%u len=%u bytes=%02X %02X %02X %02X %02X %02X %02X %02X\r\n",
                 sizes[i], length, path[0], path[1], path[2], path[3],
                 path[4], path[5], path[6], path[7]);
        _lwrite(result, line, lstrlen(line));
        lstrcpy(path, "abcdefg");
        length = module_name(handle, path, sizes[i]);
        wsprintf(line, "module size=%u len=%u bytes=%02X %02X %02X %02X %02X %02X %02X %02X\r\n",
                 sizes[i], length, path[0], path[1], path[2], path[3],
                 path[4], path[5], path[6], path[7]);
        _lwrite(result, line, lstrlen(line));
    }
    _lwrite(result, "done\r\n", 6);
    _lclose(result);
    return 0;
}
