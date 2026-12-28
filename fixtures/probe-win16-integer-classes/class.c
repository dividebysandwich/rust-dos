#include <windows.h>
#include <stdio.h>

static FILE *log_file;

static LPCSTR number(WORD value)
{
    return (LPCSTR)MAKELONG(value, 0);
}

static ATOM register_with_menu(HINSTANCE instance, LPCSTR name, LPCSTR menu)
{
    static WNDCLASS wc;
    wc.hInstance = instance;
    wc.lpfnWndProc = DefWindowProc;
    wc.lpszClassName = name;
    wc.lpszMenuName = menu;
    return RegisterClass(&wc);
}

static ATOM register_class(HINSTANCE instance, LPCSTR name)
{
    return register_with_menu(instance, name, NULL);
}

static void inspect_class(HINSTANCE instance, const char *label, LPCSTR name)
{
    WNDCLASS wc;
    HWND window;
    BOOL found = FALSE;
    WORD window_atom = 0;
    char actual[64];
    BOOL info = GetClassInfo(instance, name, &wc);
    window = CreateWindow(name, "Integer class probe", WS_OVERLAPPED,
                          0, 0, 100, 100, NULL, NULL, instance, NULL);
    actual[0] = 0;
    if (window) {
        GetClassName(window, actual, sizeof(actual));
        found = FindWindow(name, "Integer class probe") == window;
        window_atom = GetClassWord(window, GCW_ATOM);
        DestroyWindow(window);
    }
    fprintf(log_file, "%s info=%d create=%d find=%d name=%s",
            label, !!info, window != NULL, !!found, actual);
    if (info) {
        DWORD menu = (DWORD)wc.lpszMenuName;
        if (HIWORD(menu)) {
            fprintf(log_file, " menu=%Fs", wc.lpszMenuName);
        } else {
            fprintf(log_file, " menu=%u", LOWORD(menu));
        }
    }
    fprintf(log_file, " atom=%04X\n", window_atom);
}

int PASCAL WinMain(HINSTANCE instance, HINSTANCE previous, LPSTR cmd, int show)
{
    ATOM atom, global;
    BOOL removed;

    (void)previous;
    (void)cmd;
    (void)show;
    log_file = fopen("C:\\PRB\\CLSFIX.TXT", "w");
    if (!log_file)
        return 1;

    atom = register_with_menu(instance, number(500), number(37));
    fprintf(log_file, "register integer 500=%04X\n", atom);
    inspect_class(instance, "integer 500", number(500));
    inspect_class(instance, "text #500", "#500");
    fprintf(log_file, "duplicate #500=%04X\n",
            register_class(instance, "#500"));
    removed = UnregisterClass(number(500), instance);
    fprintf(log_file, "unregister integer 500=%d\n", !!removed);
    inspect_class(instance, "integer 500 removed", number(500));

    atom = register_class(instance, "#501");
    fprintf(log_file, "register text #501=%04X\n", atom);
    inspect_class(instance, "integer 501", number(501));
    inspect_class(instance, "text #501", "#501");
    removed = UnregisterClass("#501", instance);
    fprintf(log_file, "unregister text #501=%d\n", !!removed);

    atom = register_with_menu(instance, "AtomProbeClass", "ProbeMenu");
    fprintf(log_file, "register named class=%04X\n", atom);
    if (atom)
        inspect_class(instance, "returned class atom", number(atom));
    UnregisterClass("AtomProbeClass", instance);

    global = GlobalAddAtom("AtomProbeGlobal");
    fprintf(log_file, "global atom=%04X registration=%04X\n",
            global, register_class(instance, number(global)));
    inspect_class(instance, "global atom lookup", number(global));
    inspect_class(instance, "global text lookup", "AtomProbeGlobal");
    UnregisterClass(number(global), instance);
    if (global)
        GlobalDeleteAtom(global);

    {
        static const char *names[] = {
            "#000500", "#+500", "#500x", "# 500", "#-1", "#0",
            "#1", "#32768", "#49151", "#49152", "#65535", "#65536"
        };
        unsigned i;
        for (i = 0; i < sizeof(names) / sizeof(names[0]); ++i) {
            atom = register_class(instance, names[i]);
            fprintf(log_file, "register %s=%04X\n", names[i], atom);
            if (atom) {
                inspect_class(instance, "text lookup", names[i]);
                inspect_class(instance, "atom lookup", number(atom));
                UnregisterClass(names[i], instance);
            }
        }
        atom = register_class(instance, number(0xBFFF));
        fprintf(log_file, "register integer 49151=%04X\n", atom);
        if (atom)
            UnregisterClass(number(0xBFFF), instance);
        fprintf(log_file, "register integer 49152=%04X\n",
                register_class(instance, number(0xC000)));
    }

    {
        HINSTANCE other = LoadLibrary("SHELL.DLL");
        ATOM first = register_with_menu(instance, number(503), number(23));
        ATOM second = 0;
        if (other >= 32)
            second = register_with_menu(other, "#503", number(24));
        fprintf(log_file, "two modules loaded=%d first=%04X second=%04X\n",
                other >= 32, first, second);
        inspect_class(instance, "first module", "#0503");
        if (second) {
            inspect_class(other, "second module", number(503));
            UnregisterClass(number(503), other);
        }
        inspect_class(instance, "first after second removed", number(503));
        UnregisterClass(number(503), instance);
        if (other >= 32)
            FreeLibrary(other);
    }
    fputs("done\n", log_file);
    fclose(log_file);
    return 0;
}
