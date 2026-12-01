/* The wire probe's hooks: every DDE message that a thread of this process
 * gets or is sent, logged with its atoms and the bytes of its global
 * blocks, as the receiver sees them before its window procedure runs.
 *
 * A thread calls wire_hooks() once. WH_GETMESSAGE sees the posted
 * messages that GetMessage or PeekMessage take (and those that
 * PeekMessage only looks at, which are logged without their blocks), and
 * WH_CALLWNDPROC those sent with SendMessage: INITIATE and the ACKs that
 * answer it.
 */
#ifndef WIRE_H
#define WIRE_H

#include "oleprb.h"
#include <dde.h>

static const char *const dde_names[] = {
    "INITIATE", "TERMINATE", "ADVISE", "UNADVISE", "ACK",
    "DATA", "REQUEST", "POKE", "EXECUTE"};

/* A window's class and its process, for the log. */
static void wire_window(const char *what, HWND w)
{
    char cls[64];
    DWORD pid = 0;
    cls[0] = 0;
    if (w != NULL && IsWindow(w)) {
        GetClassNameA(w, cls, sizeof cls);
        GetWindowThreadProcessId(w, &pid);
    }
    say("     %s %08lX class \"%s\" pid %08lX", (DWORD)what, (DWORD)w,
        (DWORD)cls, pid);
}

static void wire_atom(const char *what, DWORD a)
{
    char name[256];
    name[0] = 0;
    if (a != 0)
        GlobalGetAtomNameA((ATOM)a, name, sizeof name);
    say("     %s atom %04lX \"%s\"", (DWORD)what, a, (DWORD)name, 0);
}

static void wire_format(const char *what, DWORD f)
{
    char name[80];
    name[0] = 0;
    if (f >= 0xC000)
        GetClipboardFormatNameA(f, name, sizeof name);
    say("     %s format %04lX \"%s\"", (DWORD)what, f, (DWORD)name, 0);
}

/* The size, flags and first 256 bytes of a global block, in hex and as
 * text, 16 bytes a line.
 */
static void wire_block(const char *what, DWORD h)
{
    char hex[64], text[20];
    BYTE *p;
    DWORD size, i, k;
    if (h == 0) {
        say("     %s: no block", (DWORD)what, 0, 0, 0);
        return;
    }
    size = GlobalSize((HGLOBAL)h);
    say("     %s %08lX: size %lu flags %04lX", (DWORD)what, h, size,
        GlobalFlags((HGLOBAL)h));
    p = (BYTE *)GlobalLock((HGLOBAL)h);
    if (p == NULL) {
        say("     not locked, error %lu", GetLastError(), 0, 0, 0);
        return;
    }
    for (i = 0; i < size && i < 256; i += 16) {
        hex[0] = 0;
        for (k = 0; k < 16 && i + k < size; k++) {
            wsprintfA(hex + lstrlenA(hex), "%02X", p[i + k]);
            text[k] = p[i + k] >= 32 && p[i + k] < 127 ? p[i + k] : '.';
        }
        text[k] = 0;
        say("     %04lX %-32s %s", i, (DWORD)hex, (DWORD)text, 0);
    }
    GlobalUnlock((HGLOBAL)h);
}

/* One DDE message. `how` says how it came: "get", "peek" or "sent". */
static void wire_message(const char *how, HWND to, UINT msg, WPARAM wp,
                         LPARAM lp, int blocks)
{
    UINT lo = 0, hi = 0;
    say("  DDE %s %s to %08lX, wParam %08lX", (DWORD)how,
        (DWORD)dde_names[msg - WM_DDE_FIRST], (DWORD)to, wp);
    say("     lParam %08lX", lp, 0, 0, 0);
    wire_window("to", to);
    wire_window("from", (HWND)wp);
    switch (msg) {
    case WM_DDE_INITIATE:
        wire_atom("application", LOWORD(lp));
        wire_atom("topic", HIWORD(lp));
        return;
    case WM_DDE_TERMINATE:
        return;
    case WM_DDE_REQUEST:
    case WM_DDE_UNADVISE:
        wire_format("asked", LOWORD(lp));
        wire_atom("item", HIWORD(lp));
        return;
    case WM_DDE_EXECUTE:
        if (blocks)
            wire_block("commands", lp);
        return;
    }
    if (msg == WM_DDE_ACK && strcmp(how, "sent") == 0) {
        /* The answer to INITIATE, which is sent, with two atoms. */
        wire_atom("application", LOWORD(lp));
        wire_atom("topic", HIWORD(lp));
        return;
    }
    if (!UnpackDDElParam(msg, lp, &lo, &hi)) {
        say("     UnpackDDElParam failed, error %lu", GetLastError(), 0, 0,
            0);
        return;
    }
    say("     unpacked %08lX %08lX", lo, hi, 0, 0);
    if (msg == WM_DDE_ACK) {
        say("     status %04lX", lo, 0, 0, 0);
        if (hi >= 0xC000 && hi <= 0xFFFF)
            wire_atom("item", hi);
        else if (blocks)
            wire_block("the commands it answers", hi);
        return;
    }
    wire_atom("item", hi);
    if (blocks)
        wire_block(msg == WM_DDE_ADVISE ? "options" : "data", lo);
}

static LRESULT CALLBACK wire_get(int code, WPARAM wp, LPARAM lp)
{
    MSG *m = (MSG *)lp;
    if (code == HC_ACTION && m->message >= WM_DDE_FIRST &&
        m->message <= WM_DDE_LAST)
        wire_message(wp == PM_REMOVE ? "get" : "peek", m->hwnd, m->message,
                     m->wParam, m->lParam, wp == PM_REMOVE);
    return CallNextHookEx(NULL, code, wp, lp);
}

static LRESULT CALLBACK wire_sent(int code, WPARAM wp, LPARAM lp)
{
    CWPSTRUCT *m = (CWPSTRUCT *)lp;
    if (code == HC_ACTION && m->message >= WM_DDE_FIRST &&
        m->message <= WM_DDE_LAST)
        wire_message("sent", m->hwnd, m->message, m->wParam, m->lParam, 1);
    return CallNextHookEx(NULL, code, wp, lp);
}

static void wire_hooks(void)
{
    DWORD t = GetCurrentThreadId();
    HHOOK g = SetWindowsHookExA(WH_GETMESSAGE, wire_get, NULL, t);
    HHOOK s = SetWindowsHookExA(WH_CALLWNDPROC, wire_sent, NULL, t);
    say("-- wire hooks %08lX %08lX, error %lu", (DWORD)g, (DWORD)s,
        GetLastError(), 0);
}

#endif
