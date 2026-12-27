/* D3DMAT.EXE: what Direct3D's lighting gives untransformed vertices on
   Windows 98 SE when the device has no material: the light state
   D3DLIGHTSTATE_MATERIAL left at 0, set to a material, and set back to
   0. Lighting is on and the ambient light is grey, with no lights, so a
   lit vertex takes the material's ambient colour times the grey, and an
   unlit vertex without a colour is white. Each device's first draw has
   no normal. A last pass draws with a released material's handle.

   It draws through IDirect3DDevice (an execute buffer whose
   PROCESSVERTICES transforms and lights D3DVERTEX), IDirect3DDevice2
   (D3DVERTEX, D3DLVERTEX) and IDirect3DDevice3 (vertex formats with
   and without a normal and a diffuse colour, with and without
   D3DDP_DONOTLIGHT, through DrawPrimitive, DrawIndexedPrimitive, Begin
   and Vertex, and DrawPrimitiveVB, with a specular colour, with
   D3DRENDERSTATE_LIGHTING off, and ProcessVertices with D3DVOP_LIGHT,
   D3DPV_DONOTCOPYDATA and a source without a colour) on each device
   there is, the RGB and reference rasterizers included, into a 16-bit
   surface in system memory (video memory for a HAL), and writes the
   colour in the middle of the surface, or for ProcessVertices the
   colours of the first vertex it wrote. Writes C:\PRB\D3DMAT.TXT.
   Built without the C runtime (build.cmd). */
#define COBJMACROS
#define WIN32_LEAN_AND_MEAN
#include <windows.h>
#include <ddraw.h>
#include <d3d.h>

int _fltused;
static HANDLE log;
static IDirectDraw *dd;

static void put(const char *fmt, ...)
{
    char line[512];
    DWORD w;
    int n;
    va_list ap;
    va_start(ap, fmt);
    n = wvsprintfA(line, fmt, ap);
    va_end(ap);
    /* Opened and closed for each line, so that the file's length on the
       disk counts each line even if the program stops. */
    log = CreateFileA("C:\\PRB\\D3DMAT.TXT", GENERIC_WRITE, FILE_SHARE_READ, 0, OPEN_ALWAYS, 0, 0);
    SetFilePointer(log, 0, 0, FILE_END);
    WriteFile(log, line, n, &w, 0);
    CloseHandle(log);
}

static void zero(void *out, unsigned count)
{
    volatile unsigned char *p = out;
    while (count--)
        *p++ = 0;
}

static IDirect3DDevice *d1;
static IDirect3DDevice2 *d2;
static IDirect3DDevice3 *d3;
static IDirect3D *i1;
static IDirect3D2 *i2;
static IDirect3D3 *i3;
static IDirect3DViewport3 *view;
static IDirectDrawSurface4 *target;
/* The red material's object, and whether this pass draws with it
   released. */
static IUnknown *red;
static int stale_pass;

/* A vertex with x, y, z, a normal and a diffuse colour
   (D3DFVF_XYZ | D3DFVF_NORMAL | D3DFVF_DIFFUSE). */
typedef struct {
    float x, y, z, nx, ny, nz;
    DWORD color;
} NVERTEX;

/* The vertex format Earthworm Jim 3D draws its rooms with: x, y, z, a
   normal, a reserved word, a diffuse colour and two pairs of texture
   coordinates. */
typedef struct {
    float x, y, z, nx, ny, nz;
    DWORD reserved, color;
    float u0, v0, u1, v1;
} GVERTEX;

/* A vertex with x, y, z and a diffuse colour (D3DFVF_XYZ |
   D3DFVF_DIFFUSE). */
typedef struct {
    float x, y, z;
    DWORD color;
} CVERTEX;

/* NVERTEX with a specular colour. */
typedef struct {
    float x, y, z, nx, ny, nz;
    DWORD color, specular;
} SVERTEX;

#define FVF_N (D3DFVF_XYZ | D3DFVF_NORMAL | D3DFVF_DIFFUSE)
#define FVF_S (FVF_N | D3DFVF_SPECULAR)
#define FVF_G (D3DFVF_XYZ | D3DFVF_NORMAL | D3DFVF_RESERVED1 | D3DFVF_DIFFUSE | D3DFVF_TEX2)
#define GREEN 0xFF00FF00

/* The four corners of the whole surface, as a strip: x and y from -1 to
   1 with identity matrices. */
static const float corner[4][2] = { { -1, 1 }, { 1, 1 }, { -1, -1 }, { 1, -1 } };

/* Fill the target with blue. */
static void clear(void)
{
    DDBLTFX fx;
    zero(&fx, sizeof fx);
    fx.dwSize = sizeof fx;
    fx.dwFillColor = 0x001F;
    IDirectDrawSurface4_Blt(target, 0, 0, 0, DDBLT_COLORFILL | DDBLT_WAIT, &fx);
}

/* The colour in the middle of the target. */
static void middle(const char *what, HRESULT hr)
{
    DDSURFACEDESC2 sd;
    HRESULT lock;
    zero(&sd, sizeof sd);
    sd.dwSize = sizeof sd;
    lock = IDirectDrawSurface4_Lock(target, 0, &sd, DDLOCK_WAIT, 0);
    if (lock) {
        put("    %s: draw %08lX, lock %08lX\r\n", what, hr, lock);
        return;
    }
    {
        WORD p = ((WORD *)((BYTE *)sd.lpSurface + 8 * sd.lPitch))[32];
        IDirectDrawSurface4_Unlock(target, 0);
        put("    %s: %04X, draw %08lX\r\n", what, p, hr);
    }
}

/* Draw the strip `v` of `fvf` (Device3) or of the vertex type `vt`
   (Device2) with `flags`, and write the colour it drew. */
static void draw(const char *what, DWORD fvf, D3DVERTEXTYPE vt, void *v, DWORD flags)
{
    HRESULT hr;
    clear();
    if (d3) {
        IDirect3DDevice3_BeginScene(d3);
        hr = IDirect3DDevice3_DrawPrimitive(d3, D3DPT_TRIANGLESTRIP, fvf, v, 4, flags);
        IDirect3DDevice3_EndScene(d3);
    } else {
        IDirect3DDevice2_BeginScene(d2);
        hr = IDirect3DDevice2_DrawPrimitive(d2, D3DPT_TRIANGLESTRIP, vt, v, 4, flags);
        IDirect3DDevice2_EndScene(d2);
    }
    middle(what, hr);
}

static void nquad(NVERTEX *v, int normal)
{
    int i;
    zero(v, 4 * sizeof *v);
    for (i = 0; i < 4; i++) {
        v[i].x = corner[i][0];
        v[i].y = corner[i][1];
        v[i].z = .5f;
        v[i].nz = normal ? -1.0f : 0;
        v[i].color = GREEN;
    }
}

/* Run one execute buffer on d1: `count` vertices `v` that a
   PROCESSVERTICES with `pv` processes, then an instruction `op` with `n`
   operands of `size` bytes. */
static HRESULT execute(const void *v, int count, DWORD pv, BYTE op, BYTE size, WORD n, const void *data)
{
    D3DEXECUTEBUFFERDESC bd;
    D3DEXECUTEDATA ed;
    IDirect3DExecuteBuffer *b;
    BYTE *p;
    const BYTE *from = data;
    HRESULT hr;
    int i, vertices = count * 32;
    zero(&bd, sizeof bd);
    bd.dwSize = sizeof bd;
    bd.dwFlags = D3DDEB_BUFSIZE;
    bd.dwBufferSize = 1024;
    hr = IDirect3DDevice_CreateExecuteBuffer(d1, &bd, &b, 0);
    if (hr)
        return hr;
    hr = IDirect3DExecuteBuffer_Lock(b, &bd);
    if (!hr) {
        p = bd.lpData;
        for (i = 0; i < vertices; i++)
            p[i] = ((const BYTE *)v)[i];
        p += vertices;
        if (count) {
            D3DINSTRUCTION *in = (void *)p;
            D3DPROCESSVERTICES *pr = (void *)(in + 1);
            in->bOpcode = D3DOP_PROCESSVERTICES;
            in->bSize = sizeof *pr;
            in->wCount = 1;
            zero(pr, sizeof *pr);
            pr->dwFlags = pv;
            pr->dwCount = count;
            p = (BYTE *)(pr + 1);
        }
        ((D3DINSTRUCTION *)p)->bOpcode = op;
        ((D3DINSTRUCTION *)p)->bSize = size;
        ((D3DINSTRUCTION *)p)->wCount = n;
        p += sizeof(D3DINSTRUCTION);
        for (i = 0; i < size * n; i++)
            *p++ = from[i];
        ((D3DINSTRUCTION *)p)->bOpcode = D3DOP_EXIT;
        ((D3DINSTRUCTION *)p)->bSize = 0;
        ((D3DINSTRUCTION *)p)->wCount = 0;
        p += sizeof(D3DINSTRUCTION);
        IDirect3DExecuteBuffer_Unlock(b);
        zero(&ed, sizeof ed);
        ed.dwSize = sizeof ed;
        ed.dwVertexCount = count;
        ed.dwInstructionOffset = vertices;
        ed.dwInstructionLength = (DWORD)(p - (BYTE *)bd.lpData) - vertices;
        hr = IDirect3DExecuteBuffer_SetExecuteData(b, &ed);
    }
    if (!hr) {
        IDirect3DDevice_BeginScene(d1);
        hr = IDirect3DDevice_Execute(d1, b, (IDirect3DViewport *)view, D3DEXECUTE_UNCLIPPED);
        IDirect3DDevice_EndScene(d1);
    }
    IDirect3DExecuteBuffer_Release(b);
    return hr;
}

/* A state of d1, through an execute buffer. */
static HRESULT state1(BYTE op, DWORD s, DWORD v)
{
    D3DSTATE st;
    st.drstRenderStateType = s;
    st.dwArg[0] = v;
    return execute(0, 0, 0, op, sizeof st, 1, &st);
}

/* The strip of D3DVERTEX `v` through an execute buffer on d1, its
   PROCESSVERTICES with `pv`. */
static void draw1(const char *what, D3DVERTEX *v, DWORD pv)
{
    static const D3DTRIANGLE tri[2] = { { 0, 1, 2 }, { 2, 1, 3 } };
    HRESULT hr;
    clear();
    hr = execute(v, 4, pv, D3DOP_TRIANGLE, sizeof *tri, 2, tri);
    middle(what, hr);
}

/* ProcessVertices with D3DVOP_LIGHT and `pv` of a strip of `fvf`
   (FVF_N, or XYZ|NORMAL) into a buffer of D3DTLVERTEX whose colours were
   11223344 and 55667788: the first vertex's diffuse and specular
   colours. */
static void process(const char *what, DWORD fvf, DWORD pv)
{
    D3DVERTEXBUFFERDESC bd;
    IDirect3DVertexBuffer *from = 0, *to = 0;
    void *p;
    DWORD size, color = 0xDEADBEEF, specular = 0xDEADBEEF;
    HRESULT hr;
    int i;
    zero(&bd, sizeof bd);
    bd.dwSize = sizeof bd;
    bd.dwCaps = D3DVBCAPS_SYSTEMMEMORY;
    bd.dwFVF = fvf;
    bd.dwNumVertices = 4;
    hr = IDirect3D3_CreateVertexBuffer(i3, &bd, &from, 0, 0);
    bd.dwFVF = D3DFVF_TLVERTEX;
    if (!hr)
        hr = IDirect3D3_CreateVertexBuffer(i3, &bd, &to, 0, 0);
    if (!hr)
        hr = IDirect3DVertexBuffer_Lock(to, DDLOCK_WAIT, &p, &size);
    if (!hr) {
        D3DTLVERTEX *t = p;
        zero(t, 4 * sizeof *t);
        for (i = 0; i < 4; i++) {
            t[i].color = 0x11223344;
            t[i].specular = 0x55667788;
        }
        IDirect3DVertexBuffer_Unlock(to);
        hr = IDirect3DVertexBuffer_Lock(from, DDLOCK_WAIT, &p, &size);
    }
    if (!hr) {
        if (fvf == FVF_N)
            nquad(p, 1);
        else {
            float *f = p;
            zero(f, 4 * 6 * sizeof *f);
            for (i = 0; i < 4; i++) {
                f[6 * i] = corner[i][0];
                f[6 * i + 1] = corner[i][1];
                f[6 * i + 2] = .5f;
                f[6 * i + 5] = -1;
            }
        }
        IDirect3DVertexBuffer_Unlock(from);
        hr = IDirect3DVertexBuffer_ProcessVertices(to, D3DVOP_TRANSFORM | D3DVOP_LIGHT, 0, 4, from, 0, d3, pv);
    }
    if (!hr && !IDirect3DVertexBuffer_Lock(to, DDLOCK_WAIT, &p, &size)) {
        color = ((D3DTLVERTEX *)p)->color;
        specular = ((D3DTLVERTEX *)p)->specular;
        IDirect3DVertexBuffer_Unlock(to);
    }
    put("    %s: diffuse %08lX, specular %08lX, %08lX\r\n", what, color, specular, hr);
    if (from)
        IDirect3DVertexBuffer_Release(from);
    if (to)
        IDirect3DVertexBuffer_Release(to);
}

/* The strip `v` drawn with DrawIndexedPrimitive (Device2 or Device3). */
static void indexed(const char *what, DWORD fvf, D3DVERTEXTYPE vt, void *v, DWORD flags)
{
    static WORD index[4] = { 0, 1, 2, 3 };
    HRESULT hr;
    clear();
    if (d3) {
        IDirect3DDevice3_BeginScene(d3);
        hr = IDirect3DDevice3_DrawIndexedPrimitive(d3, D3DPT_TRIANGLESTRIP, fvf, v, 4, index, 4, flags);
        IDirect3DDevice3_EndScene(d3);
    } else {
        IDirect3DDevice2_BeginScene(d2);
        hr = IDirect3DDevice2_DrawIndexedPrimitive(d2, D3DPT_TRIANGLESTRIP, vt, v, 4, index, 4, flags);
        IDirect3DDevice2_EndScene(d2);
    }
    middle(what, hr);
}

/* The strip `v`, of vertices `size` bytes long, drawn with Begin,
   Vertex and End (Device2 or Device3). */
static void begun(const char *what, DWORD fvf, D3DVERTEXTYPE vt, void *v, int size, DWORD flags)
{
    HRESULT hr;
    int i;
    clear();
    if (d3) {
        IDirect3DDevice3_BeginScene(d3);
        hr = IDirect3DDevice3_Begin(d3, D3DPT_TRIANGLESTRIP, fvf, flags);
        for (i = 0; i < 4 && !hr; i++)
            hr = IDirect3DDevice3_Vertex(d3, (BYTE *)v + i * size);
        if (!hr)
            hr = IDirect3DDevice3_End(d3, 0);
        IDirect3DDevice3_EndScene(d3);
    } else {
        IDirect3DDevice2_BeginScene(d2);
        hr = IDirect3DDevice2_Begin(d2, D3DPT_TRIANGLESTRIP, vt, flags);
        for (i = 0; i < 4 && !hr; i++)
            hr = IDirect3DDevice2_Vertex(d2, (BYTE *)v + i * size);
        if (!hr)
            hr = IDirect3DDevice2_End(d2, 0);
        IDirect3DDevice2_EndScene(d2);
    }
    middle(what, hr);
}

/* A strip of NVERTEX drawn from a vertex buffer with DrawPrimitiveVB
   (Device3). */
static void from_buffer(const char *what, DWORD flags)
{
    D3DVERTEXBUFFERDESC bd;
    IDirect3DVertexBuffer *b = 0;
    void *p;
    DWORD size;
    HRESULT hr;
    zero(&bd, sizeof bd);
    bd.dwSize = sizeof bd;
    bd.dwCaps = D3DVBCAPS_SYSTEMMEMORY;
    bd.dwFVF = FVF_N;
    bd.dwNumVertices = 4;
    clear();
    hr = IDirect3D3_CreateVertexBuffer(i3, &bd, &b, 0, 0);
    if (!hr)
        hr = IDirect3DVertexBuffer_Lock(b, DDLOCK_WAIT, &p, &size);
    if (!hr) {
        nquad(p, 1);
        IDirect3DVertexBuffer_Unlock(b);
        IDirect3DDevice3_BeginScene(d3);
        hr = IDirect3DDevice3_DrawPrimitiveVB(d3, D3DPT_TRIANGLESTRIP, b, 0, 4, flags);
        IDirect3DDevice3_EndScene(d3);
    }
    middle(what, hr);
    if (b)
        IDirect3DVertexBuffer_Release(b);
}

static void identity(void)
{
    D3DMATRIX m;
    D3DTRANSFORMSTATETYPE t;
    zero(&m, sizeof m);
    m._11 = m._22 = m._33 = m._44 = 1;
    for (t = D3DTRANSFORMSTATE_WORLD; t <= D3DTRANSFORMSTATE_PROJECTION; t++) {
        if (d1) {
            D3DMATRIXHANDLE h;
            if (!IDirect3DDevice_CreateMatrix(d1, &h) && !IDirect3DDevice_SetMatrix(d1, h, &m))
                state1(D3DOP_STATETRANSFORM, t, h);
        } else if (d3)
            IDirect3DDevice3_SetTransform(d3, t, &m);
        else
            IDirect3DDevice2_SetTransform(d2, t, &m);
    }
}

static HRESULT light_state(D3DLIGHTSTATETYPE s, DWORD v)
{
    if (d1)
        return state1(D3DOP_STATELIGHT, s, v);
    return d3 ? IDirect3DDevice3_SetLightState(d3, s, v) : IDirect3DDevice2_SetLightState(d2, s, v);
}

static HRESULT render_state(D3DRENDERSTATETYPE s, DWORD v)
{
    if (d1)
        return state1(D3DOP_STATERENDER, s, v);
    return d3 ? IDirect3DDevice3_SetRenderState(d3, s, v) : IDirect3DDevice2_SetRenderState(d2, s, v);
}

/* A material whose diffuse and ambient colours are red, and its
   handle on the device. */
static D3DMATERIALHANDLE red_material(void)
{
    D3DMATERIAL m;
    D3DMATERIALHANDLE h = 0;
    HRESULT hr;
    zero(&m, sizeof m);
    m.dwSize = sizeof m;
    m.diffuse.r = m.ambient.r = 1;
    m.diffuse.a = m.ambient.a = 1;
    if (d1) {
        IDirect3DMaterial *mat;
        hr = IDirect3D_CreateMaterial(i1, &mat, 0);
        if (!hr)
            red = (IUnknown *)mat;
        if (!hr)
            hr = IDirect3DMaterial_SetMaterial(mat, &m);
        if (!hr)
            hr = IDirect3DMaterial_GetHandle(mat, d1, &h);
    } else if (d3) {
        IDirect3DMaterial3 *mat;
        hr = IDirect3D3_CreateMaterial(i3, &mat, 0);
        if (!hr)
            red = (IUnknown *)mat;
        if (!hr)
            hr = IDirect3DMaterial3_SetMaterial(mat, &m);
        if (!hr)
            hr = IDirect3DMaterial3_GetHandle(mat, d3, &h);
    } else {
        IDirect3DMaterial2 *mat;
        hr = IDirect3D2_CreateMaterial(i2, &mat, 0);
        if (!hr)
            red = (IUnknown *)mat;
        if (!hr)
            hr = IDirect3DMaterial2_SetMaterial(mat, &m);
        if (!hr)
            hr = IDirect3DMaterial2_GetHandle(mat, d2, &h);
    }
    put("  a red material: handle %08lX, %08lX\r\n", h, hr);
    return h;
}

/* Every draw of the device, with the material state at `h`. */
static void draws(D3DMATERIALHANDLE h)
{
    NVERTEX n[4];
    SVERTEX sv[4];
    D3DVERTEX v[4];
    D3DLVERTEX lv[4];
    GVERTEX g[4];
    DWORD got = 0xDEADBEEF;
    HRESULT hr;
    int i;
    hr = light_state(D3DLIGHTSTATE_MATERIAL, h);
    if (d1)
        ;
    else if (d3)
        IDirect3DDevice3_GetLightState(d3, D3DLIGHTSTATE_MATERIAL, &got);
    else
        IDirect3DDevice2_GetLightState(d2, D3DLIGHTSTATE_MATERIAL, &got);
    put("  MATERIAL set to %08lX: %08lX, reads %08lX\r\n", h, hr, got);
    if (d3) {
        nquad(n, 1);
        draw("XYZ|NORMAL|DIFFUSE", FVF_N, 0, n, 0);
        draw("XYZ|NORMAL|DIFFUSE, DONOTLIGHT", FVF_N, 0, n, D3DDP_DONOTLIGHT);
        indexed("DrawIndexedPrimitive XYZ|NORMAL|DIFFUSE", FVF_N, 0, n, 0);
        indexed("DrawIndexedPrimitive XYZ|NORMAL|DIFFUSE, DONOTLIGHT", FVF_N, 0, n, D3DDP_DONOTLIGHT);
        begun("Begin XYZ|NORMAL|DIFFUSE", FVF_N, 0, n, sizeof *n, 0);
        begun("Begin XYZ|NORMAL|DIFFUSE, DONOTLIGHT", FVF_N, 0, n, sizeof *n, D3DDP_DONOTLIGHT);
        from_buffer("DrawPrimitiveVB XYZ|NORMAL|DIFFUSE", 0);
        from_buffer("DrawPrimitiveVB XYZ|NORMAL|DIFFUSE, DONOTLIGHT", D3DDP_DONOTLIGHT);
        if (h) {
            put("      LIGHTING (137) off: %08lX\r\n", render_state((D3DRENDERSTATETYPE)137, 0));
            draw("XYZ|NORMAL|DIFFUSE, LIGHTING off", FVF_N, 0, n, 0);
            render_state((D3DRENDERSTATETYPE)137, 1);
        }
        for (i = 0; i < 4; i++) {
            sv[i].x = corner[i][0];
            sv[i].y = corner[i][1];
            sv[i].z = .5f;
            sv[i].nx = sv[i].ny = 0;
            sv[i].nz = -1;
            sv[i].color = GREEN;
            sv[i].specular = 0xFFFF0000;
        }
        render_state(D3DRENDERSTATE_SPECULARENABLE, 1);
        draw("XYZ|NORMAL|DIFFUSE|SPECULAR (red), SPECULARENABLE", FVF_S, 0, sv, 0);
        render_state(D3DRENDERSTATE_SPECULARENABLE, 0);
        {
            CVERTEX c[4];
            for (i = 0; i < 4; i++) {
                c[i].x = corner[i][0];
                c[i].y = corner[i][1];
                c[i].z = .5f;
                c[i].color = GREEN;
            }
            draw("XYZ|DIFFUSE", D3DFVF_XYZ | D3DFVF_DIFFUSE, 0, c, 0);
        }
        zero(g, sizeof g);
        for (i = 0; i < 4; i++) {
            g[i].x = corner[i][0];
            g[i].y = corner[i][1];
            g[i].z = .5f;
            g[i].nz = -1;
            g[i].color = GREEN;
        }
        draw("XYZ|NORMAL|RESERVED1|DIFFUSE|TEX2", FVF_G, 0, g, 0);
        process("ProcessVertices XYZ|NORMAL|DIFFUSE, LIGHT", FVF_N, 0);
        process("ProcessVertices XYZ|NORMAL|DIFFUSE, LIGHT, DONOTCOPYDATA", FVF_N, D3DPV_DONOTCOPYDATA);
        process("ProcessVertices XYZ|NORMAL, LIGHT", D3DFVF_XYZ | D3DFVF_NORMAL, 0);
    }
    zero(v, sizeof v);
    zero(lv, sizeof lv);
    for (i = 0; i < 4; i++) {
        v[i].x = lv[i].x = corner[i][0];
        v[i].y = lv[i].y = corner[i][1];
        v[i].z = lv[i].z = .5f;
        v[i].nz = -1;
        lv[i].color = GREEN;
    }
    if (d1) {
        draw1("D3DVERTEX, TRANSFORMLIGHT", v, D3DPROCESSVERTICES_TRANSFORMLIGHT);
        return;
    }
    draw(d3 ? "XYZ|NORMAL (D3DFVF_VERTEX)" : "D3DVT_VERTEX", D3DFVF_VERTEX, D3DVT_VERTEX, v, 0);
    draw(d3 ? "XYZ|NORMAL (D3DFVF_VERTEX), DONOTLIGHT" : "D3DVT_VERTEX, DONOTLIGHT", D3DFVF_VERTEX,
         D3DVT_VERTEX, v, D3DDP_DONOTLIGHT);
    if (d2) {
        indexed("DrawIndexedPrimitive D3DVT_VERTEX", 0, D3DVT_VERTEX, v, 0);
        indexed("DrawIndexedPrimitive D3DVT_VERTEX, DONOTLIGHT", 0, D3DVT_VERTEX, v, D3DDP_DONOTLIGHT);
        begun("Begin D3DVT_VERTEX", 0, D3DVT_VERTEX, v, sizeof *v, 0);
        begun("Begin D3DVT_VERTEX, DONOTLIGHT", 0, D3DVT_VERTEX, v, sizeof *v, D3DDP_DONOTLIGHT);
    }
    draw(d3 ? "D3DFVF_LVERTEX" : "D3DVT_LVERTEX", D3DFVF_LVERTEX, D3DVT_LVERTEX, lv, 0);
}

static void one(int version, const GUID *id, const char *name, int hal)
{
    DDSURFACEDESC2 sd;
    IDirectDraw4 *dd4 = 0;
    IDirectDrawSurface *plain = 0;
    D3DVIEWPORT2 vp;
    D3DMATERIALHANDLE h;
    HRESULT hr;

    put("- %s through IDirect3DDevice%d\r\n", name, version);
    d1 = 0, d2 = 0, d3 = 0, i1 = 0, i2 = 0, i3 = 0, view = 0, target = 0, red = 0;
    zero(&sd, sizeof sd);
    sd.dwSize = sizeof sd;
    sd.dwFlags = DDSD_CAPS | DDSD_WIDTH | DDSD_HEIGHT | DDSD_PIXELFORMAT;
    sd.dwWidth = 64;
    sd.dwHeight = 16;
    sd.ddsCaps.dwCaps = DDSCAPS_OFFSCREENPLAIN | DDSCAPS_3DDEVICE
        | (hal ? DDSCAPS_VIDEOMEMORY : DDSCAPS_SYSTEMMEMORY);
    sd.ddpfPixelFormat.dwSize = sizeof sd.ddpfPixelFormat;
    sd.ddpfPixelFormat.dwFlags = DDPF_RGB;
    sd.ddpfPixelFormat.dwRGBBitCount = 16;
    sd.ddpfPixelFormat.dwRBitMask = 0xF800;
    sd.ddpfPixelFormat.dwGBitMask = 0x7E0;
    sd.ddpfPixelFormat.dwBBitMask = 0x1F;
    hr = IDirectDraw_QueryInterface(dd, &IID_IDirectDraw4, (void **)&dd4);
    if (!hr)
        hr = IDirectDraw4_CreateSurface(dd4, &sd, &target, 0);
    if (!hr)
        hr = IDirectDraw4_QueryInterface(dd4, &IID_IDirect3D3, (void **)&i3);
    if (!hr && version == 3)
        hr = IDirect3D3_CreateViewport(i3, &view, 0);
    if (!hr && version == 3)
        hr = IDirect3D3_CreateDevice(i3, id, target, &d3, 0);
    if (!hr && version == 2) {
        hr = IDirectDraw_QueryInterface(dd, &IID_IDirect3D2, (void **)&i2);
        if (!hr)
            hr = IDirectDrawSurface4_QueryInterface(target, &IID_IDirectDrawSurface, (void **)&plain);
        if (!hr)
            hr = IDirect3D2_CreateViewport(i2, (IDirect3DViewport2 **)&view, 0);
        if (!hr)
            hr = IDirect3D2_CreateDevice(i2, id, plain, &d2);
    }
    if (!hr && version == 1) {
        hr = IDirectDraw_QueryInterface(dd, &IID_IDirect3D, (void **)&i1);
        if (!hr)
            hr = IDirectDrawSurface4_QueryInterface(target, &IID_IDirectDrawSurface, (void **)&plain);
        if (!hr)
            hr = IDirect3D_CreateViewport(i1, (IDirect3DViewport **)&view, 0);
        if (!hr)
            hr = IDirectDrawSurface_QueryInterface(plain, id, (void **)&d1);
    }
    put("  made %08lX\r\n", hr);
    if (hr)
        goto out;
    zero(&vp, sizeof vp);
    vp.dwSize = sizeof vp;
    vp.dwWidth = 64;
    vp.dwHeight = 16;
    vp.dvClipX = -1;
    vp.dvClipY = 1;
    vp.dvClipWidth = 2;
    vp.dvClipHeight = 2;
    vp.dvMaxZ = 1;
    if (d1) {
        D3DVIEWPORT v1;
        zero(&v1, sizeof v1);
        v1.dwSize = sizeof v1;
        v1.dwWidth = 64;
        v1.dwHeight = 16;
        v1.dvScaleX = 32;
        v1.dvScaleY = 8;
        v1.dvMaxX = v1.dvMaxY = v1.dvMaxZ = 1;
        IDirect3DDevice_AddViewport(d1, (IDirect3DViewport *)view);
        IDirect3DViewport_SetViewport((IDirect3DViewport *)view, &v1);
    } else if (d3) {
        IDirect3DDevice3_AddViewport(d3, view);
        IDirect3DViewport3_SetViewport2(view, &vp);
        IDirect3DDevice3_SetCurrentViewport(d3, view);
    } else {
        IDirect3DDevice2_AddViewport(d2, (IDirect3DViewport2 *)view);
        IDirect3DViewport3_SetViewport2(view, &vp);
        IDirect3DDevice2_SetCurrentViewport(d2, (IDirect3DViewport2 *)view);
    }
    identity();
    render_state(D3DRENDERSTATE_ZENABLE, 0);
    render_state(D3DRENDERSTATE_CULLMODE, D3DCULL_NONE);
    render_state(D3DRENDERSTATE_DITHERENABLE, 0);
    render_state(D3DRENDERSTATE_SHADEMODE, D3DSHADE_GOURAUD);
    put("  AMBIENT grey: %08lX\r\n", light_state(D3DLIGHTSTATE_AMBIENT, 0x00808080));
    {
        D3DLVERTEX lv[4];
        int i;
        zero(lv, sizeof lv);
        for (i = 0; i < 4; i++) {
            lv[i].x = corner[i][0];
            lv[i].y = corner[i][1];
            lv[i].z = .5f;
            lv[i].color = GREEN;
        }
        put("  the device's first draw, without a normal\r\n");
        if (d1)
            draw1("D3DLVERTEX, TRANSFORM", (D3DVERTEX *)lv, D3DPROCESSVERTICES_TRANSFORM);
        else
            draw(d3 ? "D3DFVF_LVERTEX" : "D3DVT_LVERTEX", D3DFVF_LVERTEX, D3DVT_LVERTEX, lv, 0);
    }
    if (!d1) {
        DWORD got = 0xDEADBEEF;
        if (d3)
            IDirect3DDevice3_GetLightState(d3, D3DLIGHTSTATE_MATERIAL, &got);
        else
            IDirect3DDevice2_GetLightState(d2, D3DLIGHTSTATE_MATERIAL, &got);
        put("  a new device's MATERIAL: %08lX\r\n", got);
    }
    if (stale_pass) {
        D3DVERTEX v[4];
        int i;
        h = red_material();
        if (!h)
            goto out;
        put("  MATERIAL set to it: %08lX\r\n", light_state(D3DLIGHTSTATE_MATERIAL, h));
        IUnknown_Release(red);
        red = 0;
        put("  the material released, MATERIAL set to its handle again: %08lX\r\n",
            light_state(D3DLIGHTSTATE_MATERIAL, h));
        zero(v, sizeof v);
        for (i = 0; i < 4; i++) {
            v[i].x = corner[i][0];
            v[i].y = corner[i][1];
            v[i].z = .5f;
            v[i].nz = -1;
        }
        if (d1)
            draw1("D3DVERTEX, TRANSFORMLIGHT", v, D3DPROCESSVERTICES_TRANSFORMLIGHT);
        else
            draw(d3 ? "XYZ|NORMAL (D3DFVF_VERTEX)" : "D3DVT_VERTEX", D3DFVF_VERTEX, D3DVT_VERTEX, v, 0);
        goto out;
    }
    put("  no material set yet\r\n");
    draws(0);
    h = red_material();
    if (h) {
        draws(h);
        put("  back to no material\r\n");
        draws(0);
    }
out:
    if (d1)
        IDirect3DDevice_Release(d1);
    if (d2)
        IDirect3DDevice2_Release(d2);
    if (d3)
        IDirect3DDevice3_Release(d3);
    if (view)
        IDirect3DViewport3_Release(view);
    if (plain)
        IDirectDrawSurface_Release(plain);
    if (target)
        IDirectDrawSurface4_Release(target);
    if (i1)
        IDirect3D_Release(i1);
    if (i2)
        IDirect3D2_Release(i2);
    if (i3)
        IDirect3D3_Release(i3);
    if (dd4)
        IDirectDraw4_Release(dd4);
}

static GUID ids[8];
static char names[8][40];
static int hals[8], found;

static HRESULT CALLBACK seen(GUID *id, char *desc, char *name, D3DDEVICEDESC *hw, D3DDEVICEDESC *sw, void *p)
{
    put("device %s\r\n", name);
    if (found < 8) {
        ids[found] = *id;
        lstrcpynA(names[found], name, 40);
        hals[found++] = hw->dcmColorModel != 0;
    }
    return D3DENUMRET_OK;
}

void start(void)
{
    IDirect3D2 *e;
    HKEY key;
    DWORD one_ = 1, how;
    HRESULT hr;
    HRESULT(WINAPI * create)(GUID *, IDirectDraw **, IUnknown *);
    int i, v;

    log = CreateFileA("C:\\PRB\\D3DMAT.TXT", GENERIC_WRITE, FILE_SHARE_READ, 0, CREATE_ALWAYS, 0, 0);
    CloseHandle(log);
    /* Direct3D lists the reference rasterizer where this is set. */
    if (!RegCreateKeyExA(HKEY_LOCAL_MACHINE, "Software\\Microsoft\\Direct3D\\Drivers", 0, 0, 0, KEY_ALL_ACCESS, 0, &key, &how)) {
        RegSetValueExA(key, "EnumReference", 0, REG_DWORD, (BYTE *)&one_, 4);
        RegCloseKey(key);
    }
    create = (void *)GetProcAddress(LoadLibraryA("DDRAW.DLL"), "DirectDrawCreate");
    hr = create(0, &dd, 0);
    put("DirectDrawCreate %08lX\r\n", hr);
    if (!hr)
        hr = IDirectDraw_SetCooperativeLevel(dd, 0, DDSCL_NORMAL);
    if (!hr)
        hr = IDirectDraw_QueryInterface(dd, &IID_IDirect3D2, (void **)&e);
    if (!hr)
        hr = IDirect3D2_EnumDevices(e, seen, 0);
    put("EnumDevices %08lX\r\n", hr);
    put("Each line has the 5-6-5 colour drawn over blue (001F) by a quad\r\n"
        "whose vertices are green (07E0) where they have a colour. The\r\n"
        "ambient light is grey (808080) and there are no lights: a lit\r\n"
        "vertex takes the material's ambient colour times the grey, dark\r\n"
        "red for the material made here, and an unlit vertex without a\r\n"
        "colour is white.\r\n");
    /* Ramp Emulation draws to 8 bits. */
    for (i = 0; i < found; i++)
        if (names[i][1] != 'a')
            for (v = 1; v <= 3; v++)
                one(v, &ids[i], names[i], hals[i]);
    /* Last, as a released material's handle may crash. */
    put("A material released while the state holds its handle:\r\n");
    stale_pass = 1;
    for (i = 0; i < found; i++)
        if (names[i][1] != 'a')
            for (v = 1; v <= 3; v++)
                one(v, &ids[i], names[i], hals[i]);
    put("done\r\n");
    ExitProcess(0);
}
