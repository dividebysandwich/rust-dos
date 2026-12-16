#include <windows.h>
#include <stdio.h>

static HWND window;
static UINT timer_id = 5;
static int operation;
static volatile DWORD changed;
static volatile DWORD posted;
static volatile BOOL changed_ok;

static DWORD WINAPI worker(LPVOID unused)
{
    Sleep(120);
    if (operation == 1)
        changed_ok = KillTimer(window, timer_id);
    else if (operation == 2)
        changed_ok = SetTimer(window, timer_id, 550, NULL) != 0;
    changed = GetTickCount();
    Sleep(850);
    posted = GetTickCount();
    PostMessage(window, WM_APP, 0, 0);
    return 0;
}

static void drain(void)
{
    MSG msg;
    while (PeekMessage(&msg, NULL, 0, 0, PM_REMOVE))
        DispatchMessage(&msg);
    GetQueueStatus(QS_ALLINPUT);
}

static void run(FILE *out, const char *name, int mode)
{
    MSG m;
    BOOL ok;
    DWORD start, end, tid, status;
    HANDLE thread = NULL;

    drain();
    changed = posted = 0;
    changed_ok = FALSE;
    operation = mode;
    if (mode)
        thread = CreateThread(NULL, 0, worker, NULL, 0, &tid);
    if ((mode && !thread) || !SetTimer(window, timer_id, 400, NULL)) {
        fprintf(out, "%s setup failed\n", name);
        return;
    }
    start = GetTickCount();
    ok = WaitMessage();
    end = GetTickCount();
    status = GetQueueStatus(QS_TIMER | QS_POSTMESSAGE);
    fprintf(out, "%s ok=%d changed=%d before-original=%d near-original=%d "
        "after-original=%d posted-before-return=%d status=%08lx",
        name, !!ok, !!changed_ok, end - start < 300,
        end - start >= 300 && end - start < 530, end - start >= 530,
        posted && posted - start <= end - start, status);
    fprintf(out, " timer=%d", !!PeekMessage(&m, window, WM_TIMER, WM_TIMER, PM_REMOVE));
    fprintf(out, " post=%d\n", !!PeekMessage(&m, window, WM_APP, WM_APP, PM_REMOVE));
    KillTimer(window, timer_id);
    if (thread) {
        WaitForSingleObject(thread, INFINITE);
        CloseHandle(thread);
    }
}

int WINAPI WinMain(HINSTANCE inst, HINSTANCE prev, LPSTR cmd, int show)
{
    FILE *out;
    Sleep(16000);
    out = fopen("C:\\PROBE.TXT", "w");
    window = CreateWindow("STATIC", "Input", WS_VISIBLE | WS_POPUP | SS_NOTIFY,
        0, 0, 500, 400, NULL, NULL, inst, NULL);
    Sleep(200);
    run(out, "control", 0);
    run(out, "cancel", 1);
    run(out, "replace", 2);
    fprintf(out, "done\n");
    fclose(out);
    return 0;
}
