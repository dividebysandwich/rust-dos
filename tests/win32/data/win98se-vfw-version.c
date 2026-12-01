/* VFWPRB: what MSVFW32.DLL's ordinal 2 (VideoForWindowsVersion, which
 * takes no arguments) returns, and whether the DLL exports it by name too.
 *
 * It looks functions up with GetProcAddress and calls only ordinal 2 and,
 * if it is found, the function of that name. The other lookups are
 * controls, and nothing they find is called. The versions say which
 * system and which DLL gave the value. They aren't used to work it out.
 *
 * The log is this program's own path with its last three letters changed
 * to TXT. A run adds its lines to the end. Each line is flushed, so the
 * last line says how far a run got. The program writes nothing else.
 *
 * GetLastError is set to 12345678 before each lookup. If that value is
 * still there afterwards, the lookup didn't set an error.
 */
#include <windows.h>

#define CASES 8
#define MARK 0x12345678UL

/* Calls the function at EBX, which takes no arguments. ESP is stored at
 * [ESI] before the call and at [EDI] after it. Then it is set back to the
 * first value, so a function that changed it can still be logged. */
extern DWORD call_none(FARPROC function, DWORD *before, DWORD *after);
#pragma aux call_none = \
    "mov  [esi],esp" \
    "call ebx" \
    "mov  [edi],esp" \
    "mov  esp,[esi]" \
    parm [ebx] [esi] [edi] value [eax] modify [ecx edx];

static HANDLE log_file = INVALID_HANDLE_VALUE;
static int failures;
static int finished;
static char line[1024];

/* Writes `line` and a line end to the log, and flushes it. */
static void put(void)
{
    DWORD written;
    int length;

    lstrcatA(line, "\r\n");
    length = lstrlenA(line);
    if (!WriteFile(log_file, line, length, &written, NULL)
            || written != (DWORD)length)
        failures++;
    if (!FlushFileBuffers(log_file))
        failures++;
}

static void text(const char *words)
{
    lstrcpyA(line, words);
    put();
}

static void done(void)
{
    finished++;
    wsprintfA(line, "case done, %d of %d", finished, CASES);
    put();
}

/* Looks a function up by name, or by ordinal in the low word. */
static FARPROC look(HMODULE dll, LPCSTR what, const char *label)
{
    FARPROC found;
    DWORD error;

    SetLastError(MARK);
    found = GetProcAddress(dll, what);
    error = GetLastError();
    wsprintfA(line, "%s: address %08lX, GetLastError %08lX",
              label, (DWORD)found, error);
    put();
    return found;
}

static void call(FARPROC function, const char *label)
{
    DWORD before = 0, after = 0, value;

    wsprintfA(line, "calling %s", label);
    put();
    value = call_none(function, &before, &after);
    wsprintfA(line, "%s returned %08lX, ESP %08lX before and %08lX after",
              label, value, before, after);
    put();
}

static void system_version(void)
{
    OSVERSIONINFOA info;
    DWORD version;
    BOOL ok;

    version = GetVersion();
    wsprintfA(line, "GetVersion %08lX", version);
    put();
    ZeroMemory(&info, sizeof info);
    info.dwOSVersionInfoSize = sizeof info;
    SetLastError(MARK);
    ok = GetVersionExA(&info);
    wsprintfA(line, "GetVersionExA %d, GetLastError %08lX: major %lu, "
              "minor %lu, build %08lX, platform %lu, text \"%s\"",
              ok, GetLastError(), info.dwMajorVersion, info.dwMinorVersion,
              info.dwBuildNumber, info.dwPlatformId, info.szCSDVersion);
    put();
}

/* The version in the file that the loaded DLL came from. */
static void file_version(HMODULE dll)
{
    char path[MAX_PATH];
    DWORD size, ignored = 0, length;
    void *data;
    VS_FIXEDFILEINFO *fixed = NULL;
    UINT bytes = 0;

    length = GetModuleFileNameA(dll, path, sizeof path);
    if (length == 0 || length >= sizeof path) {
        text("the DLL's path: none");
        return;
    }
    wsprintfA(line, "the DLL's path: %s", path);
    put();
    SetLastError(MARK);
    size = GetFileVersionInfoSizeA(path, &ignored);
    wsprintfA(line, "GetFileVersionInfoSizeA %lu, GetLastError %08lX",
              size, GetLastError());
    put();
    if (size == 0)
        return;
    data = GlobalAlloc(GPTR, size);
    if (data == NULL) {
        text("no memory for the version");
        return;
    }
    if (GetFileVersionInfoA(path, 0, size, data)
            && VerQueryValueA(data, "\\", (LPVOID *)&fixed, &bytes)
            && fixed != NULL && bytes >= sizeof *fixed) {
        wsprintfA(line, "signature %08lX, file version %08lX %08lX, "
                  "product version %08lX %08lX",
                  fixed->dwSignature,
                  fixed->dwFileVersionMS, fixed->dwFileVersionLS,
                  fixed->dwProductVersionMS, fixed->dwProductVersionLS);
        put();
    } else {
        text("the version couldn't be read");
    }
    GlobalFree(data);
}

static void cases(void)
{
    HMODULE dll;
    FARPROC second, named, close_name, close_ordinal;

    text("== 1 the system");
    system_version();
    done();

    text("== 2 LoadLibraryA(MSVFW32.DLL)");
    SetLastError(MARK);
    dll = LoadLibraryA("MSVFW32.DLL");
    wsprintfA(line, "handle %08lX, GetLastError %08lX",
              (DWORD)dll, GetLastError());
    put();
    done();
    if (dll == NULL)
        return;

    text("== 3 the DLL's file version");
    file_version(dll);
    done();

    text("== 4 controls that should be found");
    close_name = look(dll, "ICClose", "ICClose by name");
    close_ordinal = look(dll, (LPCSTR)22, "ordinal 22");
    wsprintfA(line, "same address: %d",
              close_name != NULL && close_name == close_ordinal);
    put();
    done();

    text("== 5 controls that should not be found");
    look(dll, (LPCSTR)999, "ordinal 999");
    look(dll, "NoFunctionHasThisName", "NoFunctionHasThisName by name");
    done();

    text("== 6 looking up ordinal 2 and its name");
    second = look(dll, (LPCSTR)2, "ordinal 2");
    named = look(dll, "VideoForWindowsVersion",
                 "VideoForWindowsVersion by name");
    wsprintfA(line, "same address: %d", second != NULL && second == named);
    put();
    done();

    text("== 7 calling ordinal 2");
    if (second != NULL)
        call(second, "ordinal 2");
    else
        text("not called: not found");
    done();

    text("== 8 calling VideoForWindowsVersion by name");
    if (named != NULL)
        call(named, "VideoForWindowsVersion");
    else
        text("not called: not found");
    done();

    FreeLibrary(dll);
}

int PASCAL WinMain(HINSTANCE instance, HINSTANCE previous, LPSTR command,
                   int show)
{
    char path[MAX_PATH];
    DWORD length;

    length = GetModuleFileNameA(NULL, path, sizeof path);
    if (length < 4 || length >= sizeof path || path[length - 4] != '.') {
        MessageBoxA(NULL, "No path for the log. Nothing was done.",
                    "VFWPRB", MB_OK);
        return 2;
    }
    lstrcpyA(path + length - 3, "TXT");
    log_file = CreateFileA(path, GENERIC_WRITE, FILE_SHARE_READ, NULL,
                           OPEN_ALWAYS, FILE_ATTRIBUTE_NORMAL, NULL);
    if (log_file == INVALID_HANDLE_VALUE
            || SetFilePointer(log_file, 0, NULL, FILE_END) == 0xFFFFFFFFUL) {
        MessageBoxA(NULL, "The log can't be opened. Nothing was done.",
                    "VFWPRB", MB_OK);
        return 2;
    }

    wsprintfA(line, "== start, tick %lu", GetTickCount());
    put();
    cases();
    wsprintfA(line, "== end, %d of %d cases done, %d log failures so far",
              finished, CASES, failures);
    put();
    if (!CloseHandle(log_file))
        failures++;

    wsprintfA(line, "Done: %d of %d cases, %d log failures",
              finished, CASES, failures);
    MessageBoxA(NULL, line, "VFWPRB", MB_OK);
    return finished == CASES && failures == 0 ? 0 : 1;
}
