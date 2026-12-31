#include <windows.h>

static DWORD attach, detach;

__declspec(dllexport) DWORD WINAPI depth(DWORD reason) {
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
    other:
        cmp dword ptr [esp+8], 3
        jne finished
        mov detach, eax
    finished:
        mov eax, 1
        ret 12
    }
}
