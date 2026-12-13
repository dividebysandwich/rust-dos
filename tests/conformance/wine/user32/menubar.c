/*
 * The room a top-level window's menu bar takes: none for a menu with no
 * items, SM_CYMENU once it has one. Demise's Visual Basic 6 main window
 * sets such an empty menu. rust-dos's own test, written with Wine's test
 * framework; fixtures/probe-empty-menu-bar has its results on Windows 98
 * SE.
 *
 * Copyright the rust-dos authors
 *
 * This library is free software; you can redistribute it and/or
 * modify it under the terms of the GNU Lesser General Public
 * License as published by the Free Software Foundation; either
 * version 2.1 of the License, or (at your option) any later version.
 */

#include <stdarg.h>

#include "windef.h"
#include "winbase.h"
#include "wingdi.h"
#include "winuser.h"

#include "wine/test.h"

/* The client area's height and its top on the screen. */
static void client(HWND w, int *height, int *top)
{
    RECT r;
    POINT p = {0, 0};
    GetClientRect(w, &r);
    ClientToScreen(w, &p);
    *height = r.bottom;
    *top = p.y;
}

static void test_empty_menu_bar(void)
{
    WNDCLASSA wc = {0};
    HWND w;
    HMENU m;
    int cy = GetSystemMetrics(SM_CYMENU), h, top;

    wc.lpfnWndProc = DefWindowProcA;
    wc.hInstance = GetModuleHandleA(0);
    wc.lpszClassName = "MenuBarTest";
    RegisterClassA(&wc);
    w = CreateWindowExA(0, "MenuBarTest", "t", WS_POPUP | WS_VISIBLE, 10, 10, 300, 200,
                        0, 0, wc.hInstance, 0);
    ok(w != 0, "CreateWindowExA failed\n");

    client(w, &h, &top);
    ok(h == 200 && top == 10, "no menu: client %d high at %d\n", h, top);

    m = CreateMenu();
    ok(SetMenu(w, m), "SetMenu failed\n");
    ok(GetMenu(w) == m, "GetMenu gave %p\n", GetMenu(w));
    client(w, &h, &top);
    ok(h == 200 && top == 10, "empty menu: client %d high at %d\n", h, top);

    SetWindowPos(w, 0, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_FRAMECHANGED);
    client(w, &h, &top);
    ok(h == 200 && top == 10, "empty menu, frame changed: client %d high at %d\n", h, top);
    ok(SendMessageA(w, WM_NCHITTEST, 0, MAKELPARAM(20, 15)) == HTCLIENT,
       "empty menu: the top is %ld\n", (long)SendMessageA(w, WM_NCHITTEST, 0, MAKELPARAM(20, 15)));

    ok(AppendMenuA(m, MF_STRING, 100, "File"), "AppendMenuA failed\n");
    DrawMenuBar(w);
    client(w, &h, &top);
    ok(h == 200 - cy && top == 10 + cy, "one item: client %d high at %d\n", h, top);
    ok(SendMessageA(w, WM_NCHITTEST, 0, MAKELPARAM(20, 15)) == HTMENU,
       "one item: the top is %ld\n", (long)SendMessageA(w, WM_NCHITTEST, 0, MAKELPARAM(20, 15)));

    ok(DeleteMenu(m, 0, MF_BYPOSITION), "DeleteMenu failed\n");
    DrawMenuBar(w);
    client(w, &h, &top);
    ok(h == 200 && top == 10, "item deleted: client %d high at %d\n", h, top);

    /* AppendMenu and DeleteMenu with no DrawMenuBar after them: the
     * frame stays as it was until DrawMenuBar computes it again. */
    ok(AppendMenuA(m, MF_STRING, 100, "File"), "AppendMenuA failed\n");
    client(w, &h, &top);
    ok(h == 200 && top == 10, "appended, no DrawMenuBar: client %d high at %d\n", h, top);
    ok(SendMessageA(w, WM_NCHITTEST, 0, MAKELPARAM(20, 15)) == HTCLIENT,
       "appended, no DrawMenuBar: the top is %ld\n",
       (long)SendMessageA(w, WM_NCHITTEST, 0, MAKELPARAM(20, 15)));
    DrawMenuBar(w);
    ok(DeleteMenu(m, 0, MF_BYPOSITION), "DeleteMenu failed\n");
    client(w, &h, &top);
    ok(h == 200 - cy && top == 10 + cy, "deleted, no DrawMenuBar: client %d high at %d\n", h,
       top);
    ok(SendMessageA(w, WM_NCHITTEST, 0, MAKELPARAM(20, 15)) == HTMENU,
       "deleted, no DrawMenuBar: the top is %ld\n",
       (long)SendMessageA(w, WM_NCHITTEST, 0, MAKELPARAM(20, 15)));
    DrawMenuBar(w);
    client(w, &h, &top);
    ok(h == 200 && top == 10, "deleted again: client %d high at %d\n", h, top);

    /* An overlapped window: the frame and the caption, no menu bar. */
    SetWindowLongA(w, GWL_STYLE, WS_OVERLAPPEDWINDOW | WS_VISIBLE);
    SetWindowPos(w, 0, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_FRAMECHANGED);
    client(w, &h, &top);
    ok(h == 200 - 2 * GetSystemMetrics(SM_CYFRAME) - GetSystemMetrics(SM_CYCAPTION),
       "overlapped, empty menu: client %d high\n", h);

    DestroyWindow(w);
}

START_TEST(menubar)
{
    test_empty_menu_bar();
}
