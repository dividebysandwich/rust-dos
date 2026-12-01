/* Calls into the OLE libraries, for the program and its handler DLL.
 * Every call goes through raw_call, with its arguments in an array of
 * ARGS. It pushes them all, so a function with fewer takes its own and
 * leaves the rest, which tells how many it takes. A wrong prototype shows
 * in the log, and can't upset the caller's stack.
 */
#ifndef OLECALL_H
#define OLECALL_H

#define ARGS 12

extern DWORD raw_call(void *f, const DWORD *args, int *taken);
#pragma aux raw_call = \
    "push ebp" \
    "mov  ebp,esp" \
    "push dword ptr [esi+44]" \
    "push dword ptr [esi+40]" \
    "push dword ptr [esi+36]" \
    "push dword ptr [esi+32]" \
    "push dword ptr [esi+28]" \
    "push dword ptr [esi+24]" \
    "push dword ptr [esi+20]" \
    "push dword ptr [esi+16]" \
    "push dword ptr [esi+12]" \
    "push dword ptr [esi+8]" \
    "push dword ptr [esi+4]" \
    "push dword ptr [esi]" \
    "call eax" \
    "mov  ecx,esp" \
    "sub  ecx,ebp" \
    "add  ecx,48" \
    "sar  ecx,2" \
    "mov  [edi],ecx" \
    "mov  esp,ebp" \
    "pop  ebp" \
    __parm [eax] [esi] [edi] \
    __value [eax] \
    __modify [eax ecx edx]

/* Calls `f`, named `name`, with `n` arguments, and logs the call before
 * and its result after, so the callbacks made inside it are between the
 * two. A missing function gives DEADh.
 */
static DWORD logged_call(const char *name, void *f, int n, const DWORD *args)
{
    DWORD r, error;
    int taken = -1;
    if (f == NULL) {
        say("   %s: isn't exported, not called", (DWORD)name, 0, 0, 0);
        return 0xDEAD;
    }
    say("-> %s", (DWORD)name, 0, 0, 0);
    SetLastError(0);
    r = raw_call(f, args, &taken);
    error = GetLastError();
    say("<- %s gave %lu (%08lXh), last error %lu", (DWORD)name, r, r, error);
    if (taken != n)
        say("   WRONG ARGUMENTS: %s takes %ld, called with %ld: no result",
            (DWORD)name, taken, n, 0);
    return r;
}

#endif
