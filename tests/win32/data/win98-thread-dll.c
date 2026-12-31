#include <windows.h>

static DWORD attach, detach, armed, seen;

__declspec(dllexport) DWORD WINAPI depth(DWORD reason) {
    if (!reason) armed = 1;
    if (reason == 1) return seen;
    return reason == DLL_THREAD_ATTACH ? attach : detach;
}

/* Log only the stack depth of our own callbacks. */
__declspec(naked) BOOL WINAPI entry(HINSTANCE dll, DWORD reason, void *p) {
    __asm {
        mov eax, fs:[4]
        sub eax, esp
        cmp dword ptr [esp+8], 2
        jne other
        mov attach, eax
        mov detach, 0
        mov seen, 0
        cmp armed, 1
        jne other
        mov armed, 0
        mov edx, fs:[4]
        cmp dword ptr [edx-96], 34567
        jne check_arg
        or seen, 1
    check_arg:
        cmp dword ptr [edx-96], 12345
        jne check_saved
        or seen, 2
    check_saved:
        cmp dword ptr [edx-8], 12345
        jne other
        or seen, 4
        mov dword ptr [edx-8], 56789
    other:
        cmp dword ptr [esp+8], 3
        jne finished
        mov detach, eax
    finished:
        mov eax, 1
        ret 12
    }
}
