/* Host, discover, join and exchange two application messages over Serial. */
#include <windows.h>
#include <objbase.h>
#include <stdio.h>
#include <string.h>

typedef void **Object;
typedef HRESULT (WINAPI *Initialize)(Object *, void *, DWORD);
typedef HRESULT (WINAPI *Open)(Object *, void *, DWORD);
typedef ULONG (WINAPI *Release)(Object *);
typedef BOOL (WINAPI *SessionVisitor)(const DWORD *, DWORD *, DWORD, void *);
typedef HRESULT (WINAPI *Enumerate)(Object *, void *, DWORD, SessionVisitor, void *, DWORD);
typedef HRESULT (WINAPI *CreatePlayer)(Object *, DWORD *, void *, HANDLE, void *, DWORD, DWORD);
typedef HRESULT (WINAPI *Send)(Object *, DWORD, DWORD, DWORD, void *, DWORD);
typedef HRESULT (WINAPI *Receive)(Object *, DWORD *, DWORD *, DWORD, void *, DWORD *);
typedef HRESULT (WINAPI *Close)(Object *);

static const GUID clsid = {0xd1eb6d20,0x8923,0x11d0,{0x9d,0x97,0,0xa0,0xc9,0x0a,0x43,0xcb}};
static const GUID iid = {0x133efe41,0x32dc,0x11d0,{0x9c,0xfb,0,0xa0,0xc9,0x0a,0x43,0xcb}};

static const GUID total = {0x1318f560,0x912c,0x11d0,{0x9d,0xaa,0,0xa0,0xc9,0x0a,0x43,0xcb}};
static const GUID service = {0x07d916c0,0xe0af,0x11cf,{0x9c,0x4e,0,0xa0,0xc9,5,0x42,0x5e}};
static const GUID serial = {0x0f1d6860,0x88d9,0x11cf,{0x9c,0x4e,0,0xa0,0xc9,5,0x42,0x5e}};
static const GUID comport = {0xf2f0ce00,0xe0af,0x11cf,{0x9c,0x4e,0,0xa0,0xc9,5,0x42,0x5e}};
static const GUID tcpip = {0x36e95ee0,0x8577,0x11cf,{0x96,0x0c,0,0x80,0xc7,0x53,0x4e,0x82}};
static const char ping[] = "serial application message";
static const char pong[] = "serial application reply";

static DWORD session[20] = {80};
static int found;

static void put_dword(unsigned char *dst, DWORD n) {
    memcpy(dst, &n, sizeof(n));
}

static void make_address(unsigned char *address, int tcp) {
    memset(address, 0, 120);
    memcpy(address, &total, sizeof(total));
    put_dword(address + 16, 4);
    put_dword(address + 20, tcp ? 80 : 120);
    memcpy(address + 24, &service, sizeof(service));
    put_dword(address + 40, 16);
    memcpy(address + 44, tcp ? &tcpip : &serial, sizeof(serial));
    if (tcp) return;
    memcpy(address + 60, &comport, sizeof(comport));
    put_dword(address + 76, 20);
    put_dword(address + 80, 1);
    put_dword(address + 84, 57600);
}

static BOOL WINAPI visitor(const DWORD *desc, DWORD *timeout, DWORD flags, void *data) {
    (void)timeout;
    (void)data;
    if (flags & 1) return FALSE;
    if (desc) {
        memcpy(session + 2, desc + 2, sizeof(GUID));
        found = 1;
    }
    return TRUE;
}

static int message(Object *play, const char *expected) {
    DWORD deadline = GetTickCount() + 20000;
    while ((LONG)(deadline - GetTickCount()) > 0) {
        char bytes[2048];
        DWORD from = 0, to = 0, size = sizeof(bytes);
        HRESULT hr = ((Receive)(*play)[25])(play, &from, &to, 1, bytes, &size);
        if (SUCCEEDED(hr) && size == strlen(expected) + 1
            && memcmp(bytes, expected, size) == 0) {
            return 1;
        }
        Sleep(25);
    }
    return 0;
}

int WINAPI WinMain(HINSTANCE hi, HINSTANCE prev, LPSTR cmd, int show) {
    unsigned char address[120];
    DWORD player = 0, deadline;
    DWORD name[4] = {16, 0, 0, 0};
    Object *play = 0;
    int tcp = strncmp(cmd, "tcp-", 4) == 0;
    int host = strcmp(tcp ? cmd + 4 : cmd, "host") == 0;
    int passed = 0;
    FILE *log = fopen("C:\\SERIAL.TXT", "w");
    HRESULT hr;
    (void)hi; (void)prev; (void)show;
    if (!log) return 1;
    setvbuf(log, 0, _IONBF, 0);
    hr = CoInitialize(0);
    if (SUCCEEDED(hr)) {
        hr = CoCreateInstance(&clsid, 0, CLSCTX_INPROC_SERVER, &iid, (void **)&play);
    }
    fprintf(log, "create=%08lx\n", (unsigned long)hr);
    if (FAILED(hr)) goto end;
    make_address(address, tcp);
    hr = ((Initialize)(*play)[38])(play, address, 0);
    fprintf(log, "initialize=%08lx\n", (unsigned long)hr);
    if (FAILED(hr)) goto end;
    session[6] = 0xc135820d;
    session[10] = 2;
    session[12] = (DWORD)"Serial regression";
    if (!host) {
        deadline = GetTickCount() + 15000;
        while (!found && (LONG)(deadline - GetTickCount()) > 0) {
            hr = ((Enumerate)(*play)[13])(play, session, 1000, visitor, 0, 0);
            if (FAILED(hr)) break;
        }
        fprintf(log, "discover=%d hr=%08lx\n", found, (unsigned long)hr);
        if (!found) goto end;
    }
    hr = ((Open)(*play)[24])(play, session, host ? 2 : 1);
    fprintf(log, "open=%08lx\n", (unsigned long)hr);
    if (FAILED(hr)) goto end;
    name[2] = (DWORD)(host ? "Host" : "Joiner");
    hr = ((CreatePlayer)(*play)[6])(play, &player, name, 0, 0, 0, 0);
    fprintf(log, "player=%08lx\n", (unsigned long)hr);
    if (FAILED(hr)) goto end;
    if (!host) {
        hr = ((Send)(*play)[26])(play, player, 0, 1, (void *)ping, sizeof(ping));
        fprintf(log, "send=%08lx\n", (unsigned long)hr);
        if (FAILED(hr)) goto end;
    }
    if (!message(play, host ? ping : pong)) goto end;
    fprintf(log, "received=%s\n", host ? "ping" : "pong");
    if (host) {
        hr = ((Send)(*play)[26])(play, player, 0, 1, (void *)pong, sizeof(pong));
        fprintf(log, "reply=%08lx\n", (unsigned long)hr);
        if (FAILED(hr)) goto end;
        Sleep(500);
    }
    hr = ((Close)(*play)[4])(play);
    fprintf(log, "close=%08lx\n", (unsigned long)hr);
    passed = SUCCEEDED(hr);
end:
    if (play) ((Release)(*play)[2])(play);
    fprintf(log, "done=%d\n", passed);
    fclose(log);
    return passed ? 0 : 1;
}
