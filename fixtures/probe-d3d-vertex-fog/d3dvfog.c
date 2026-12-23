/* D3DVFOG.EXE: what Direct3D's vertex fog takes for a vertex's distance on
   Windows 98 SE: its depth after the world and view matrices, or the z or
   w that the projection matrix gives it.

   It draws white quads (D3DLVERTEX, D3DVERTEX with lighting, and
   D3DTLVERTEX with a fog factor of its own) with black fog, through
   IDirect3DDevice (execute buffers), IDirect3DDevice2, IDirect3DDevice3
   and IDirect3DDevice7 on each device there is, with the camera in the
   world, the view or the projection matrix. Writes C:\PRB\D3DVFOG.TXT,
   with each result after the call. Built without the C runtime
   (build.cmd). */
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
   goes through execute buffers. */
static int one_only;
static IDirect3DDevice *d1;
static IDirect3DDevice2 *d2;
static IDirect3DDevice3 *d3;
static IDirect3DDevice7 *d7;
static IDirect3DViewport3 *view;
static IDirectDrawSurface4 *target;
static IDirectDrawSurface7 *target7;
/* What the quads are made of. */
enum { OWN_COLOR, LIT, TRANSFORMED };
static int vertices;

/* Run one execute buffer on d1: `count` vertices, then an instruction
   with `n` operands of `size` bytes. */
static HRESULT execute(const D3DLVERTEX *v, int count, BYTE op, BYTE size, WORD n, const void *data)
{
    static const DWORD flags[3] = { D3DPROCESSVERTICES_TRANSFORM,
        D3DPROCESSVERTICES_TRANSFORMLIGHT, D3DPROCESSVERTICES_COPY };
    D3DEXECUTEBUFFERDESC bd;
    D3DEXECUTEDATA ed;
    IDirect3DExecuteBuffer *b;
    BYTE *p;
    const BYTE *from = data;
    HRESULT hr;
    int i, size_v = count * sizeof *v;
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
        for (i = 0; i < size_v; i++)
            p[i] = ((const BYTE *)v)[i];
        p += size_v;
        if (count) {
            D3DINSTRUCTION *in = (void *)p;
            D3DPROCESSVERTICES *pv = (void *)(in + 1);
            in->bOpcode = D3DOP_PROCESSVERTICES;
            in->bSize = sizeof *pv;
            in->wCount = 1;
            zero(pv, sizeof *pv);
            pv->dwFlags = flags[vertices];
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
        ed.dwInstructionOffset = size_v;
        ed.dwInstructionLength = (DWORD)(p - (BYTE *)bd.lpData) - size_v;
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

/* A light state, which Direct3D 7 has as a render state. */
static HRESULT light(D3DLIGHTSTATETYPE s, D3DRENDERSTATETYPE seven, DWORD v)
{
    if (one_only) {
        D3DSTATE st;
        HRESULT hr;
        st.dlstLightStateType = s;
        st.dwArg[0] = v;
        IDirect3DDevice_BeginScene(d1);
        hr = execute(0, 0, D3DOP_STATELIGHT, sizeof st, 1, &st);
        IDirect3DDevice_EndScene(d1);
        return hr;
    }
    if (d2)
        return IDirect3DDevice2_SetLightState(d2, s, v);
    if (d3)
        return IDirect3DDevice3_SetLightState(d3, s, v);
    return IDirect3DDevice7_SetRenderState(d7, seven, v);
}

/* Row r and column c of a matrix. */
#define AT(matrix, r, c) (((float *)(matrix))[(r) * 4 + (c)])

static void multiply(D3DMATRIX *out, const D3DMATRIX *a, const D3DMATRIX *b)
{
    D3DMATRIX x = *a, y = *b;
    int r, c;
    for (r = 0; r < 4; r++)
        for (c = 0; c < 4; c++)
            AT(out, r, c) = AT(&x, r, 0) * AT(&y, 0, c) + AT(&x, r, 1) * AT(&y, 1, c) + AT(&x, r, 2) * AT(&y, 2, c)
                + AT(&x, r, 3) * AT(&y, 3, c);
}

static void identity(D3DMATRIX *m)
{
    zero(m, sizeof *m);
    m->_11 = m->_22 = m->_33 = m->_44 = 1;
}

/* z' = (z - 1) * 1000 / 999 and w' = z: near 1, far 1000. */
static void perspective(D3DMATRIX *m)
{
    identity(m);
    m->_33 = 1000.0f / 999;
    m->_43 = -1000.0f / 999;
    m->_34 = 1;
    m->_44 = 0;
}

static D3DMATRIXHANDLE handles[4];

static HRESULT set(D3DTRANSFORMSTATETYPE which, D3DMATRIX *m)
{
    D3DSTATE st;
    HRESULT hr = 0;
    if (d7)
        return IDirect3DDevice7_SetTransform(d7, which, m);
    if (d3)
        return IDirect3DDevice3_SetTransform(d3, which, m);
    if (d2)
        return IDirect3DDevice2_SetTransform(d2, which, m);
    if (!handles[which])
        hr = IDirect3DDevice_CreateMatrix(d1, &handles[which]);
    if (!hr)
        hr = IDirect3DDevice_SetMatrix(d1, handles[which], m);
    st.dtstTransformStateType = which;
    st.dwArg[0] = handles[which];
    IDirect3DDevice_BeginScene(d1);
    if (!hr)
        hr = execute(0, 0, D3DOP_STATETRANSFORM, sizeof st, 1, &st);
    IDirect3DDevice_EndScene(d1);
    return hr;
}

/* The camera's place: `w`, `v` and `p` are how far along z the world, view
   and projection matrices move it, and `m` is the projection after that. */
static HRESULT placed;
static void place(float w, float v, float p, const D3DMATRIX *m)
{
    D3DMATRIX t;
    HRESULT hr;
    identity(&t);
    t._43 = -w;
    hr = set(D3DTRANSFORMSTATE_WORLD, &t);
    t._43 = -v;
    hr |= set(D3DTRANSFORMSTATE_VIEW, &t);
    t._43 = -p;
    multiply(&t, &t, m);
    placed = hr | set(D3DTRANSFORMSTATE_PROJECTION, &t);
}

static const float distance[5] = { 100, 200, 210, 230, 300 };

/* A quad over the whole target at `d` in front of a camera at `at`, which
   looks along z, backwards along z or along x. */
enum { ALONG_Z, BACK_Z, ALONG_X };
static void quad(void *out, float d, float at, int way, float half)
{
    int k;
    zero(out, 4 * sizeof(D3DLVERTEX));
    for (k = 0; k < 4; k++) {
        D3DLVERTEX *l = (D3DLVERTEX *)out + k;
        D3DVERTEX *n = (D3DVERTEX *)out + k;
        float x = k & 1 ? half : -half, y = k >> 1 ? -half : half, z = at + d;
        if (way == BACK_Z)
            z = at - d;
        if (way == ALONG_X) {
            z = x;
            x = at + d;
        }
        l->x = x, l->y = y, l->z = z;
        if (vertices == LIT) {
            n->nz = -1;
        } else {
            l->color = 0xFFFFFFFF;
            l->specular = 0xFF000000;
        }
    }
}

/* The colour in the target's middle, after which the target is green, so
   that a quad which isn't drawn shows as 07E0. The 3dfx driver can give a
   picture without the last triangles right after a scene, so a card gets
   some time first. */
static int card;
static WORD pixel(HRESULT *hr)
{
    DDSURFACEDESC2 sd;
    WORD p;
    int x, y;
    if (card)
        Sleep(20);
    zero(&sd, sizeof sd);
    sd.dwSize = sizeof sd;
    *hr = target7 ? IDirectDrawSurface7_Lock(target7, 0, &sd, DDLOCK_WAIT, 0)
                  : IDirectDrawSurface4_Lock(target, 0, &sd, DDLOCK_WAIT, 0);
    if (*hr)
        return 0;
    p = ((WORD *)((BYTE *)sd.lpSurface + 8 * sd.lPitch))[8];
    for (y = 0; y < 16; y++)
        for (x = 0; x < 16; x++)
            ((WORD *)((BYTE *)sd.lpSurface + y * sd.lPitch))[x] = 0x7E0;
    if (target7)
        IDirectDrawSurface7_Unlock(target7, 0);
    else
        IDirectDrawSurface4_Unlock(target, 0);
    return p;
}

/* Draw the quad `v` and give the colour in its middle. */
static WORD show(D3DLVERTEX *v, HRESULT *hr)
{
    static const D3DVERTEXTYPE two[3] = { D3DVT_LVERTEX, D3DVT_VERTEX, D3DVT_TLVERTEX };
    static const DWORD fvf[3] = { D3DFVF_LVERTEX, D3DFVF_VERTEX, D3DFVF_TLVERTEX };
    static const D3DTRIANGLE tri[2] = { { 0, 1, 2 }, { 2, 1, 3 } };
    HRESULT lock;
    WORD p;
    if (one_only) {
        IDirect3DDevice_BeginScene(d1);
        *hr |= execute(v, 4, D3DOP_TRIANGLE, sizeof *tri, 2, tri);
        IDirect3DDevice_EndScene(d1);
    } else if (d7) {
        IDirect3DDevice7_BeginScene(d7);
        *hr |= IDirect3DDevice7_DrawPrimitive(d7, D3DPT_TRIANGLESTRIP, fvf[vertices], v, 4, 0);
        IDirect3DDevice7_EndScene(d7);
    } else if (d3) {
        IDirect3DDevice3_BeginScene(d3);
        *hr |= IDirect3DDevice3_DrawPrimitive(d3, D3DPT_TRIANGLESTRIP, fvf[vertices], v, 4, 0);
        IDirect3DDevice3_EndScene(d3);
    } else {
        IDirect3DDevice2_BeginScene(d2);
        *hr |= IDirect3DDevice2_DrawPrimitive(d2, D3DPT_TRIANGLESTRIP, two[vertices], v, 4, 0);
        IDirect3DDevice2_EndScene(d2);
    }
    p = pixel(&lock);
    *hr |= lock;
    return p;
}

/* Draw the quads at each distance and write the colour of each. */
static void draw(const char *what, float at, int way, int parallel)
{
    D3DLVERTEX v[4];
    HRESULT hr = 0;
    WORD p[5];
    int i;
    for (i = 0; i < 5; i++) {
        quad(v, distance[i], at, way, parallel ? 1.0f : distance[i]);
        p[i] = show(v, &hr);
    }
    put("    %s: %04X %04X %04X %04X %04X", what, p[0], p[1], p[2], p[3], p[4]);
    if (hr || placed)
        put(", matrices %08lX, draw %08lX", placed, hr);
    put("\r\n");
}

/* The cameras that tell the rules apart, or all of them. */
static void cameras(int all)
{
    static const char *const names[5] = { "camera at 50, projection", "camera at 100, projection",
        "camera at 200, projection", "camera at 500, projection", "camera at 999, projection" };
    static const float at[5] = { 50, 100, 200, 500, 999 };
    D3DMATRIX i, p, m, turn;
    int k;
    identity(&i);
    perspective(&p);

    place(0, 0, 0, &p);
    draw("camera at 0", 0, ALONG_Z, 0);
    place(0, 1000, 0, &p);
    draw("camera at 1000, view", 1000, ALONG_Z, 0);
    place(0, 0, 1000, &p);
    draw("camera at 1000, projection", 1000, ALONG_Z, 0);
    for (k = 0; k < 16; k++)
        ((float *)&m)[k] = 2 * ((float *)&p)[k];
    place(0, 0, 0, &m);
    draw("projection times 2, w 2 d", 0, ALONG_Z, 0);
    identity(&m);
    m._33 = .001f;
    place(0, 0, 0, &m);
    draw("parallel, w 1, z d / 1000", 0, ALONG_Z, 1);
    if (!all)
        return;
    for (k = 0; k < 5; k++) {
        place(0, 0, at[k], &p);
        draw(names[k], at[k], ALONG_Z, 0);
    }
    place(0, 1000, 0, &m);
    draw("parallel, camera at 1000, view", 1000, ALONG_Z, 1);
    place(0, 0, 1000, &m);
    draw("parallel, camera at 1000, projection", 1000, ALONG_Z, 1);
    place(1000, 0, 0, &p);
    draw("camera at 1000, world", 1000, ALONG_Z, 0);
    place(600, 400, 0, &p);
    draw("camera at 1000, 600 world and 400 view", 1000, ALONG_Z, 0);
    place(0, 990, 10, &p);
    draw("camera at 1000, 990 view and 10 projection", 1000, ALONG_Z, 0);
    place(990, 0, 10, &p);
    draw("camera at 1000, 990 world and 10 projection", 1000, ALONG_Z, 0);
    /* In front of the camera, but at -900 to -700 after the view. */
    place(0, 0, -1000, &p);
    draw("camera at -1000, projection", -1000, ALONG_Z, 0);
    for (k = 0; k < 16; k++)
        ((float *)&m)[k] = .5f * ((float *)&p)[k];
    place(0, 0, 0, &m);
    draw("projection times 0.5, w d / 2", 0, ALONG_Z, 0);
    /* As OpenGL has it: z after the view is -d, and w is d. */
    m = p;
    m._33 = -m._33;
    m._34 = -1;
    place(0, 0, 0, &m);
    draw("projection backwards along z", 0, BACK_Z, 0);
    /* w is x, and z after the view goes from -d to d across the quad. */
    zero(&turn, sizeof turn);
    turn._13 = turn._22 = turn._31 = turn._44 = 1;
    multiply(&m, &turn, &p);
    place(0, 0, 0, &m);
    draw("along x, projection", 0, ALONG_X, 0);
    place(0, 0, 0, &p);
    set(D3DTRANSFORMSTATE_VIEW, &turn);
    draw("along x, view", 0, ALONG_X, 0);
    set(D3DTRANSFORMSTATE_VIEW, &i);
}

/* Fog of `mode` by vertex and of `table` by pixel. */
static void mode(const char *what, DWORD vertex, DWORD table, float start, float end, float density,
    int all)
{
    HRESULT hr = light(D3DLIGHTSTATE_FOGMODE, D3DRENDERSTATE_FOGVERTEXMODE, vertex);
    hr |= light(D3DLIGHTSTATE_FOGSTART, D3DRENDERSTATE_FOGSTART, bits(start));
    hr |= light(D3DLIGHTSTATE_FOGEND, D3DRENDERSTATE_FOGEND, bits(end));
    hr |= light(D3DLIGHTSTATE_FOGDENSITY, D3DRENDERSTATE_FOGDENSITY, bits(density));
    hr |= state(D3DRENDERSTATE_FOGTABLEMODE, table);
    put("   %s, %08lX\r\n", what, hr);
    cameras(all);
}

static void fog(void)
{
    state(D3DRENDERSTATE_FOGENABLE, 0);
    put("   no fog\r\n");
    cameras(vertices != LIT);
    state(D3DRENDERSTATE_FOGENABLE, 1);
    mode("linear, 175 to 245", D3DFOG_LINEAR, D3DFOG_NONE, 175, 245, 0, 1);
    if (vertices == LIT)
        return;
    mode("EXP, density 0.004, 100 to 400", D3DFOG_EXP, D3DFOG_NONE, 100, 400, .004f, 0);
    mode("EXP2, density 0.004, 100 to 400", D3DFOG_EXP2, D3DFOG_NONE, 100, 400, .004f, 0);
    mode("linear, with linear table fog", D3DFOG_LINEAR, D3DFOG_LINEAR, 175, 245, 0, 0);
    mode("linear table fog alone", D3DFOG_NONE, D3DFOG_LINEAR, 175, 245, 0, 0);
    put("   RANGEFOGENABLE %08lX\r\n", state(D3DRENDERSTATE_RANGEFOGENABLE, 1));
    mode("linear, by range, 175 to 445", D3DFOG_LINEAR, D3DFOG_NONE, 175, 445, 0, 0);
    state(D3DRENDERSTATE_RANGEFOGENABLE, 0);
    mode("linear, 175 to 445", D3DFOG_LINEAR, D3DFOG_NONE, 175, 445, 0, 0);
    mode("linear, 245 to 175", D3DFOG_LINEAR, D3DFOG_NONE, 245, 175, 0, 0);
}

/* D3DTLVERTEX quads whose specular alpha is the fog factor, with the
   vertex fog's states on and off. */
static void own_fog(void)
{
    static const BYTE alpha[5] = { 255, 192, 128, 64, 0 };
    int on, i, k;
    for (on = 0; on < 2; on++) {
        D3DTLVERTEX v[4];
        HRESULT hr = 0;
        WORD p[5];
        light(D3DLIGHTSTATE_FOGMODE, D3DRENDERSTATE_FOGVERTEXMODE, on ? D3DFOG_LINEAR : D3DFOG_NONE);
        light(D3DLIGHTSTATE_FOGSTART, D3DRENDERSTATE_FOGSTART, bits(175));
        light(D3DLIGHTSTATE_FOGEND, D3DRENDERSTATE_FOGEND, bits(245));
        for (i = 0; i < 5; i++) {
            for (k = 0; k < 4; k++) {
                v[k].sx = (float)(k & 1) * 16;
                v[k].sy = (float)(k >> 1) * 16;
                v[k].sz = .5f;
                v[k].rhw = .001f;
                v[k].color = 0xFFFFFFFF;
                v[k].specular = (DWORD)alpha[i] << 24;
                v[k].tu = v[k].tv = 0;
            }
            p[i] = show((D3DLVERTEX *)v, &hr);
        }
        put("    specular alpha 255 192 128 64 0, fog mode %s: %04X %04X %04X %04X %04X, %08lX\r\n",
            on ? "linear" : "none", p[0], p[1], p[2], p[3], p[4], hr);
    }
}

/* A material that is white in white ambient light, for the lit quads. */
static HRESULT material(IDirect3D *i1, IDirect3D2 *i2, IDirect3D3 *i3)
{
    D3DMATERIAL m;
    D3DMATERIALHANDLE h = 0;
    HRESULT hr;
    if (d7) {
        D3DMATERIAL7 seven;
        zero(&seven, sizeof seven);
        seven.ambient.r = seven.ambient.g = seven.ambient.b = seven.ambient.a = 1;
        return IDirect3DDevice7_SetMaterial(d7, &seven);
    }
    zero(&m, sizeof m);
    m.dwSize = sizeof m;
    m.ambient.r = m.ambient.g = m.ambient.b = m.ambient.a = 1;
    m.dwRampSize = 1;
    if (d1) {
        IDirect3DMaterial *mat;
        hr = IDirect3D_CreateMaterial(i1, &mat, 0);
        if (!hr)
            hr = IDirect3DMaterial_SetMaterial(mat, &m);
        if (!hr)
            hr = IDirect3DMaterial_GetHandle(mat, d1, &h);
    } else if (d2) {
        IDirect3DMaterial2 *mat;
        hr = IDirect3D2_CreateMaterial(i2, &mat, 0);
        if (!hr)
            hr = IDirect3DMaterial2_SetMaterial(mat, &m);
        if (!hr)
            hr = IDirect3DMaterial2_GetHandle(mat, d2, &h);
    } else {
        IDirect3DMaterial3 *mat;
        hr = IDirect3D3_CreateMaterial(i3, &mat, 0);
        if (!hr)
            hr = IDirect3DMaterial3_SetMaterial(mat, &m);
        if (!hr)
            hr = IDirect3DMaterial3_GetHandle(mat, d3, &h);
    }
    return hr ? hr : light(D3DLIGHTSTATE_MATERIAL, 0, h);
}

/* The first draws of a new device, before any world or view is set, as a
   program does that never sets a view. */
static void first(void)
{
    D3DMATRIX p, t;
    perspective(&p);
    identity(&t);
    t._43 = -1000;
    multiply(&t, &t, &p);
    state(D3DRENDERSTATE_FOGENABLE, 1);
    put("   linear, 175 to 245, no world or view set\r\n");
    light(D3DLIGHTSTATE_FOGMODE, D3DRENDERSTATE_FOGVERTEXMODE, D3DFOG_LINEAR);
    light(D3DLIGHTSTATE_FOGEND, D3DRENDERSTATE_FOGEND, bits(245));
    light(D3DLIGHTSTATE_FOGSTART, D3DRENDERSTATE_FOGSTART, bits(175));
    placed = set(D3DTRANSFORMSTATE_PROJECTION, &t);
    draw("camera at 1000, projection", 1000, ALONG_Z, 0);
    set(D3DTRANSFORMSTATE_PROJECTION, &p);
    draw("camera at 0", 0, ALONG_Z, 0);
    identity(&t);
    placed = set(D3DTRANSFORMSTATE_WORLD, &t);
    draw("camera at 0, world set", 0, ALONG_Z, 0);
    placed = set(D3DTRANSFORMSTATE_VIEW, &t);
    draw("camera at 0, world and view set", 0, ALONG_Z, 0);
}

/* A camera in the projection that looks down at an angle and back along
   z, `away` from the origin, with a w of 0.45 for each unit of depth, as a
   game with its whole camera there has it. The quads' distances are their
   w. */
static void tilted(int from)
{
    float away = (float)from;
    static const float fwd[3] = { 0, -.6f, -.8f }, up[3] = { 0, .8f, -.6f };
    D3DMATRIX p, m;
    D3DLVERTEX v[4];
    HRESULT hr = 0;
    WORD c[5];
    int i, k;
    identity(&m);
    placed = set(D3DTRANSFORMSTATE_WORLD, &m) | set(D3DTRANSFORMSTATE_VIEW, &m);
    for (i = 0; i < 3; i++) {
        AT(&m, i, 1) = up[i];
        AT(&m, i, 2) = fwd[i];
    }
    /* The eye is at -away * fwd. */
    AT(&m, 3, 2) = away;
    perspective(&p);
    multiply(&m, &m, &p);
    for (k = 0; k < 16; k++)
        ((float *)&m)[k] *= .45f;
    placed |= set(D3DTRANSFORMSTATE_PROJECTION, &m);
    for (i = 0; i < 5; i++) {
        float d = distance[i] / .45f;
        zero(v, sizeof v);
        for (k = 0; k < 4; k++) {
            float x = k & 1 ? d : -d, y = k >> 1 ? -d : d;
            v[k].x = x;
            v[k].y = up[1] * y + fwd[1] * (d - away);
            v[k].z = up[2] * y + fwd[2] * (d - away);
            v[k].color = 0xFFFFFFFF;
            v[k].specular = 0xFF000000;
        }
        c[i] = show(v, &hr);
    }
    put("    w 0.45 a unit, eye %d from the origin: %04X %04X %04X %04X %04X", from, c[0], c[1], c[2], c[3], c[4]);
    if (hr || placed)
        put(", matrices %08lX, draw %08lX", placed, hr);
    put("\r\n");
}

/* A slope from 300 behind the eye to 300 in front of it, 10 away in the
   middle of the target: with a fog that ends before 300, black where a
   vertex behind the eye is fogged like one in front. */
static void slope(void)
{
    D3DLVERTEX v[4];
    HRESULT hr = 0;
    WORD c;
    int k;
    zero(v, sizeof v);
    for (k = 0; k < 4; k++) {
        v[k].x = k & 1 ? 300.0f : -300.0f;
        v[k].y = k >> 1 ? -310.0f : 290.0f;
        v[k].z = k >> 1 ? -300.0f : 300.0f;
        v[k].color = 0xFFFFFFFF;
        v[k].specular = 0xFF000000;
    }
    c = show(v, &hr);
    put("    slope past the eye: %04X, draw %08lX\r\n", c, hr);
}

/* What a new device has for the fog's light states, exponential fog
   before anything sets a start and an end, and cameras in the projection
   that look the other way. */
static void unset(void)
{
    static const D3DLIGHTSTATETYPE lights[4] = { D3DLIGHTSTATE_FOGMODE, D3DLIGHTSTATE_FOGSTART,
        D3DLIGHTSTATE_FOGEND, D3DLIGHTSTATE_FOGDENSITY };
    static const D3DRENDERSTATETYPE renders[4] = { D3DRENDERSTATE_FOGVERTEXMODE,
        D3DRENDERSTATE_FOGSTART, D3DRENDERSTATE_FOGEND, D3DRENDERSTATE_FOGDENSITY };
    D3DMATRIX p, m;
    DWORD v[4], hr[4];
    int i;
    for (i = 0; i < 4; i++) {
        v[i] = 0xCCCCCCCC;
        hr[i] = d7 ? IDirect3DDevice7_GetRenderState(d7, renders[i], &v[i])
            : d3   ? IDirect3DDevice3_GetLightState(d3, lights[i], &v[i])
            : d2   ? IDirect3DDevice2_GetLightState(d2, lights[i], &v[i])
                   : E_NOTIMPL;
    }
    put("  new: fog mode %08lX (%08lX), start %08lX (%08lX), end %08lX (%08lX), density %08lX (%08lX)\r\n",
        v[0], hr[0], v[1], hr[1], v[2], hr[2], v[3], hr[3]);
    perspective(&p);
    place(0, 0, 0, &p);
    state(D3DRENDERSTATE_FOGENABLE, 1);
    light(D3DLIGHTSTATE_FOGDENSITY, D3DRENDERSTATE_FOGDENSITY, bits(.004f));
    light(D3DLIGHTSTATE_FOGMODE, D3DRENDERSTATE_FOGVERTEXMODE, D3DFOG_EXP);
    draw("EXP, density 0.004, no start or end set", 0, ALONG_Z, 0);
    light(D3DLIGHTSTATE_FOGMODE, D3DRENDERSTATE_FOGVERTEXMODE, D3DFOG_EXP2);
    draw("EXP2, density 0.004, no start or end set", 0, ALONG_Z, 0);
    light(D3DLIGHTSTATE_FOGMODE, D3DRENDERSTATE_FOGVERTEXMODE, D3DFOG_LINEAR);
    draw("linear, no start or end set", 0, ALONG_Z, 0);
    for (i = 0; i < 2; i++) {
        if (i) {
            light(D3DLIGHTSTATE_FOGSTART, D3DRENDERSTATE_FOGSTART, bits(175));
            light(D3DLIGHTSTATE_FOGEND, D3DRENDERSTATE_FOGEND, bits(245));
        } else
            state(D3DRENDERSTATE_FOGENABLE, 0);
        put(i ? "   linear, 175 to 245\r\n" : "   no fog\r\n");
        if (i)
            state(D3DRENDERSTATE_FOGENABLE, 1);
        place(0, 0, 0, &p);
        slope();
        tilted(100);
        tilted(975);
        tilted(2000);
        m = p;
        m._33 = -m._33;
        m._34 = -1;
        place(0, 0, 1000, &m);
        draw("camera at 1000, projection, backwards along z", 1000, BACK_Z, 0);
        place(0, 0, -1000, &m);
        draw("camera at -1000, projection, backwards along z", -1000, BACK_Z, 0);
    }
}

/* Make a device through one interface, `version`, and draw through
   another, `by`, of the same device: the first cases, or `unset`'s. */
static int second;
static void one(int version, int by, const GUID *id, const char *name, int hal)
{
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

    if (by == version)
        put("- %s through IDirect3DDevice%d\r\n", name, version);
    else
        put("- %s through IDirect3DDevice%d, made as IDirect3DDevice%d\r\n", name, by, version);
    one_only = by == 1;
    zero(handles, sizeof handles);
    d1 = 0, d2 = 0, d3 = 0, d7 = 0, view = 0, target = 0, target7 = 0;
    zero(&sd, sizeof sd);
    sd.dwSize = sizeof sd;
    sd.dwFlags = DDSD_CAPS | DDSD_WIDTH | DDSD_HEIGHT | DDSD_PIXELFORMAT;
    sd.dwWidth = 16;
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
        D3DVIEWPORT7 vp = { 0, 0, 16, 16, 0, 1 };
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
        if (!hr && by != version) {
            IUnknown *made = version == 3 ? (IUnknown *)d3 : (IUnknown *)d2;
            hr = by == 1 ? IUnknown_QueryInterface(made, &IID_IDirect3DDevice, (void **)&d1)
                : by == 2 ? IUnknown_QueryInterface(made, &IID_IDirect3DDevice2, (void **)&d2)
                          : IUnknown_QueryInterface(made, &IID_IDirect3DDevice3, (void **)&d3);
            if (!hr) {
                IUnknown_Release(made);
                if (version == 3)
                    d3 = 0;
                else
                    d2 = 0;
            }
        }
        put("  made %08lX\r\n", hr);
        if (hr)
            goto out;
        zero(&vp, sizeof vp);
        vp.dwSize = sizeof vp;
        vp.dwWidth = 16;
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
            v1.dwWidth = 16;
            v1.dwHeight = 16;
            v1.dvScaleX = 8;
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
    vertices = OWN_COLOR;
    card = hal;
    {
        HRESULT lock;
        pixel(&lock);
    }
    state(D3DRENDERSTATE_ZENABLE, 0);
    state(D3DRENDERSTATE_CULLMODE, D3DCULL_NONE);
    state(D3DRENDERSTATE_DITHERENABLE, 0);
    state(D3DRENDERSTATE_SPECULARENABLE, 0);
    state(D3DRENDERSTATE_FOGCOLOR, 0);
    if (d7)
        state(D3DRENDERSTATE_LIGHTING, 0);
    if (second) {
        unset();
        goto out;
    }
    put("  D3DLVERTEX\r\n");
    first();
    fog();
    if (by != version)
        goto out;
    vertices = TRANSFORMED;
    put("  D3DTLVERTEX\r\n");
    own_fog();
    vertices = LIT;
    if (d7)
        state(D3DRENDERSTATE_LIGHTING, 1);
    light(D3DLIGHTSTATE_AMBIENT, D3DRENDERSTATE_AMBIENT, 0xFFFFFFFF);
    put("  D3DVERTEX, material %08lX\r\n", material(i1, i2, i3));
    fog();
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

static HRESULT CALLBACK seen(GUID *id, char *desc, char *name, D3DDEVICEDESC *hw, D3DDEVICEDESC *sw, void *p)
{
    DWORD h = hw->dwFlags ? hw->dpcTriCaps.dwRasterCaps : 0, s = sw->dwFlags ? sw->dpcTriCaps.dwRasterCaps : 0;
    put("device %s: raster caps hardware %08lX, software %08lX\r\n", name, h, s);
    if (found < 8) {
        ids[found] = *id;
        lstrcpynA(names[found], name, 40);
        hals[found++] = hw->dcmColorModel != 0;
    }
    return D3DENUMRET_OK;
}

/* The version of a system file. */
static void version(const char *name)
{
    static BYTE data[8192];
    VS_FIXEDFILEINFO *info;
    UINT size;
    if (!GetFileVersionInfoA(name, 0, sizeof data, data) || !VerQueryValueA(data, "\\", (void **)&info, &size))
        put("%s: no version\r\n", name);
    else
        put("%s: %u.%u.%u.%u\r\n", name, HIWORD(info->dwFileVersionMS), LOWORD(info->dwFileVersionMS),
            HIWORD(info->dwFileVersionLS), LOWORD(info->dwFileVersionLS));
}

void start(void)
{
    static const int versions[7][2] = { { 1, 1 }, { 2, 2 }, { 3, 3 }, { 7, 7 }, { 3, 2 }, { 2, 3 }, { 2, 1 } };
    IDirect3D2 *i2;
    HKEY key;
    DWORD one_ = 1, how;
    HRESULT hr;
    HRESULT(WINAPI * create)(GUID *, IDirectDraw **, IUnknown *);
    int i, v;

    log = CreateFileA("C:\\PRB\\D3DVFOG.TXT", GENERIC_WRITE, FILE_SHARE_READ, 0, CREATE_ALWAYS, 0, 0);
    version("DDRAW.DLL");
    version("D3DIM.DLL");
    version("D3DIM700.DLL");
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
    put("Each line has the colours of white quads at 100, 200, 210, 230 and 300 from the\r\n"
        "camera. The fog is black, and 07E0 is a quad that isn't drawn.\r\n");
    /* Ramp Emulation draws to 8 bits. */
    for (second = 0; second < 2; second++) {
        if (second)
            put("Without a start or end, and with the whole camera in the projection\r\n");
        for (i = 0; i < found; i++)
            if (names[i][0] != 'R' || names[i][1] != 'a')
                for (v = 0; v < (second ? 5 : 7); v++)
                    one(versions[v][0], versions[v][1], &ids[i], names[i], hals[i]);
    }
    put("done\r\n");
    ExitProcess(0);
}
