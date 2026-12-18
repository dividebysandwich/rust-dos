/* K32STB.EXE: what the KERNEL32 of Windows 95 and 98 does for the
   functions it exports as its shared not-implemented stubs, for
   CreateFileW, and for the lstr and Tls names that share another
   export's code (issue 607). Writes C:\PRB\K32STB.TXT. Built
   without the C runtime (build.cmd). */
#include <windows.h>

static HANDLE log;

/* Each line goes to the file as it is made, so a crash keeps those before. */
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

/* Every name that KERNEL32 exports as its shared stub (xor eax,eax;
   mov cl,n; jmp), Windows 95 OSR2's and Windows 98 SE's together. */
static const char *const names[] = {
    "AddAtomW", "BackupRead", "BackupSeek", "BackupWrite",
    "BeginUpdateResourceA", "BeginUpdateResourceW",
    "BuildCommDCBAndTimeoutsW", "BuildCommDCBW", "CallNamedPipeW",
    "CloseProfileUserMapping", "CommConfigDialogW", "CompareStringW",
    "ConnectNamedPipe", "CopyFileExA", "CopyFileExW", "CopyFileW",
    "CreateDirectoryExW", "CreateDirectoryW", "CreateEventW",
    "CreateFileMappingW", "CreateFileW", "CreateIoCompletionPort",
    "CreateMailslotW", "CreateMutexW", "CreateNamedPipeA",
    "CreateNamedPipeW", "CreateProcessW", "CreateRemoteThread",
    "CreateSemaphoreW", "CreateTapePartition", "CreateWaitableTimerW",
    "DefineDosDeviceA", "DefineDosDeviceW", "DeleteFileW",
    "DisconnectNamedPipe", "EndUpdateResourceA", "EndUpdateResourceW",
    "EnumCalendarInfoExW", "EnumCalendarInfoW", "EnumDateFormatsExW",
    "EnumDateFormatsW", "EnumSystemCodePagesW", "EnumSystemLocalesW",
    "EnumTimeFormatsW", "EraseTape", "ExpandEnvironmentStringsW",
    "FatalAppExitW", "FillConsoleOutputCharacterW", "FindAtomW",
    "FindFirstChangeNotificationW", "FindFirstFileExA", "FindFirstFileExW",
    "FindFirstFileW", "FindNextFileW", "FoldStringA", "FoldStringW",
    "FormatMessageW", "FreeEnvironmentStringsW", "GetAtomNameW",
    "GetBinaryType", "GetBinaryTypeA", "GetBinaryTypeW", "GetCalendarInfoW",
    "GetCompressedFileSizeA", "GetCompressedFileSizeW", "GetComputerNameW",
    "GetConsoleTitleW", "GetCPInfoExW", "GetCurrencyFormatW",
    "GetCurrentDirectoryW", "GetDateFormatW", "GetDefaultCommConfigW",
    "GetDiskFreeSpaceExW", "GetDiskFreeSpaceW", "GetDriveTypeW",
    "GetEnvironmentStringsW", "GetEnvironmentVariableW",
    "GetFileAttributesExW", "GetFileAttributesW", "GetFullPathNameW",
    "GetHandleInformation", "GetLocaleInfoW", "GetLogicalDriveStringsW",
    "GetLongPathNameW", "GetModuleFileNameW", "GetModuleHandleW",
    "GetNamedPipeHandleStateW", "GetNumberFormatW", "GetPrivateProfileIntW",
    "GetPrivateProfileSectionNamesW", "GetPrivateProfileSectionW",
    "GetPrivateProfileStringW", "GetPrivateProfileStructW",
    "GetProcessHeaps", "GetProcessPriorityBoost",
    "GetProcessShutdownParameters", "GetProcessTimes",
    "GetProcessWorkingSetSize", "GetProfileIntW", "GetProfileSectionW",
    "GetProfileStringW", "GetShortPathNameW", "GetStartupInfoW",
    "GetStringTypeExW", "GetStringTypeW", "GetSystemDirectoryW",
    "GetSystemTimeAdjustment", "GetTapeParameters", "GetTapePosition",
    "GetTapeStatus", "GetTempFileNameW", "GetTempPathW",
    "GetThreadPriorityBoost", "GetThreadTimes", "GetTimeFormatW",
    "GetVersionExW", "GetVolumeInformationW", "GetWindowsDirectoryW",
    "GlobalAddAtomW", "GlobalFindAtomW", "GlobalGetAtomNameW",
    "HeapCompact", "HeapLock", "HeapSetFlags", "HeapUnlock", "HeapValidate",
    "HeapWalk", "IsProcessorFeaturePresent", "LCMapStringW",
    "LoadLibraryExW", "LoadLibraryW", "LockFileEx", "lstrcatW", "lstrcmpiW",
    "lstrcmpW", "lstrcpynW", "lstrcpyW", "MoveFileExW", "MoveFileW",
    "OpenEventW", "OpenFileMappingW", "OpenMutexW",
    "OpenProfileUserMapping", "OpenSemaphoreW", "OpenWaitableTimerW",
    "OutputDebugStringW", "PeekConsoleInputW", "PostQueuedCompletionStatus",
    "PrepareTape", "QueryDosDeviceW", "QueryNumberOfEventLogRecords",
    "QueryOldestEventLogRecord", "ReadConsoleInputW",
    "ReadConsoleOutputCharacterW", "ReadConsoleOutputW", "ReadConsoleW",
    "ReadDirectoryChangesW", "ReadFileScatter", "RemoveDirectoryW",
    "ScrollConsoleScreenBufferW", "SearchPathW", "SetCalendarInfoW",
    "SetComputerNameW", "SetConsoleCP", "SetConsoleOutputCP",
    "SetConsoleTitleW", "SetCriticalSectionSpinCount",
    "SetCurrentDirectoryW", "SetDefaultCommConfigW",
    "SetEnvironmentVariableW", "SetFileAttributesW", "SetHandleInformation",
    "SetLocaleInfoW", "SetProcessAffinityMask", "SetProcessPriorityBoost",
    "SetProcessShutdownParameters", "SetProcessWorkingSetSize",
    "SetSystemTimeAdjustment", "SetTapeParameters", "SetTapePosition",
    "SetThreadIdealProcessor", "SetThreadLocale", "SetThreadPriorityBoost",
    "SetVolumeLabelW", "SignalObjectAndWait", "SwitchToThread",
    "SystemTimeToTzSpecificLocalTime", "TryEnterCriticalSection",
    "UnlockFileEx", "UpdateResourceA", "UpdateResourceW",
    "VerLanguageNameW", "VirtualAllocEx", "VirtualFreeEx", "VirtualLock",
    "VirtualUnlock", "WaitNamedPipeW", "WriteConsoleInputW",
    "WriteConsoleOutputCharacterW", "WriteConsoleOutputW", "WriteConsoleW",
    "WriteFileGather", "WritePrivateProfileSectionW",
    "WritePrivateProfileStringW", "WritePrivateProfileStructW",
    "WriteProfileSectionW", "WriteProfileStringW", "WriteTapemark",
};

/* Functions on the list that one of the two systems has for real: the
   probe looks them up and doesn't call them. */
static const char *const no_call[] = {
    "DefineDosDeviceA", "lstrcatW", "lstrcpyW",
};

static DWORD rv, popped, err;

/* Call `f` with 16 zero dwords on the stack: what it returns, how many
   bytes of them it took off, and the last error, set to 1234h first. */
static void call(FARPROC f)
{
    SetLastError(0x1234);
    __asm {
        mov esi, esp
        mov ecx, 16
    zero:
        push 0
        loop zero
        mov edi, esp
        call f
        mov rv, eax
        mov ebx, esp
        sub ebx, edi
        mov popped, ebx
        mov esp, esi
    }
    err = GetLastError();
}

static int skipped(const char *name)
{
    int i;
    for (i = 0; i < sizeof no_call / sizeof *no_call; i++)
        if (!lstrcmpA(name, no_call[i]))
            return 1;
    return 0;
}

/* Whether `alias` is there at the address of `name`. */
static void same(HMODULE k, const char *alias, const char *name)
{
    FARPROC a = GetProcAddress(k, alias), b = GetProcAddress(k, name);
    put("%s: %s, %s %s\r\n", alias, a ? "found" : "missing",
        a && a == b ? "same address as" : "not at", name);
}

static const WCHAR wname[] = L"C:\\PRB\\NEW.TXT";

void start(void)
{
    HMODULE k = GetModuleHandleA("KERNEL32.DLL");
    char buf[64];
    FARPROC f;
    HANDLE h;
    DWORD v, i;
    int r;

    log = CreateFileA("C:\\PRB\\K32STB.TXT", GENERIC_WRITE, 0, 0, CREATE_ALWAYS, 0, 0);
    v = GetVersion();
    put("GetVersion %08lX\r\n", v);

    put("[stubs] name: ret, bytes popped, last error\r\n");
    for (i = 0; i < sizeof names / sizeof *names; i++) {
        f = GetProcAddress(k, names[i]);
        if (!f)
            put("%s: missing\r\n", names[i]);
        else if (skipped(names[i]))
            put("%s: found, not called\r\n", names[i]);
        else {
            call(f);
            put("%s: ret %08lX popped %lu err %lu\r\n", names[i], rv, popped, err);
        }
    }

    put("[CreateFileW] with a name, as a program calls it\r\n");
    SetLastError(0x1234);
    h = CreateFileW(wname, GENERIC_WRITE, 0, 0, CREATE_ALWAYS, 0, 0);
    put("CreateFileW: ret %08lX err %lu\r\n", (DWORD)h, GetLastError());
    put("NEW.TXT made: %s\r\n",
        GetFileAttributesA("C:\\PRB\\NEW.TXT") == 0xFFFFFFFF ? "no" : "yes");

    put("[aliases]\r\n");
    same(k, "lstrcmp", "lstrcmpA");
    same(k, "lstrcmpi", "lstrcmpiA");
    same(k, "lstrcpy", "lstrcpyA");
    same(k, "lstrcpyn", "lstrcpynA");
    same(k, "lstrcat", "lstrcatA");
    same(k, "lstrlen", "lstrlenA");
    same(k, "TlsAllocInternal", "TlsAlloc");
    same(k, "TlsFreeInternal", "TlsFree");
    f = GetProcAddress(k, "lstrcmpi");
    if (f) {
        r = ((int (WINAPI *)(LPCSTR, LPCSTR))f)("abc", "ABD");
        put("lstrcmpi(abc, ABD) %d\r\n", r);
        r = ((int (WINAPI *)(LPCSTR, LPCSTR))f)("abc", "ABC");
        put("lstrcmpi(abc, ABC) %d\r\n", r);
    }
    f = GetProcAddress(k, "lstrcmp");
    if (f) {
        r = ((int (WINAPI *)(LPCSTR, LPCSTR))f)("abc", "ABC");
        put("lstrcmp(abc, ABC) %d\r\n", r);
    }
    f = GetProcAddress(k, "lstrcpy");
    if (f) {
        ((LPSTR (WINAPI *)(LPSTR, LPCSTR))f)(buf, "hello");
        put("lstrcpy: %s\r\n", buf);
    }
    f = GetProcAddress(k, "lstrcpyn");
    if (f) {
        ((LPSTR (WINAPI *)(LPSTR, LPCSTR, int))f)(buf, "hello", 3);
        put("lstrcpyn 3: %s\r\n", buf);
    }
    f = GetProcAddress(k, "lstrcat");
    if (f) {
        ((LPSTR (WINAPI *)(LPSTR, LPCSTR))f)(buf, "lo");
        put("lstrcat: %s\r\n", buf);
    }
    f = GetProcAddress(k, "lstrlen");
    if (f)
        put("lstrlen(hello) %d\r\n", ((int (WINAPI *)(LPCSTR))f)("hello"));
    f = GetProcAddress(k, "TlsAllocInternal");
    if (f) {
        v = ((DWORD (WINAPI *)(void))f)();
        put("TlsAllocInternal: %s\r\n", v == TLS_OUT_OF_INDEXES ? "failed" : "an index");
        put("TlsSetValue on it: %d\r\n", TlsSetValue(v, (LPVOID)7));
        put("TlsGetValue on it: %lu\r\n", (DWORD)TlsGetValue(v));
        f = GetProcAddress(k, "TlsFreeInternal");
        if (f)
            put("TlsFreeInternal: %d\r\n", ((BOOL (WINAPI *)(DWORD))f)(v));
    }
    put("done\r\n");
    CloseHandle(log);
    ExitProcess(0);
}
