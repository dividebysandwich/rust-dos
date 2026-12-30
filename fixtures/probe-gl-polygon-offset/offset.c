/* What an OpenGL driver's polygon offset does to the depth buffer.
 *
 * For each case, a quad of 29x29 pixels whose depth changes by a number of
 * steps of a 16-bit buffer a pixel is drawn without an offset and with it,
 * and the depths of four of its pixels are read back with glReadPixels.
 * C:\PRB\OFFSET.TXT gets a line for each: how far each pixel moved.
 */
#define WIN32_LEAN_AND_MEAN
#include <windows.h>
#include <GL/gl.h>

#define SIZE 64
int _fltused = 1;

void *memset(void *to, int value, size_t n)
{
    volatile unsigned char *p = to;
    while (n--)
        *p++ = (unsigned char)value;
    return to;
}
static HANDLE out;
static char text[1024];

static void put(void)
{
    DWORD written;
    WriteFile(out, text, lstrlenA(text), &written, NULL);
}

typedef struct {
    int right, up; /* The change of the depth for a pixel, in steps. */
    int factor, units; /* In tenths. */
    GLenum kind, mode;
    int on; /* 1 is FILL, 2 is LINE and 4 is POINT. */
} CASE;

static const CASE cases[] = {
#define F GL_QUADS, GL_FILL, 1
    {0, 0, 0, 10, F},       {0, 0, 0, -10, F},     {0, 0, 0, 20, F},
    {0, 0, 0, -20, F},      {0, 0, 0, 170, F},     {0, 0, 0, -170, F},
    {0, 0, 0, 10000, F},    {0, 0, 0, 5, F},       {0, 0, 0, 14, F},
    {0, 0, 0, 16, F},       {0, 0, 10, 0, F},      {0, 0, -10, 0, F},
    {0, 0, 100, 0, F},      {0, 0, -100, -20, F},  {1, 0, 10, 0, F},
    {1, 0, -10, 0, F},      {10, 0, 10, 0, F},     {10, 0, -10, 0, F},
    {-10, 0, 10, 0, F},     {0, 10, 10, 0, F},     {10, 0, -10, -20, F},
    {10, 0, 10, -20, F},    {10, 0, 40, 600, F},   {100, 0, 10, 0, F},
    {100, 0, -10, -20, F},  {60, 80, 10, 0, F},    {60, 80, -10, -20, F},
    {10, 0, 5, 0, F},       {400, 0, -10, -20, F}, {0, 0, 0, -400000, F},
    {10, 0, 10, 40, GL_QUADS, GL_LINE, 1},  {10, 0, 10, 40, GL_QUADS, GL_LINE, 2},
    {10, 0, 10, 40, GL_QUADS, GL_POINT, 1}, {10, 0, 10, 40, GL_QUADS, GL_POINT, 4},
    {10, 0, 10, 40, GL_LINES, GL_FILL, 7},  {10, 0, 10, 40, GL_POINTS, GL_FILL, 7},
    {10, 0, 10, 40, GL_QUADS, GL_FILL, 6},
};

static void corner(const CASE *c, double x, double y)
{
    double at = 32700.25 + c->right * (x - 16.0) + c->up * (y - 16.0);
    glVertex3f((float)(x * 2.0 / SIZE - 1.0), (float)(y * 2.0 / SIZE - 1.0),
               (float)(at * 2.0 / 65535.0 - 1.0));
}

static void draw(const CASE *c, int offset, int *depths)
{
    static const int at[4][2] = {{1, 1}, {8, 1}, {9, 14}, {28, 25}};
    unsigned short d;
    int i;
    glDepthFunc(GL_ALWAYS);
    glClear(GL_COLOR_BUFFER_BIT | GL_DEPTH_BUFFER_BIT);
    glPolygonMode(GL_FRONT_AND_BACK, c->mode);
    glPolygonOffset(c->factor / 10.0f, c->units / 10.0f);
    if (offset && c->on & 1)
        glEnable(GL_POLYGON_OFFSET_FILL);
    if (offset && c->on & 2)
        glEnable(GL_POLYGON_OFFSET_LINE);
    if (offset && c->on & 4)
        glEnable(GL_POLYGON_OFFSET_POINT);
    glBegin(c->kind);
    corner(c, 1.5, 1.5);
    if (c->kind != GL_POINTS)
        corner(c, 30.5, 1.5);
    if (c->kind == GL_QUADS) {
        corner(c, 30.5, 30.5);
        corner(c, 1.5, 30.5);
    }
    glEnd();
    glDisable(GL_POLYGON_OFFSET_FILL);
    glDisable(GL_POLYGON_OFFSET_LINE);
    glDisable(GL_POLYGON_OFFSET_POINT);
    glFinish();
    for (i = 0; i < 4; i++) {
        d = 0x5555;
        glReadPixels(at[i][0], at[i][1], 1, 1, GL_DEPTH_COMPONENT, GL_UNSIGNED_SHORT, &d);
        depths[i] = d;
    }
}

static void name(const char *what, GLenum n)
{
    const char *s = (const char *)glGetString(n);
    wsprintfA(text, "%s: %s\r\n", what, s ? s : "none");
    put();
}

static void probe(void)
{
    static WNDCLASSA class;
    static MSG message;
    static PIXELFORMATDESCRIPTOR wanted;
    DEVMODEA mode;
    HWND window;
    HDC dc;
    HGLRC context;
    int format, i, n;

    ZeroMemory(&mode, sizeof mode);
    mode.dmSize = sizeof mode;
    mode.dmPelsWidth = 640;
    mode.dmPelsHeight = 480;
    mode.dmBitsPerPel = 16;
    mode.dmFields = DM_PELSWIDTH | DM_PELSHEIGHT | DM_BITSPERPEL;
    wsprintfA(text, "mode: %d\r\n", ChangeDisplaySettingsA(&mode, CDS_FULLSCREEN));
    put();
    class.lpfnWndProc = DefWindowProcA;
    class.hInstance = GetModuleHandleA(NULL);
    class.lpszClassName = "offset";
    class.style = CS_OWNDC;
    RegisterClassA(&class);
    window = CreateWindowExA(WS_EX_TOPMOST, "offset", "offset", WS_POPUP | WS_CLIPCHILDREN | WS_CLIPSIBLINGS,
                             0, 0, 640, 480, NULL, NULL, class.hInstance, NULL);
    ShowWindow(window, SW_SHOW);
    SetForegroundWindow(window);
    while (PeekMessageA(&message, NULL, 0, 0, PM_REMOVE))
        DispatchMessageA(&message);
    dc = GetDC(window);
    wanted.nSize = sizeof wanted;
    wanted.nVersion = 1;
    wanted.dwFlags = PFD_DRAW_TO_WINDOW | PFD_SUPPORT_OPENGL | PFD_DOUBLEBUFFER;
    wanted.cColorBits = 16;
    wanted.cDepthBits = 16;
    n = DescribePixelFormat(dc, 1, sizeof wanted, NULL);
    wsprintfA(text, "formats: %d, error %lu, 3dfxogl %d, 3dfxvgl %d\r\n", n, GetLastError(),
              GetModuleHandleA("3dfxogl.dll") != NULL, GetModuleHandleA("3dfxvgl.dll") != NULL);
    put();
    format = ChoosePixelFormat(dc, &wanted);
    if (!format) {
        wsprintfA(text, "ChoosePixelFormat: error %lu\r\n", GetLastError());
        put();
        glGetError();
        format = n ? 1 : 0;
    }
    DescribePixelFormat(dc, format, sizeof wanted, &wanted);
    wsprintfA(text, "format %d: flags %08lX, color %d, depth %d\r\n", format, wanted.dwFlags,
              wanted.cColorBits, wanted.cDepthBits);
    put();
    if (!SetPixelFormat(dc, format, &wanted) || !(context = wglCreateContext(dc)) ||
        !wglMakeCurrent(dc, context)) {
        wsprintfA(text, "no context: %lu\r\n", GetLastError());
        put();
        return;
    }
    name("vendor", GL_VENDOR);
    name("renderer", GL_RENDERER);
    name("version", GL_VERSION);
    glViewport(0, 0, SIZE, SIZE);
    glDisable(GL_DITHER);
    glEnable(GL_DEPTH_TEST);
    for (i = 0; i < (int)(sizeof cases / sizeof cases[0]); i++) {
        const CASE *c = &cases[i];
        int plain[4], moved[4];
        draw(c, 0, plain);
        draw(c, 1, moved);
        wsprintfA(text, "slope %d %d factor %d/10 units %d/10 kind %d mode %04X on %d: plain",
                  c->right, c->up, c->factor, c->units, c->kind, c->mode, c->on);
        put();
        for (n = 0; n < 4; n++) {
            wsprintfA(text, " %d", plain[n]);
            put();
        }
        wsprintfA(text, " moved");
        put();
        for (n = 0; n < 4; n++) {
            wsprintfA(text, " %d", moved[n] - plain[n]);
            put();
        }
        wsprintfA(text, "\r\n");
        put();
    }
    wsprintfA(text, "error: %04X\r\n", glGetError());
    put();
    wglMakeCurrent(NULL, NULL);
    wglDeleteContext(context);
}

void __cdecl start(void)
{
    out = CreateFileA("C:\\PRB\\OFFSET.TXT", GENERIC_WRITE, 0, NULL, CREATE_ALWAYS, 0, NULL);
    probe();
    wsprintfA(text, "done\r\n");
    put();
    CloseHandle(out);
    ExitProcess(0);
}
