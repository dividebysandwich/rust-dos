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
 * CreateCompatibleDC on it. rust-dos's own test, written with Wine's
 * test framework; not yet run on Windows 98 itself.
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
    DestroyWindow(hwnd);

    test_window_gone();
}
