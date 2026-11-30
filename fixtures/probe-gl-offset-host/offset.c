/* Where OpenGL's polygon offset leaves the depth, for rust-dos's own
 * Windows ONLY: it ends at once on any Windows that isn't a 95, 98 or Me,
 * before it makes a window.
 *
 * Each row of rows.h (rows.py makes it) is drawn in two cells of 16x16
 * pixels, A and B, in red and without a comparison. Then every cell gets
 * two quads without an offset that write no depth: a blue one that
 * covers what is nearer than the cell's lowest depth, and a yellow one
 * that covers what is farther than its highest. A pixel that stays red
 * has a depth between the two. A yellow one can also be one that wasn't
 * drawn, as the cleared depth is the farthest there is. So only the
 * card's own depth comparison is used, and no depth is read back.
 *
 * The window is 128x48 pixels in the screen's top left corner: 8 cells
 * across, and 3 up. Cell A of row n (from 0) is cell 2 * n, and its cell
 * B is cell 2 * n + 1, counted from the bottom left and along x.
 * OFFSET.TXT in C:\ has the strings of OpenGL, the pixel format, the
 * color that glReadPixels gives for each cell's pixel, and the errors.
 * Its last line is "end". It's a second look at the picture, through
 * the emulator's own glReadPixels: the picture is the result.
 */
#define WIN32_LEAN_AND_MEAN
#include <windows.h>
#include <GL/gl.h>

#define CELL 16
#define ACROSS 8
#define WIDTH 128
#define HEIGHT 48

typedef struct {
    GLenum kind, mode;
    int on; /* 1 is FILL, 2 is LINE and 4 is POINT. */
    int factor, units;
    double at; /* The depth at the cell's corner, in steps. */
    int along, up; /* Its change for a pixel along x and along y. */
    int x, y; /* The pixel looked at. */
    int range[4]; /* Cell A's lowest and highest depth, and cell B's. */
} ROW;

#include "rows.h"

#define ROWS ((int)(sizeof rows / sizeof rows[0]))

int _fltused = 1;

static HANDLE out;
static char text[1024];
static PIXELFORMATDESCRIPTOR wanted, got;

static void put(void)
{
    DWORD written;
    WriteFile(out, text, lstrlenA(text), &written, NULL);
    FlushFileBuffers(out);
}

static void put_string(const char *what, GLenum name)
{
    const char *value = (const char *)glGetString(name);
    /* wsprintfA writes at most 1024 bytes with the last 0. */
    wsprintfA(text, "%s: %s\r\n", what, value ? value : "none");
    put();
}

/* A vertex at a place in the window's pixels, from its bottom left, with
 * its depth in steps of 1/65535. */
static void vertex(double x, double y, double depth)
{
    glVertex3f((float)(x * 2.0 / WIDTH - 1.0), (float)(y * 2.0 / HEIGHT - 1.0),
               (float)(depth * 2.0 / 65535.0 - 1.0));
}

static int cell_x(int cell)
{
    return cell % ACROSS * CELL;
}

static int cell_y(int cell)
{
    return cell / ACROSS * CELL;
}

/* A vertex of the row's shape, at (x, y) in its cell. */
static void corner(const ROW *r, int cell, double x, double y)
{
    vertex(cell_x(cell) + x, cell_y(cell) + y, r->at + r->along * x + r->up * y);
}

static void shape(const ROW *r, int cell)
{
    glBegin(r->kind);
    corner(r, cell, 1.5, 8.5);
    corner(r, cell, 14.5, 8.5);
    if (r->kind == GL_QUADS) {
        corner(r, cell, 14.5, 14.5);
        corner(r, cell, 1.5, 14.5);
    }
    glEnd();
}

/* A quad over the whole cell. The quarter step keeps its depth off the
 * half steps. */
static void cover(int cell, int steps)
{
    int x = cell_x(cell), y = cell_y(cell);
    double depth = steps + 0.25;
    glBegin(GL_QUADS);
    vertex(x, y, depth);
    vertex(x + CELL, y, depth);
    vertex(x + CELL, y + CELL, depth);
    vertex(x, y + CELL, depth);
    glEnd();
}

static void draw(void)
{
    int n, side;
    glViewport(0, 0, WIDTH, HEIGHT);
    glDisable(GL_DITHER);
    glEnable(GL_DEPTH_TEST);
    glClearColor(0.0f, 0.0f, 0.0f, 0.0f);
    glClearDepth(1.0);
    glClear(GL_COLOR_BUFFER_BIT | GL_DEPTH_BUFFER_BIT);

    glDepthFunc(GL_ALWAYS);
    glColor3f(1.0f, 0.0f, 0.0f);
    for (n = 0; n < ROWS; n++) {
        const ROW *r = &rows[n];
        glPolygonOffset((float)r->factor, (float)r->units);
        glPolygonMode(GL_FRONT_AND_BACK, r->mode);
        if (r->on & 1)
            glEnable(GL_POLYGON_OFFSET_FILL);
        if (r->on & 2)
            glEnable(GL_POLYGON_OFFSET_LINE);
        if (r->on & 4)
            glEnable(GL_POLYGON_OFFSET_POINT);
        shape(r, 2 * n);
        shape(r, 2 * n + 1);
        glDisable(GL_POLYGON_OFFSET_FILL);
        glDisable(GL_POLYGON_OFFSET_LINE);
        glDisable(GL_POLYGON_OFFSET_POINT);
    }

    glPolygonMode(GL_FRONT_AND_BACK, GL_FILL);
    glDepthMask(GL_FALSE);
    glDepthFunc(GL_GREATER);
    glColor3f(0.0f, 0.0f, 1.0f);
    for (n = 0; n < ROWS; n++)
        for (side = 0; side < 2; side++)
            cover(2 * n + side, rows[n].range[2 * side]);
    glDepthFunc(GL_LESS);
    glColor3f(1.0f, 1.0f, 0.0f);
    for (n = 0; n < ROWS; n++)
        for (side = 0; side < 2; side++)
            cover(2 * n + side, rows[n].range[2 * side + 1]);
    glFinish();
}

static void read_back(void)
{
    int n, side;
    for (n = 0; n < ROWS; n++)
        for (side = 0; side < 2; side++) {
            static unsigned char pixel[4];
            int cell = 2 * n + side;
            int x = cell_x(cell) + rows[n].x, y = cell_y(cell) + rows[n].y;
            pixel[0] = pixel[1] = pixel[2] = pixel[3] = 0x55;
            glReadPixels(x, y, 1, 1, GL_RGBA, GL_UNSIGNED_BYTE, pixel);
            wsprintfA(text, "cell %d pixel %d,%d color %02X%02X%02X\r\n", cell, x, y, pixel[0],
                      pixel[1], pixel[2]);
            put();
        }
}

static int probe(void)
{
    static OSVERSIONINFOA version;
    static WNDCLASSA class;
    static MSG message;
    HWND window;
    HDC dc;
    HGLRC context;
    int format, swapped;

    version.dwOSVersionInfoSize = sizeof version;
#pragma warning(suppress : 4996) /* It's deprecated. */
    if (!GetVersionExA(&version) || version.dwPlatformId != VER_PLATFORM_WIN32_WINDOWS)
        return 1;

    out = CreateFileA("C:\\OFFSET.TXT", GENERIC_WRITE, 0, NULL, CREATE_NEW, FILE_ATTRIBUTE_NORMAL,
                      NULL);
    if (out == INVALID_HANDLE_VALUE)
        return 2;

    class.lpfnWndProc = DefWindowProcA;
    class.hInstance = GetModuleHandleA(NULL);
    class.lpszClassName = "offset";
    class.style = CS_OWNDC;
    RegisterClassA(&class);
    window = CreateWindowExA(WS_EX_TOPMOST, "offset", "offset",
                             WS_POPUP | WS_CLIPCHILDREN | WS_CLIPSIBLINGS, 0, 0, WIDTH, HEIGHT,
                             NULL, NULL, class.hInstance, NULL);
    ShowWindow(window, SW_SHOW);
    UpdateWindow(window);
    while (PeekMessageA(&message, NULL, 0, 0, PM_REMOVE))
        DispatchMessageA(&message);

    dc = GetDC(window);
    wanted.nSize = sizeof wanted;
    wanted.nVersion = 1;
    wanted.dwFlags = PFD_DRAW_TO_WINDOW | PFD_SUPPORT_OPENGL | PFD_DOUBLEBUFFER;
    wanted.iPixelType = PFD_TYPE_RGBA;
    wanted.cColorBits = 16;
    wanted.cDepthBits = 16;
    format = ChoosePixelFormat(dc, &wanted);
    DescribePixelFormat(dc, format, sizeof got, &got);
    wsprintfA(text,
              "screen %dx%d, %d bits\r\nformat %d: flags %08lX, color %d, depth %d, stencil %d\r\n",
              GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN),
              GetDeviceCaps(dc, BITSPIXEL), format, got.dwFlags, got.cColorBits, got.cDepthBits,
              got.cStencilBits);
    put();
    if (!format || !SetPixelFormat(dc, format, &got))
        return 3;
    context = wglCreateContext(dc);
    if (!context || !wglMakeCurrent(dc, context))
        return 4;
    put_string("vendor", GL_VENDOR);
    put_string("renderer", GL_RENDERER);
    put_string("version", GL_VERSION);

    draw();
    wsprintfA(text, "error after the drawing: %04X\r\n", glGetError());
    put();
    read_back();
    wsprintfA(text, "error after the reading: %04X\r\n", glGetError());
    put();
    swapped = SwapBuffers(dc);
    wsprintfA(text, "swapped: %d\r\nend\r\n", swapped);
    put();
    CloseHandle(out);

    /* The picture stays until the run ends. */
    while (GetMessageA(&message, NULL, 0, 0) > 0)
        DispatchMessageA(&message);
    return 0;
}

void __cdecl start(void)
{
    ExitProcess(probe());
}
