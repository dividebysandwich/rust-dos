/*
 * The DCs of USER's cache after ReleaseDC: a window without CS_OWNDC or
 * CS_CLASSDC draws through one of the cache's DCs, and ReleaseDC gives
 * it back to the cache. Windows keeps the cache's DCs: the handle a
 * program released stays a DC of the display, with its attributes back
 * at their defaults, and GetDC hands it out again. Wine's dce.c, which
 * Wine runs on Windows, shows the reset, the second ReleaseDC that
 * fails and GetDCEx giving the released handle back. Interstate '76,
 * a Windows 95 game, shows the rest: it keeps the handle of a GetDC it
 * released at startup and makes its menus' memory DCs with
 * CreateCompatibleDC on it. DeleteDC and DeleteObject on a DC of the
 * cache, released or still out, return TRUE and leave it in the cache.
 * rust-dos's own test, written with Wine's test framework. test_delete's
 * calls, in tests/win32/data/win98-deletedc-cache.c, gave its results on
 * Windows 98 SE; the rest hasn't run on Windows 98 itself.
 *
 * Copyright the rust-dos authors
 *
 * This library is free software; you can redistribute it and/or
 * modify it under the terms of the GNU Lesser General Public
 * License as published by the Free Software Foundation; either
 * version 2.1 of the License, or (at your option) any later version.
 */

#include <stdarg.h>
#include <stdio.h>
#include <string.h>

#include "windef.h"
#include "winbase.h"
#include "wingdi.h"
#include "winuser.h"

#include "wine/test.h"

static HWND make_window(int x)
{
    return CreateWindowA("dcecache_class", NULL, WS_OVERLAPPED | WS_VISIBLE, x, 0, 100, 100,
                         0, 0, GetModuleHandleA(0), NULL);
}

/* A released DC is still a DC of the display. */
static void test_released_dc(HWND hwnd)
{
    HDC hdc, mem, screen;
    int bits;

    screen = GetDC(0);
    bits = GetDeviceCaps(screen, BITSPIXEL);
    ReleaseDC(0, screen);

    hdc = GetDC(hwnd);
    ok(hdc != 0, "GetDC failed\n");
    ok(ReleaseDC(hwnd, hdc), "ReleaseDC failed\n");

    ok(GetObjectType(hdc) == OBJ_DC, "released DC has type %lu\n", GetObjectType(hdc));
    ok(GetDeviceCaps(hdc, BITSPIXEL) == bits, "released DC has %d bits, the screen %d\n",
       GetDeviceCaps(hdc, BITSPIXEL), bits);

    mem = CreateCompatibleDC(hdc);
    ok(mem != 0, "CreateCompatibleDC on a released DC failed, error %lu\n", GetLastError());
    if (mem)
    {
        ok(GetObjectType(mem) == OBJ_MEMDC, "got type %lu\n", GetObjectType(mem));
        ok(DeleteDC(mem), "DeleteDC failed\n");
    }

    ok(!ReleaseDC(hwnd, hdc), "second ReleaseDC should fail\n");
}

/* GetDC hands the released DC out again, with its attributes reset. */
static void test_reuse(HWND hwnd)
{
    HDC hdc, again;

    hdc = GetDC(hwnd);
    SetROP2(hdc, R2_WHITE);
    ReleaseDC(hwnd, hdc);

    again = GetDC(hwnd);
    ok(again == hdc, "got %p, released %p\n", again, hdc);
    ok(GetROP2(again) == R2_COPYPEN, "ROP2 %d after release\n", GetROP2(again));
    ReleaseDC(hwnd, again);
}

/* A DC still out when its window goes goes back to the cache. */
static void test_window_gone(void)
{
    HWND hwnd = make_window(300);
    HDC hdc, mem;

    hdc = GetDC(hwnd);
    ok(hdc != 0, "GetDC failed\n");
    DestroyWindow(hwnd);

    ok(GetObjectType(hdc) == OBJ_DC, "DC of a destroyed window has type %lu\n",
       GetObjectType(hdc));
    mem = CreateCompatibleDC(hdc);
    ok(mem != 0, "CreateCompatibleDC failed, error %lu\n", GetLastError());
    if (mem) DeleteDC(mem);
}

/* DeleteDC and DeleteObject return TRUE on a DC of the cache and leave
 * it there, whether ReleaseDC gave it back or it is still out. */
static void test_delete(HWND hwnd)
{
    HDC hdc, again, mem;

    hdc = GetDC(hwnd);
    ReleaseDC(hwnd, hdc);
    ok(DeleteDC(hdc), "DeleteDC on a released cache DC failed\n");
    ok(GetObjectType(hdc) == OBJ_DC, "deleted cache DC has type %lu\n", GetObjectType(hdc));
    mem = CreateCompatibleDC(hdc);
    ok(mem != 0, "CreateCompatibleDC on a deleted cache DC failed, error %lu\n", GetLastError());
    if (mem) DeleteDC(mem);
    again = GetDC(hwnd);
    ok(again == hdc, "got %p, deleted %p\n", again, hdc);
    ReleaseDC(hwnd, again);

    hdc = GetDC(hwnd);
    ReleaseDC(hwnd, hdc);
    ok(DeleteObject(hdc), "DeleteObject on a released cache DC failed\n");
    ok(GetObjectType(hdc) == OBJ_DC, "deleted cache DC has type %lu\n", GetObjectType(hdc));
    again = GetDC(hwnd);
    ok(again == hdc, "got %p, deleted %p\n", again, hdc);
    ReleaseDC(hwnd, again);

    hdc = GetDC(hwnd);
    ok(DeleteDC(hdc), "DeleteDC on a cache DC still out failed\n");
    ok(GetObjectType(hdc) == OBJ_DC, "deleted cache DC has type %lu\n", GetObjectType(hdc));
    ok(ReleaseDC(hwnd, hdc), "ReleaseDC after DeleteDC failed\n");
    again = GetDC(hwnd);
    ok(again == hdc, "got %p, deleted %p\n", again, hdc);
    ReleaseDC(hwnd, again);

    hdc = GetDC(hwnd);
    ok(DeleteObject(hdc), "DeleteObject on a cache DC still out failed\n");
    ok(GetObjectType(hdc) == OBJ_DC, "deleted cache DC has type %lu\n", GetObjectType(hdc));
    ok(ReleaseDC(hwnd, hdc), "ReleaseDC after DeleteObject failed\n");

    /* Deleted and not given back, the DC stays out. */
    hdc = GetDC(hwnd);
    ok(DeleteDC(hdc), "DeleteDC on a cache DC never released failed\n");
    again = GetDC(hwnd);
    ok(again != hdc, "GetDC gave the deleted DC %p, still out\n", hdc);
    ok(ReleaseDC(hwnd, again), "ReleaseDC of the next DC failed\n");
    ok(ReleaseDC(hwnd, hdc), "ReleaseDC of the deleted DC failed\n");

    hdc = GetDC(0);
    ok(DeleteDC(hdc), "DeleteDC on the screen's DC failed\n");
    ok(GetObjectType(hdc) == OBJ_DC, "deleted screen DC has type %lu\n", GetObjectType(hdc));
    ok(ReleaseDC(0, hdc), "ReleaseDC after DeleteDC on the screen's DC failed\n");
}

START_TEST(dcecache)
{
    WNDCLASSA cls;
    HWND hwnd;

    memset(&cls, 0, sizeof(cls));
    cls.style = CS_DBLCLKS;
    cls.lpfnWndProc = DefWindowProcA;
    cls.hInstance = GetModuleHandleA(0);
    cls.hCursor = LoadCursorA(0, IDC_ARROW);
    cls.hbrBackground = GetStockObject(WHITE_BRUSH);
    cls.lpszClassName = "dcecache_class";
    RegisterClassA(&cls);

    hwnd = make_window(0);
    test_released_dc(hwnd);
    test_reuse(hwnd);
    test_delete(hwnd);
    DestroyWindow(hwnd);

    test_window_gone();
}
