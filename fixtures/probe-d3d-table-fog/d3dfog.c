/* D3DFOG.EXE: whether Direct3D's table fog goes by z or by w on Windows
   98 SE for a program that draws transformed vertices and sets no
   projection matrix, an affine one or a perspective one, and for
   untransformed vertices with no projection matrix and with the
   identity.

   It draws through IDirect3DDevice (execute buffers), IDirect3DDevice2,
   IDirect3DDevice3 and IDirect3DDevice7 on each device there is, Microsoft's RGB and
   reference rasterizers included, into a surface in system memory (video
   memory for a HAL). Writes C:\PRB\D3DFOG.TXT, each line before its call
   with the result after it. Built without the C runtime (build.cmd). */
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
    SetFilePointer(log, 0, 0, FILE_END);
    WriteFile(log, line, n, &w, 0);
    FlushFileBuffers(log);
}

static void zero(void *out, unsigned count)
{
    volatile unsigned char *p = out;
    while (count--)
        *p++ = 0;
}

/* A device of one of the four interfaces. Of the first, what it draws
   goes through execute buffers; d1 is set beside d2 for a matrix that an
   execute buffer sets. */
static int one_only;
static IDirect3DDevice *d1;
static IDirect3DDevice2 *d2;
static IDirect3DDevice3 *d3;
static IDirect3DDevice7 *d7;
static IDirect3DViewport3 *view;
static IDirectDrawSurface4 *target;
static IDirectDrawSurface7 *target7;
/* 1: draw untransformed vertices (D3DLVERTEX), which Direct3D transforms
   with the device's matrices: by DrawPrimitive, or for d1 an execute
   buffer's PROCESSVERTICES with D3DPROCESSVERTICES_TRANSFORM. 2: through
   ProcessVertices into a vertex buffer that DrawPrimitiveVB draws, on
   d3. */
static int untransformed;
static IDirect3D3 *i3vb;

/* Run one execute buffer on d1: `count` vertices, then an instruction
   with `n` operands of `size` bytes. */
static HRESULT execute(const D3DTLVERTEX *v, int count, BYTE op, BYTE size, WORD n, const void *data)
{
    D3DEXECUTEBUFFERDESC bd;
    D3DEXECUTEDATA ed;
    IDirect3DExecuteBuffer *b;
    BYTE *p;
    const BYTE *from = data;
    HRESULT hr;
    int i, vertices = count * sizeof *v;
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
            D3DPROCESSVERTICES *pv = (void *)(in + 1);
            in->bOpcode = D3DOP_PROCESSVERTICES;
            in->bSize = sizeof *pv;
            in->wCount = 1;
            zero(pv, sizeof *pv);
            pv->dwFlags = untransformed ? D3DPROCESSVERTICES_TRANSFORM : D3DPROCESSVERTICES_COPY;
            pv->dwCount = count;
            p = (BYTE *)(pv + 1);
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
    if (!hr)
        hr = IDirect3DDevice_Execute(d1, b, (IDirect3DViewport *)view, D3DEXECUTE_UNCLIPPED);
    IDirect3DExecuteBuffer_Release(b);
    return hr;
}

static HRESULT state(D3DRENDERSTATETYPE s, DWORD v)
{
    if (one_only) {
        D3DSTATE st;
        HRESULT hr;
        st.drstRenderStateType = s;
        st.dwArg[0] = v;
        IDirect3DDevice_BeginScene(d1);
        hr = execute(0, 0, D3DOP_STATERENDER, sizeof st, 1, &st);
        IDirect3DDevice_EndScene(d1);
        return hr;
    }
    if (d2)
        return IDirect3DDevice2_SetRenderState(d2, s, v);
    if (d3)
        return IDirect3DDevice3_SetRenderState(d3, s, v);
    return IDirect3DDevice7_SetRenderState(d7, s, v);
}

static DWORD bits(float f)
{
    return *(DWORD *)&f;
}

static void quad(D3DTLVERTEX *v, float x, float z, float w)
{
    int i;
    for (i = 0; i < 4; i++) {
        v[i].sx = x + (i & 1) * 16;
        v[i].sy = (float)(i >> 1) * 16;
        v[i].sz = z;
        v[i].rhw = 1 / w;
        v[i].color = 0xFFFFFFFF;
        v[i].specular = 0xFF000000;
        v[i].tu = v[i].tv = 0;
    }
}

static const float depth[4][2] = { { .5f, 1 }, { .5f, 1000 }, { .25f, 1000 }, { .25f, 1 } };

/* Quad i as untransformed vertices: with identity matrices its z is
   depth[i][0] and its w 1, in the same place on the screen. */
static void lquad(D3DLVERTEX *v, int i)
{
    int k;
    zero(v, 4 * sizeof *v);
    for (k = 0; k < 4; k++) {
        v[k].x = i * .5f - 1 + (k & 1) * .5f;
        v[k].y = 1 - (float)(k >> 1) * 2;
        v[k].z = depth[i][0];
        v[k].color = 0xFFFFFFFF;
        v[k].specular = 0xFF000000;
    }
}

/* Quad i through ProcessVertices and DrawPrimitiveVB on d3. */
static HRESULT through_buffer(int i)
{
    D3DVERTEXBUFFERDESC bd;
    IDirect3DVertexBuffer *from = 0, *to = 0;
    void *p;
    DWORD size;
    HRESULT hr;
    zero(&bd, sizeof bd);
    bd.dwSize = sizeof bd;
    bd.dwCaps = D3DVBCAPS_SYSTEMMEMORY;
    bd.dwFVF = D3DFVF_LVERTEX;
    bd.dwNumVertices = 4;
    hr = IDirect3D3_CreateVertexBuffer(i3vb, &bd, &from, 0, 0);
    bd.dwFVF = D3DFVF_TLVERTEX;
    if (!hr)
        hr = IDirect3D3_CreateVertexBuffer(i3vb, &bd, &to, 0, 0);
    if (!hr)
        hr = IDirect3DVertexBuffer_Lock(from, DDLOCK_WAIT, &p, &size);
    if (!hr) {
        lquad(p, i);
        IDirect3DVertexBuffer_Unlock(from);
        hr = IDirect3DVertexBuffer_ProcessVertices(to, D3DVOP_TRANSFORM, 0, 4, from, 0, d3, 0);
    }
    if (!hr)
        hr = IDirect3DDevice3_DrawPrimitiveVB(d3, D3DPT_TRIANGLESTRIP, to, 0, 4, 0);
    if (from)
        IDirect3DVertexBuffer_Release(from);
    if (to)
        IDirect3DVertexBuffer_Release(to);
    return hr;
}

/* Draw the four quads and write the colour of each. */
static void draw(const char *what)
{
    D3DTLVERTEX v[4];
    D3DLVERTEX lv[4];
    DDSURFACEDESC2 sd;
    HRESULT hr = 0, lock;
    int i;
    if (one_only)
        IDirect3DDevice_BeginScene(d1);
    else if (d7)
        IDirect3DDevice7_BeginScene(d7);
    else if (d3)
        IDirect3DDevice3_BeginScene(d3);
    else
        IDirect3DDevice2_BeginScene(d2);
    for (i = 0; i < 4; i++) {
        quad(v, (float)(i * 16), depth[i][0], depth[i][1]);
        lquad(lv, i);
        if (untransformed == 2)
            hr |= through_buffer(i);
        else if (untransformed && one_only) {
            static const D3DTRIANGLE tri[2] = { { 0, 1, 2 }, { 2, 1, 3 } };
            hr |= execute((D3DTLVERTEX *)lv, 4, D3DOP_TRIANGLE, sizeof *tri, 2, tri);
        } else if (untransformed && d7)
            hr |= IDirect3DDevice7_DrawPrimitive(d7, D3DPT_TRIANGLESTRIP, D3DFVF_LVERTEX, lv, 4, 0);
        else if (untransformed && d3)
            hr |= IDirect3DDevice3_DrawPrimitive(d3, D3DPT_TRIANGLESTRIP, D3DFVF_LVERTEX, lv, 4, 0);
        else if (untransformed)
            hr |= IDirect3DDevice2_DrawPrimitive(d2, D3DPT_TRIANGLESTRIP, D3DVT_LVERTEX, lv, 4, 0);
        else if (one_only) {
            static const D3DTRIANGLE tri[2] = { { 0, 1, 2 }, { 2, 1, 3 } };
            hr |= execute(v, 4, D3DOP_TRIANGLE, sizeof *tri, 2, tri);
        } else if (d7)
            hr |= IDirect3DDevice7_DrawPrimitive(d7, D3DPT_TRIANGLESTRIP, D3DFVF_TLVERTEX, v, 4, 0);
        else if (d3)
            hr |= IDirect3DDevice3_DrawPrimitive(d3, D3DPT_TRIANGLESTRIP, D3DFVF_TLVERTEX, v, 4, 0);
        else
            hr |= IDirect3DDevice2_DrawPrimitive(d2, D3DPT_TRIANGLESTRIP, D3DVT_TLVERTEX, v, 4, 0);
    }
    if (one_only)
        IDirect3DDevice_EndScene(d1);
    else if (d7)
        IDirect3DDevice7_EndScene(d7);
    else if (d3)
        IDirect3DDevice3_EndScene(d3);
    else
        IDirect3DDevice2_EndScene(d2);
    zero(&sd, sizeof sd);
    sd.dwSize = sizeof sd;
    lock = target7 ? IDirectDrawSurface7_Lock(target7, 0, &sd, DDLOCK_WAIT, 0)
                   : IDirectDrawSurface4_Lock(target, 0, &sd, DDLOCK_WAIT, 0);
    if (lock) {
        put("    %s: draw %08lX, lock %08lX\r\n", what, hr, lock);
        return;
    }
    {
        WORD *row = (WORD *)((BYTE *)sd.lpSurface + 8 * sd.lPitch);
        WORD p[4];
        for (i = 0; i < 4; i++)
            p[i] = row[i * 16 + 8];
        if (target7)
            IDirectDrawSurface7_Unlock(target7, 0);
        else
            IDirectDrawSurface4_Unlock(target, 0);
        put("    %s: %04X %04X %04X %04X, draw %08lX\r\n", what, p[0], p[1], p[2], p[3], hr);
    }
}

static void fog(int perspective)
{
    state(D3DRENDERSTATE_ZENABLE, 0);
    state(D3DRENDERSTATE_LIGHTING, 0);
    state(D3DRENDERSTATE_CULLMODE, D3DCULL_NONE);
    state(D3DRENDERSTATE_DITHERENABLE, 0);
    /* Off by default before IDirect3DDevice3: rhw then counts for nothing. */
    state(D3DRENDERSTATE_TEXTUREPERSPECTIVE, perspective);
    state(D3DRENDERSTATE_FOGCOLOR, 0);
    state(D3DRENDERSTATE_FOGENABLE, 0);
    draw("no fog");
    state(D3DRENDERSTATE_FOGENABLE, 1);
    state(D3DRENDERSTATE_FOGTABLEMODE, D3DFOG_LINEAR);
    state(D3DRENDERSTATE_FOGTABLESTART, bits(0));
    state(D3DRENDERSTATE_FOGTABLEEND, bits(1));
    draw("linear, 0 to 1");
    state(D3DRENDERSTATE_FOGTABLEEND, bits(2000));
    draw("linear, 0 to 2000");
    state(D3DRENDERSTATE_FOGTABLEMODE, D3DFOG_EXP);
    state(D3DRENDERSTATE_FOGTABLEDENSITY, bits(1));
    draw("exp, density 1");
    state(D3DRENDERSTATE_FOGTABLEDENSITY, bits(.001f));
    draw("exp, density 0.001");
}

static void set(const char *what, D3DTRANSFORMSTATETYPE which, int kind)
{
    D3DMATRIX m;
    HRESULT hr;
    zero(&m, sizeof m);
    m._11 = m._22 = m._33 = m._44 = 1;
    if (kind == 1) {
        /* z' = (z - 1) * 1000 / 999, w' = z: near 1, far 1000. */
        m._33 = 1000.0f / 999;
        m._43 = -1000.0f / 999;
        m._34 = 1;
        m._44 = 0;
    }
    if (kind == 2)
        m._11 = m._22 = .5f;
    if (one_only) {
        D3DMATRIXHANDLE h;
        D3DSTATE st;
        hr = IDirect3DDevice_CreateMatrix(d1, &h);
        if (!hr)
            hr = IDirect3DDevice_SetMatrix(d1, h, &m);
        st.dtstTransformStateType = which;
        st.dwArg[0] = h;
        IDirect3DDevice_BeginScene(d1);
        if (!hr)
            hr = execute(0, 0, D3DOP_STATETRANSFORM, sizeof st, 1, &st);
        IDirect3DDevice_EndScene(d1);
    } else {
        hr = d7   ? IDirect3DDevice7_SetTransform(d7, which, &m)
             : d3 ? IDirect3DDevice3_SetTransform(d3, which, &m)
                  : IDirect3DDevice2_SetTransform(d2, which, &m);
    }
    put("  %s %08lX\r\n", what, hr);
}

/* What a new device gives for the states that the rest depends on. */
static void get(void)
{
    D3DMATRIX m;
    DWORD *p = (DWORD *)&m, on = 0xDEADBEEF;
    HRESULT hr;
    int i;
    zero(&m, sizeof m);
    if (one_only)
        return;
    hr = d7   ? IDirect3DDevice7_GetRenderState(d7, D3DRENDERSTATE_TEXTUREPERSPECTIVE, &on)
         : d3 ? IDirect3DDevice3_GetRenderState(d3, D3DRENDERSTATE_TEXTUREPERSPECTIVE, &on)
              : IDirect3DDevice2_GetRenderState(d2, D3DRENDERSTATE_TEXTUREPERSPECTIVE, &on);
    put("  TEXTUREPERSPECTIVE starts as %08lX: %08lX\r\n", on, hr);
    hr = d7   ? IDirect3DDevice7_GetTransform(d7, D3DTRANSFORMSTATE_PROJECTION, &m)
         : d3 ? IDirect3DDevice3_GetTransform(d3, D3DTRANSFORMSTATE_PROJECTION, &m)
              : IDirect3DDevice2_GetTransform(d2, D3DTRANSFORMSTATE_PROJECTION, &m);
    put("  GetTransform of the projection: %08lX\r\n", hr);
    for (i = 0; i < 16; i += 4)
        put("    %08lX %08lX %08lX %08lX\r\n", p[i], p[i + 1], p[i + 2], p[i + 3]);
}

/* Set the viewport once more, at another depth range. */
static void viewport_again(void)
{
    if (d7) {
        D3DVIEWPORT7 vp = { 0, 0, 64, 16, 0, .9f };
        put("  the viewport set again %08lX\r\n", IDirect3DDevice7_SetViewport(d7, &vp));
    } else {
        D3DVIEWPORT vp;
        zero(&vp, sizeof vp);
        vp.dwSize = sizeof vp;
        vp.dwWidth = 64;
        vp.dwHeight = 16;
        vp.dvScaleX = 32;
        vp.dvScaleY = 8;
        vp.dvMaxX = vp.dvMaxY = 1;
        vp.dvMaxZ = 1;
        put("  the viewport set again %08lX\r\n", IDirect3DViewport3_SetViewport(view, &vp));
    }
}

/* Untransformed vertices, drawn in each way the device has. */
static void untransformed_fog(void)
{
    put("  untransformed vertices\r\n");
    untransformed = 1;
    fog(1);
    if (d3) {
        put("  untransformed vertices through ProcessVertices\r\n");
        untransformed = 2;
        fog(1);
    }
    untransformed = 0;
}

/* `other`: 1, the device's other old interface sets the matrix; 2,
   MultiplyTransform multiplies the projection by the identity; 3, the
   projection is set to a perspective matrix, and then to the identity
   through an execute buffer of the device's IDirect3DDevice; 4, the
   projection is set to the identity and then multiplied by a perspective
   matrix; 5, it is set to the identity, and then to a perspective matrix
   through an execute buffer. */
static void one(int version, const GUID *id, const char *name, int hal, int other)
{
    int reference = hal || (name[0] == 'R' && name[1] == 'e');
    DDSURFACEDESC2 sd;
    IDirectDraw4 *dd4 = 0;
    IDirectDraw7 *dd7 = 0;
    IDirect3D *i1 = 0;
    IDirect3D2 *i2 = 0;
    IDirect3D3 *i3 = 0;
    IDirect3D7 *i7 = 0;
    IDirectDrawSurface *plain = 0;
    HRESULT hr;
    HMODULE lib = LoadLibraryA("DDRAW.DLL");
    HRESULT(WINAPI * ex)(GUID *, void **, REFIID, IUnknown *) =
        (void *)GetProcAddress(lib, "DirectDrawCreateEx");

    put("- %s through IDirect3DDevice%d\r\n", name, version);
    one_only = version == 1;
    d1 = 0, d2 = 0, d3 = 0, d7 = 0, view = 0, target = 0, target7 = 0;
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
    if (version == 7) {
        D3DVIEWPORT7 vp = { 0, 0, 64, 16, 0, 1 };
        if (!ex) {
            put("  no DirectDrawCreateEx\r\n");
            return;
        }
        hr = ex(0, (void **)&dd7, &IID_IDirectDraw7, 0);
        if (!hr)
            hr = IDirectDraw7_SetCooperativeLevel(dd7, 0, DDSCL_NORMAL);
        if (!hr)
            hr = IDirectDraw7_CreateSurface(dd7, &sd, &target7, 0);
        if (!hr)
            hr = IDirectDraw7_QueryInterface(dd7, &IID_IDirect3D7, (void **)&i7);
        if (!hr)
            hr = IDirect3D7_CreateDevice(i7, id, target7, &d7);
        put("  made %08lX\r\n", hr);
        if (hr)
            goto out;
        IDirect3DDevice7_SetViewport(d7, &vp);
    } else {
        D3DVIEWPORT2 vp;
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
            /* A viewport belongs to the Direct3D object that made it. */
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
        if (one_only) {
            D3DVIEWPORT v1;
            zero(&v1, sizeof v1);
            v1.dwSize = sizeof v1;
            v1.dwWidth = 64;
            v1.dwHeight = 16;
            v1.dvScaleX = 32;
            v1.dvScaleY = 8;
            v1.dvMaxX = v1.dvMaxY = v1.dvMaxZ = 1;
            IDirect3DDevice_AddViewport(d1, (IDirect3DViewport *)view);
            hr = IDirect3DViewport_SetViewport((IDirect3DViewport *)view, &v1);
            put("  SetViewport %08lX\r\n", hr);
        } else if (d3) {
            IDirect3DDevice3_AddViewport(d3, view);
            IDirect3DViewport3_SetViewport2(view, &vp);
            IDirect3DDevice3_SetCurrentViewport(d3, view);
        } else {
            IDirect3DDevice2_AddViewport(d2, (IDirect3DViewport2 *)view);
            IDirect3DViewport3_SetViewport2(view, &vp);
            IDirect3DDevice2_SetCurrentViewport(d2, (IDirect3DViewport2 *)view);
        }
    }
    i3vb = i3;
    if (other == 2) {
        D3DMATRIX m;
        zero(&m, sizeof m);
        m._11 = m._22 = m._33 = m._44 = 1;
        hr = d3 ? IDirect3DDevice3_MultiplyTransform(d3, D3DTRANSFORMSTATE_PROJECTION, &m)
                : IDirect3DDevice2_MultiplyTransform(d2, D3DTRANSFORMSTATE_PROJECTION, &m);
        put("  MultiplyTransform of the projection by the identity %08lX\r\n", hr);
        fog(1);
        goto out;
    }
    if (other == 4) {
        D3DMATRIX m;
        set("an identity projection matrix", D3DTRANSFORMSTATE_PROJECTION, 0);
        fog(1);
        zero(&m, sizeof m);
        m._11 = m._22 = 1;
        m._33 = 1000.0f / 999;
        m._43 = -1000.0f / 999;
        m._34 = 1;
        hr = d3 ? IDirect3DDevice3_MultiplyTransform(d3, D3DTRANSFORMSTATE_PROJECTION, &m)
                : IDirect3DDevice2_MultiplyTransform(d2, D3DTRANSFORMSTATE_PROJECTION, &m);
        put("  MultiplyTransform of it by a perspective matrix %08lX\r\n", hr);
        fog(1);
        goto out;
    }
    if (other == 5) {
        set("an identity projection matrix", D3DTRANSFORMSTATE_PROJECTION, 0);
        fog(1);
        hr = IDirect3DDevice2_QueryInterface(d2, &IID_IDirect3DDevice, (void **)&d1);
        put("  its IDirect3DDevice %08lX\r\n", hr);
        if (hr)
            goto out;
        one_only = 1;
        set("a perspective projection matrix through it", D3DTRANSFORMSTATE_PROJECTION, 1);
        one_only = 0;
        fog(1);
        goto out;
    }
    if (other == 3) {
        set("a perspective projection matrix", D3DTRANSFORMSTATE_PROJECTION, 1);
        fog(1);
        hr = IDirect3DDevice2_QueryInterface(d2, &IID_IDirect3DDevice, (void **)&d1);
        put("  its IDirect3DDevice %08lX\r\n", hr);
        if (hr)
            goto out;
        one_only = 1;
        set("an identity projection matrix through it", D3DTRANSFORMSTATE_PROJECTION, 0);
        one_only = 0;
        fog(1);
        goto out;
    }
    if (other) {
        hr = version == 1 ? IDirect3DDevice_QueryInterface(d1, &IID_IDirect3DDevice2, (void **)&d2)
                          : IDirect3DDevice2_QueryInterface(d2, &IID_IDirect3DDevice, (void **)&d1);
        put("  its IDirect3DDevice%d %08lX\r\n", 3 - version, hr);
        if (hr)
            goto out;
        fog(1);
        one_only = !one_only;
        set("an identity projection matrix through it", D3DTRANSFORMSTATE_PROJECTION, 0);
        one_only = !one_only;
        fog(1);
        goto out;
    }
    get();
    put("  no projection matrix set\r\n");
    fog(1);
    if (!reference)
        goto more;
    untransformed_fog();
    put("  texture perspective off\r\n");
    fog(0);
    viewport_again();
    fog(1);
    set("an identity world matrix", D3DTRANSFORMSTATE_WORLD, 0);
    fog(1);
    set("an identity view matrix", D3DTRANSFORMSTATE_VIEW, 0);
    fog(1);
more:
    set("an identity projection matrix", D3DTRANSFORMSTATE_PROJECTION, 0);
    fog(1);
    if (reference)
        untransformed_fog();
    set("a perspective projection matrix", D3DTRANSFORMSTATE_PROJECTION, 1);
    fog(1);
    if (!reference)
        goto out;
    set("an identity projection matrix", D3DTRANSFORMSTATE_PROJECTION, 0);
    fog(1);
    viewport_again();
    fog(1);
    set("a projection matrix that halves x and y", D3DTRANSFORMSTATE_PROJECTION, 2);
    fog(1);
out:
    if (d1)
        IDirect3DDevice_Release(d1);
    if (d2)
        IDirect3DDevice2_Release(d2);
    if (d3)
        IDirect3DDevice3_Release(d3);
    if (d7)
        IDirect3DDevice7_Release(d7);
    if (view)
        IDirect3DViewport3_Release(view);
    if (plain)
        IDirectDrawSurface_Release(plain);
    if (target)
        IDirectDrawSurface4_Release(target);
    if (target7)
        IDirectDrawSurface7_Release(target7);
    if (i1)
        IDirect3D_Release(i1);
    if (i2)
        IDirect3D2_Release(i2);
    if (i3)
        IDirect3D3_Release(i3);
    if (i7)
        IDirect3D7_Release(i7);
    if (dd4)
        IDirectDraw4_Release(dd4);
    if (dd7)
        IDirectDraw7_Release(dd7);
}

static GUID ids[8];
static char names[8][40];
static int hals[8], found;
static DWORD caps[8];

static HRESULT CALLBACK seen(GUID *id, char *desc, char *name, D3DDEVICEDESC *hw, D3DDEVICEDESC *sw, void *p)
{
    DWORD h = hw->dwFlags ? hw->dpcTriCaps.dwRasterCaps : 0, s = sw->dwFlags ? sw->dpcTriCaps.dwRasterCaps : 0;
    put("device %s: raster caps hardware %08lX, software %08lX\r\n", name, h, s);
    if (found < 8) {
        ids[found] = *id;
        lstrcpynA(names[found], name, 40);
        caps[found] = h | s;
        hals[found++] = hw->dcmColorModel != 0;
    }
    return D3DENUMRET_OK;
}

void start(void)
{
    static const int versions[4] = { 1, 2, 3, 7 };
    IDirect3D2 *i2;
    HKEY key;
    DWORD one_ = 1, how;
    HRESULT hr;
    HRESULT(WINAPI * create)(GUID *, IDirectDraw **, IUnknown *);
    int i, v;

    log = CreateFileA("C:\\PRB\\D3DFOG.TXT", GENERIC_WRITE, FILE_SHARE_READ, 0, CREATE_ALWAYS, 0, 0);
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
        hr = IDirectDraw_QueryInterface(dd, &IID_IDirect3D2, (void **)&i2);
    if (!hr)
        hr = IDirect3D2_EnumDevices(i2, seen, 0);
    put("EnumDevices %08lX\r\n", hr);
    put("Each line has the colours of four quads, with z and w of\r\n"
        "0.5 1, 0.5 1000, 0.25 1000, 0.25 1. The fog is black.\r\n");
    /* Ramp Emulation draws to 8 bits. A card without table fog has
       nothing to say. The longer runs are for a device that can fog by
       w: the reference rasterizer, and a card. */
    for (i = 0; i < found; i++)
        for (v = !(caps[i] & D3DPRASTERCAPS_FOGTABLE) || names[i][1] == 'a' ? 4 : 0; v < 4; v++)
            one(versions[v], &ids[i], names[i], hals[i], 0);
    for (i = 0; i < found; i++)
        for (v = hals[i] && (caps[i] & D3DPRASTERCAPS_FOGTABLE) || (names[i][0] == 'R' && names[i][1] == 'e') ? 1 : 3; v < 3; v++)
            one(v, &ids[i], names[i], hals[i], 1);
    for (i = 0; i < found; i++)
        if (hals[i] && (caps[i] & D3DPRASTERCAPS_FOGTABLE) || (names[i][0] == 'R' && names[i][1] == 'e')) {
            one(2, &ids[i], names[i], hals[i], 2);
            one(3, &ids[i], names[i], hals[i], 2);
            one(2, &ids[i], names[i], hals[i], 3);
            one(2, &ids[i], names[i], hals[i], 4);
            one(3, &ids[i], names[i], hals[i], 4);
            one(2, &ids[i], names[i], hals[i], 5);
        }
    put("done\r\n");
    ExitProcess(0);
}
