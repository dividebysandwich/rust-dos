/* hog: commits as many MB as C:\PRB\ARG.TXT says, then runs MEM.EXE
 * beside it and holds the memory until that has ended. */
#include <windows.h>
#include <stdio.h>

int main(void)
{
    int i, n = 0;
    FILE *arg = fopen("C:\\PRB\\ARG.TXT", "r");
    STARTUPINFOA s = { sizeof s };
    PROCESS_INFORMATION p;

    if (!arg)
        return 3;
    fscanf(arg, "%d", &n);
    fclose(arg);

    for (i = 0; i < n; i++)
        if (!VirtualAlloc(NULL, 0x100000, MEM_RESERVE | MEM_COMMIT, PAGE_READWRITE))
            return 1;
    if (!CreateProcessA(NULL, "C:\\PRB\\MEM.EXE", NULL, NULL, FALSE, 0, NULL, NULL, &s, &p))
        return 2;
    WaitForSingleObject(p.hProcess, INFINITE);
    Sleep(60000);
    return 0;
}
