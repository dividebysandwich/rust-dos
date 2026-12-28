#include <windows.h>
#include <stdio.h>

static FILE *log_file;

static LPCSTR number(WORD value)
{
    return (LPCSTR)MAKELONG(value, 0);
}

static ATOM register_class(HINSTANCE instance, LPCSTR name)
{
    static WNDCLASS wc;
    wc.hInstance = instance;
    wc.lpfnWndProc = DefWindowProc;
    wc.lpszClassName = name;
    return RegisterClass(&wc);
}

static void inspect_class(HINSTANCE instance, const char *label, LPCSTR name)
{
    WNDCLASS wc;
    HWND window;
    char actual[64];
    BOOL info = GetClassInfo(instance, name, &wc);
    window = CreateWindow(name, "Integer class probe", WS_OVERLAPPED,
                          0, 0, 100, 100, NULL, NULL, instance, NULL);
    actual[0] = 0;
    if (window) {
        GetClassName(window, actual, sizeof(actual));
        DestroyWindow(window);
    }
    fprintf(log_file, "%s info=%d create=%d name=%s\n",
            label, !!info, window != NULL, actual);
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

    atom = register_class(instance, number(500));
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

    atom = register_class(instance, "AtomProbeClass");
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

    fputs("done\n", log_file);
    fclose(log_file);
    return 0;
}
