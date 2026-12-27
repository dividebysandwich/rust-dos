#define COBJMACROS
#define DIRECTDRAW_VERSION 0x0700
#include <windows.h>
#include <ddraw.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

static const GUID ddraw4_id = {
    0x9c59509a, 0x39bd, 0x11d1, {0x8c,0x4a,0x00,0xc0,0x4f,0xd9,0x30,0xc5}
};

static const GUID ddraw2_id = {
    0xb3a6f3e0, 0x2b43, 0x11cf, {0xa2,0xde,0x00,0xaa,0x00,0xb9,0x33,0x56}
};
static const GUID ddraw7_id = {
    0x15e65ec0, 0x3b9c, 0x11d2, {0xb9,0x2f,0x00,0x60,0x97,0x97,0xea,0x5b}
};
static IDirectDraw2 *dd2;
static IDirectDraw7 *dd7;

union buffer {
    DDSURFACEDESC original;
    DDSURFACEDESC2 extended;
    unsigned char bytes[160];
};

static HRESULT get_mode(IDirectDraw *dd, IDirectDraw4 *dd4,
                        unsigned version, void *data)
{
    switch (version) {
    case 1:
        return IDirectDraw_GetDisplayMode(dd, data);
    case 2:
        return IDirectDraw2_GetDisplayMode(dd2, data);
    case 4:
        return IDirectDraw4_GetDisplayMode(dd4, data);
    default:
        return IDirectDraw7_GetDisplayMode(dd7, data);
    }
}

static void check(FILE *log, const char *phase, IDirectDraw *dd,
                  IDirectDraw4 *dd4, unsigned version, unsigned size,
                  int exact)
{
    union buffer with_guard;
    unsigned char *data = exact ? malloc(size) : with_guard.bytes;
    unsigned bytes = exact ? size : sizeof with_guard.bytes;
    unsigned i, tail = 0;
    HRESULT result;

    if (!data) {
        fputs("allocation failed\n", log);
        return;
    }
    memset(data, 0xcc, bytes);
    *(DWORD *)data = size;
    result = get_mode(dd, dd4, version, data);
    for (i = SUCCEEDED(result) ? size : 4; i < bytes; ++i) {
        if (data[i] != 0xcc) {
            ++tail;
        }
    }
    fprintf(log, "%s DD%u size=%u %s hr=%08lx size_out=%lu tail=%u",
            phase, version, size, exact ? "exact" : "guarded",
            (unsigned long)result, (unsigned long)*(DWORD *)data, tail);
    if (SUCCEEDED(result)) {
        for (i = 4; i < size; i += sizeof(DWORD)) {
            fprintf(log, " %08lx", (unsigned long)*(DWORD *)(data + i));
        }
    }
    fputc('\n', log);
    fflush(log);
    if (exact) {
        free(data);
    }
}

static void matrix(FILE *log, const char *phase, IDirectDraw *dd,
                   IDirectDraw4 *dd4)
{
    static const unsigned sizes[] = {0, 107, 108, 109, 123, 124, 125};
    static const unsigned versions[] = {1, 2, 4, 7};
    unsigned i, j;
    for (j = 0; j < sizeof versions / sizeof versions[0]; ++j) {
        unsigned version = versions[j];
        if ((version == 2 && !dd2) || (version == 7 && !dd7)) {
            continue;
        }
        fprintf(log, "%s DD%u null hr=%08lx\n", phase, version,
                (unsigned long)get_mode(dd, dd4, version, NULL));
        for (i = 0; i < sizeof sizes / sizeof sizes[0]; ++i) {
            check(log, phase, dd, dd4, version, sizes[i], 0);
        }
        check(log, phase, dd, dd4, version, version < 4 ? 124 : 108, 1);
    }
}

int WINAPI WinMain(HINSTANCE instance, HINSTANCE previous, LPSTR cmd,
                   int show)
{
    FILE *log = fopen("C:\\PRB\\DDMODE.TXT", "w");
    IDirectDraw *dd = NULL;
    IDirectDraw4 *dd4 = NULL;
    HWND window;
    HRESULT create, query4, result;
    (void)previous;
    (void)cmd;
    (void)show;
    if (!log) {
        return 2;
    }
    fprintf(log, "GetVersion=%08lx\n", (unsigned long)GetVersion());
    create = DirectDrawCreate(NULL, &dd, NULL);
    query4 = FAILED(create) ? create :
        IDirectDraw_QueryInterface(dd, &ddraw4_id, (void **)&dd4);
    fprintf(log, "create=%08lx QI4=%08lx\n",
            (unsigned long)create, (unsigned long)query4);
    if (dd && dd4) {
        result = IDirectDraw_QueryInterface(dd, &ddraw2_id, (void **)&dd2);
        fprintf(log, "QI2=%08lx\n", (unsigned long)result);
        result = IDirectDraw_QueryInterface(dd, &ddraw7_id, (void **)&dd7);
        fprintf(log, "QI7=%08lx\n", (unsigned long)result);
        window = CreateWindow("STATIC", "DDMODE", WS_POPUP | WS_VISIBLE,
                              0, 0, 320, 240, NULL, NULL, instance, NULL);
        result = IDirectDraw4_SetCooperativeLevel(dd4, window, DDSCL_NORMAL);
        fprintf(log, "normal=%08lx\n", (unsigned long)result);
        matrix(log, "desktop", dd, dd4);
        result = IDirectDraw4_SetCooperativeLevel(dd4, window,
            DDSCL_FULLSCREEN | DDSCL_EXCLUSIVE | DDSCL_ALLOWREBOOT);
        fprintf(log, "exclusive=%08lx\n", (unsigned long)result);
        if (SUCCEEDED(result)) {
            result = IDirectDraw4_SetDisplayMode(dd4, 640, 480, 16, 0, 0);
            fprintf(log, "setmode=%08lx\n", (unsigned long)result);
            if (SUCCEEDED(result)) {
                matrix(log, "exclusive", dd, dd4);
            }
            IDirectDraw4_RestoreDisplayMode(dd4);
            IDirectDraw4_SetCooperativeLevel(dd4, window, DDSCL_NORMAL);
        }
        DestroyWindow(window);
    }
    if (dd7) IDirectDraw7_Release(dd7);
    if (dd2) IDirectDraw2_Release(dd2);
    if (dd4) {
        IDirectDraw4_Release(dd4);
    }
    if (dd) {
        IDirectDraw_Release(dd);
    }
    fputs("done\n", log);
    fclose(log);
    return 0;
}
