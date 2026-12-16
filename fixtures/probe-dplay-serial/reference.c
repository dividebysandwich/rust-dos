#include <windows.h>
#include <objbase.h>
#include <stdio.h>
#include <string.h>

typedef void **Object;
typedef ULONG (WINAPI *Release)(Object *);
typedef BOOL (WINAPI *Visitor)(const GUID *, void *, DWORD, const void *, DWORD, void *);
typedef HRESULT (WINAPI *Enumerate)(Object *, GUID *, Visitor, void *, DWORD);
typedef HRESULT (WINAPI *Initialize)(Object *, void *, DWORD);
typedef struct { DWORD size, flags; const char *short_name, *long_name; } Name;
static GUID iid = {0x133efe41,0x32dc,0x11d0,{0x9c,0xfb,0,0xa0,0xc9,0x0a,0x43,0xcb}};
static FILE *logfile;
static int explicit_address;
static int discover;

static HRESULT create(Object **out) {
    static const GUID clsid = {0xd1eb6d20,0x8923,0x11d0,{0x9d,0x97,0,0xa0,0xc9,0x0a,0x43,0xcb}};
    return CoCreateInstance(&clsid, 0, CLSCTX_INPROC_SERVER, &iid, (void **)out);
}

typedef HRESULT (WINAPI *Open)(Object *, void *, DWORD);
static const GUID comport = {0xf2f0ce00,0xe0af,0x11cf,{0x9c,0x4e,0,0xa0,0xc9,5,0x42,0x5e}};

static DWORD WINAPI cancel_dialog(void *arg) {
    unsigned i;
    (void)arg;
    for (i=0;i<100;++i) {
        HWND dialog = FindWindowA("#32770","Serial Connection");
        if (dialog) {
            PostMessageA(dialog, WM_COMMAND, IDCANCEL, 0);
            return 0;
        }
        Sleep(100);
    }
    return 1;
}
typedef BOOL (WINAPI *ListSession)(const DWORD *, DWORD *, DWORD, void *);
typedef HRESULT (WINAPI *Discover)(Object *, void *, DWORD, ListSession, void *, DWORD);
static BOOL WINAPI discard_session(const DWORD *desc, DWORD *timeout, DWORD flags, void *ctx) {
    (void)desc; (void)timeout; (void)flags; (void)ctx;
    return FALSE;
}

static void attempt(void *original, DWORD port, DWORD baud, int hold, int host) {
    unsigned char address[120];
    DWORD span = sizeof(address), len = 20, settings[5] = {0};
    DWORD session[20] = {80};
    Object *play = 0;
    HANDLE lock = INVALID_HANDLE_VALUE, check = INVALID_HANDLE_VALUE;
    HRESULT hr = create(&play);
    DWORD error = 0;
    if (FAILED(hr)) return;
    settings[0]=port;
    settings[1]=baud;
    if (hold) lock = CreateFileA("COM1",GENERIC_READ | GENERIC_WRITE,0,0,OPEN_EXISTING,0,0);
    memset(address,0,sizeof(address));
    memcpy(address,original,60);
    memcpy(address+20,&span,sizeof(span));
    memcpy(address+60,&comport,sizeof(comport));
    memcpy(address+76,&len,sizeof(len));
    memcpy(address+80,settings,sizeof(settings));
    hr = ((Initialize)(*play)[38])(play,port ? address : original,0);
    if (!hold) {
        check = CreateFileA("COM1",GENERIC_READ | GENERIC_WRITE,0,0,OPEN_EXISTING,0,0);
        if (check == INVALID_HANDLE_VALUE) error = GetLastError();
        else CloseHandle(check);
    }
    fprintf(logfile,"port=%lu baud=%lu held=%d init=%08lx com1_open_error=%lu\n",
            port,baud,lock != INVALID_HANDLE_VALUE,(unsigned long)hr,error);
    if (host && SUCCEEDED(hr)) {
        session[6] = 0xc135820d;
        session[10] = 2;
        session[12] = (DWORD)"local probe";
        if (!port) {
            DWORD tid;
            HANDLE thread = CreateThread(0,0,cancel_dialog,0,0,&tid);
            if (thread) CloseHandle(thread);
        }
        if (discover) {
            hr = ((Discover)(*play)[13])(play,session,500,discard_session,0,0);
        } else {
            hr = ((Open)(*play)[24])(play,session,2);
        }
                check = CreateFileA("COM1",GENERIC_READ | GENERIC_WRITE,0,0,OPEN_EXISTING,0,0);
        error = check == INVALID_HANDLE_VALUE ? GetLastError() : 0;
        if (check != INVALID_HANDLE_VALUE) CloseHandle(check);
        fprintf(logfile,"host=%08lx post_open_com1_error=%lu\n",(unsigned long)hr,error);
    }
    ((Release)(*play)[2])(play);
    if (lock != INVALID_HANDLE_VALUE) CloseHandle(lock);
}

static BOOL WINAPI visitor(const GUID *guid, void *data, DWORD size,
                            const void *name_ptr, DWORD flags, void *context) {
    const Name *name = name_ptr;
    const unsigned char *bytes = data;
    Object *play = 0;
    HRESULT hr;
    DWORD i;
    (void)context;
    fprintf(logfile, "provider=%08lx name=%s flags=%lu size=%lu\n",
            guid->Data1, name->short_name, flags, size);
    for (i = 0; i < size && i < 512; ++i) fprintf(logfile, "%02x", bytes[i]);
    fprintf(logfile, "\n");
    hr = create(&play);
    if (SUCCEEDED(hr)) {
        hr = ((Initialize)(*play)[38])(play, data, 0);
        ((Release)(*play)[2])(play);
    }
    fprintf(logfile, "enum-address initialize=%08lx\n", (unsigned long)hr);
    if (guid->Data1 == 0x0f1d6860 && size == 80) {
        attempt(data,1,57600,0,0);




        attempt(data,explicit_address ? 1 : 0,57600,0,1);
    }
    return TRUE;
}

int WINAPI WinMain(HINSTANCE hi, HINSTANCE prev, LPSTR cmd, int show) {
    Object *play = 0;
    HMODULE dll;
    HRESULT hr;
    (void)hi; (void)prev; (void)cmd; (void)show;
    logfile = fopen("C:\\DPTEST.TXT", "w");
    if (!logfile) return 1; setvbuf(logfile, 0, _IONBF, 0);
    dll = LoadLibraryA("DPLAYX.DLL");
    if (!dll) {
        fprintf(logfile, "load error=%lu\n", GetLastError());
    } else {
        explicit_address = strcmp(cmd, "explicit") == 0;
        discover = strcmp(cmd, "discover") == 0;
        hr = CoInitialize(0); if (SUCCEEDED(hr)) hr = create(&play);
        fprintf(logfile, "query=%08lx\n", (unsigned long)hr);
        if (SUCCEEDED(hr)) {
            hr = ((Enumerate)(*play)[35])(play, 0, visitor, 0, 0);
            fprintf(logfile, "enum=%08lx\n", (unsigned long)hr);
            ((Release)(*play)[2])(play);
        }
    }
    fprintf(logfile, "done\n");
    fclose(logfile);
    return 0;
}
