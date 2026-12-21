/* Direct3D 6 constant and varying reciprocal W before and after projection.
   Device, viewport and readback based on probe-palette-alpha/palpha.c. */
int _fltused = 0;
#define COBJMACROS
#define WIN32_LEAN_AND_MEAN
#include <windows.h>
#include <ddraw.h>
#include <d3d.h>

static const GUID iid_dd4 = {0x9c59509a, 0x39bd, 0x11d1,
                             {0x8c, 0x4a, 0x00, 0xc0, 0x4f, 0xd9, 0x30, 0xc5}};
static const GUID iid_d3d3 = {0xbb223240, 0xe72b, 0x11d0,
                              {0xa9, 0xb4, 0x00, 0xaa, 0x00, 0xc0, 0x99, 0x3e}};
static const GUID iid_tex2 = {0x93281502, 0x8cf8, 0x11d0,
                              {0x89, 0xab, 0x00, 0xa0, 0xc9, 0x05, 0x41, 0x29}};
static const GUID iid_hal = {0x84e63de0, 0x46aa, 0x11cf,
                             {0x81, 0x6f, 0x00, 0x00, 0xc0, 0x20, 0x15, 0x6e}};

static void zero(void *out, unsigned count)
{
    volatile unsigned char *p = out;
    while (count--)
        *p++ = 0;
}

static char text[16384];
static char *out;

static void save(void)
{
    DWORD written;
    HANDLE file;
    CreateDirectoryA("C:\\RHW", NULL);
    file = CreateFileA("C:\\RHW\\RHW.TXT", GENERIC_WRITE, 0, NULL,
                       CREATE_ALWAYS, FILE_ATTRIBUTE_NORMAL, NULL);
    if (file != INVALID_HANDLE_VALUE) {
        WriteFile(file, text, (DWORD)(out - text), &written, NULL);
        FlushFileBuffers(file);
        CloseHandle(file);
    }
}

static HRESULT CALLBACK device_found(GUID *guid, char *description,
                                     char *name, D3DDEVICEDESC *hal,
                                     D3DDEVICEDESC *hel, void *context)
{
    D3DDEVICEDESC *d = hal->dwFlags ? hal : hel;
    (void)guid;
    (void)context;
    (void)description;
    out += wsprintfA(out,
                     "device \"%s\" %s texcaps %08lx texblend %08lx"
                     " alphacmp %08lx\r\n",
                     name, hal->dwFlags ? "hal" : "hel",
                     d->dpcTriCaps.dwTextureCaps,
                     d->dpcTriCaps.dwTextureBlendCaps,
                     d->dpcTriCaps.dwAlphaCmpCaps);
    return D3DENUMRET_OK;
}

struct target {
    IDirectDrawSurface4 *surface;
    IDirect3DDevice3 *device;
    IDirect3DViewport3 *viewport;
};

static void read_back(IDirectDrawSurface4 *s)
{
    static const int at[4][2] = {{16, 16}, {48, 16}, {16, 48}, {48, 48}};
    DDSURFACEDESC2 d;
    HRESULT hr;
    int i;
    zero(&d, sizeof d);
    d.dwSize = sizeof d;
    hr = IDirectDrawSurface4_Lock(s, NULL, &d, DDLOCK_WAIT, NULL);
    if (FAILED(hr)) {
        out += wsprintfA(out, " Lock %08lx\r\n", hr);
        return;
    }
    for (i = 0; i < 4; i++) {
        WORD v = *(WORD *)((BYTE *)d.lpSurface + at[i][1] * d.lPitch +
                           at[i][0] * 2);
        out += wsprintfA(out, " %04x", v);
    }
    out += wsprintfA(out, "\r\n");
    IDirectDrawSurface4_Unlock(s, NULL);
}

/* With this projection, z becomes clip W. Choose coordinates for
   the same 64-pixel strip and a ratio of 1:4 in reciprocal W. */
static HRESULT projected(IDirect3DDevice3 *d, int cut)
{
    D3DMATRIX m;
    D3DLVERTEX v[4];
    HRESULT hr;
    int i;
    zero(&m, sizeof m);
    m._11 = m._22 = m._34 = 1.0f;
    m._33 = 1.0625f;
    m._43 = -0.5f;
    hr = IDirect3DDevice3_SetTransform(d, D3DTRANSFORMSTATE_PROJECTION, &m);
    if (FAILED(hr)) return hr;
    zero(v, sizeof v);
    for (i = 0; i < 4; ++i) {
        float z = (i & 1) ? 1.0f : 4.0f;
        v[i].x = (i & 1) ? (cut ? 3.0f : 1.0f) : -z;
        v[i].y = (i & 2) ? -z : z;
        v[i].z = z;
        v[i].color = 0xFFFFFFFF;
        v[i].specular = 0xFF000000;
        v[i].tu = cut ? (float)(i & 1) : ((i & 1) ? 0.875f : 0.625f);
        v[i].tv = (i & 2) ? 0.5f : 0.25f;
    }
    return IDirect3DDevice3_DrawPrimitive(d, D3DPT_TRIANGLESTRIP,
        D3DFVF_LVERTEX, v, 4, D3DDP_DONOTLIGHT);
}

/* Exercise the same strip via an execute buffer on this HAL, as
   Stratosphere does for its textured XYZRHW draws. */
static DWORD blend = D3DTBLEND_DECAL;
static int inset;
static int axis;
static int route;
static int wdepth;
static int rows;
static IDirect3D3 *api;

static void wide(D3DLVERTEX *point)
{
    int i;
    for (i = 0; i < 4; ++i) {
        float z = (i & 1) ? 1.0f : 4.0f;
        point[i].x = (i & 1) ? 3.0f : -z;
        point[i].y = (i & 2) ? -z : z;
        point[i].z = z;
        point[i].dwReserved = 0;
        point[i].color = 0xffffffff;
        point[i].specular = 0xff000000;
        point[i].tu = (float)(i & 1);
        point[i].tv = 0.25f;
    }
}

static HRESULT execute(struct target *t, const D3DTLVERTEX *v, DWORD p)
{
    static const GUID iid_device = {0x64108800, 0x957d, 0x11d0,
        {0x89, 0xab, 0x00, 0xa0, 0xc9, 0x05, 0x41, 0x29}};
    struct strip {
        D3DTLVERTEX vertices[4];
        D3DINSTRUCTION copy;
        D3DPROCESSVERTICES pv;
        D3DINSTRUCTION state;
        D3DSTATE rs[2];
        D3DINSTRUCTION triangles;
        D3DTRIANGLE tri[2];
        D3DINSTRUCTION end;
    } *s;
    IDirect3DDevice *d = NULL;
    IDirect3DExecuteBuffer *buffer = NULL;
    D3DEXECUTEBUFFERDESC desc;
    D3DEXECUTEDATA data;
    HRESULT hr;
    int i;
    hr = IDirect3DDevice3_QueryInterface(t->device, &iid_device, (void **)&d);
    if (FAILED(hr)) return hr;
    zero(&desc, sizeof desc);
    desc.dwSize = sizeof desc;
    desc.dwFlags = D3DDEB_BUFSIZE;
    desc.dwBufferSize = sizeof *s;
    hr = IDirect3DDevice_CreateExecuteBuffer(d, &desc, &buffer, NULL);
    if (FAILED(hr)) goto end;
    hr = IDirect3DExecuteBuffer_Lock(buffer, &desc);
    if (FAILED(hr)) goto end;
    s = desc.lpData;
    zero(s, sizeof *s);
    for (i = 0; i < 4; ++i) s->vertices[i] = v[i];
    s->copy.bOpcode = D3DOP_PROCESSVERTICES;
    s->copy.bSize = sizeof s->pv;
    s->copy.wCount = 1;
    s->pv.dwFlags = D3DPROCESSVERTICES_COPY;
    if (route == 5 || route == 9) {
        /* Use the same projection as projected128. The execute buffer
           transforms lit vertices before drawing them. */
        D3DLVERTEX *point = (D3DLVERTEX *)s->vertices;
        s->pv.dwFlags = D3DPROCESSVERTICES_TRANSFORM;
        wide(point);
        if (route == 9) {
            D3DVERTEX *normal = (D3DVERTEX *)s->vertices;
            s->pv.dwFlags = D3DPROCESSVERTICES_TRANSFORMLIGHT;
            for (i = 0; i < 4; ++i) {
                normal[i].nx = normal[i].ny = 0;
                normal[i].nz = -1;
            }
        }
    }
    s->pv.dwCount = 4;
    s->state.bOpcode = D3DOP_STATERENDER;
    s->state.bSize = sizeof s->rs[0];
    s->state.wCount = 2;
    s->rs[0].drstRenderStateType = D3DRENDERSTATE_TEXTUREMAPBLEND;
    s->rs[0].dwArg[0] = blend;
    s->rs[1].drstRenderStateType = D3DRENDERSTATE_TEXTUREPERSPECTIVE;
    s->rs[1].dwArg[0] = p;
    s->triangles.bOpcode = D3DOP_TRIANGLE;
    s->triangles.bSize = sizeof s->tri[0];
    s->triangles.wCount = 2;
    s->tri[0].v1 = 0; s->tri[0].v2 = 1; s->tri[0].v3 = 2;
    s->tri[1].v1 = 2; s->tri[1].v2 = 1; s->tri[1].v3 = 3;
    s->end.bOpcode = D3DOP_EXIT;
    hr = IDirect3DExecuteBuffer_Unlock(buffer);
    if (FAILED(hr)) goto end;
    zero(&data, sizeof data);
    data.dwSize = sizeof data;
    data.dwVertexCount = 4;
    data.dwInstructionOffset = sizeof s->vertices;
    data.dwInstructionLength = sizeof *s - sizeof s->vertices;
    hr = IDirect3DExecuteBuffer_SetExecuteData(buffer, &data);
    if (SUCCEEDED(hr))
        hr = IDirect3DDevice_Execute(d, buffer, (IDirect3DViewport *)t->viewport,
                                    D3DEXECUTE_CLIPPED);
end:
    if (buffer) IDirect3DExecuteBuffer_Release(buffer);
    IDirect3DDevice_Release(d);
    return hr;
}

static void quad(struct target *t, float left, float right, int kind)
{
    D3DTLVERTEX v[4];
    D3DRECT r = {0, 0, 64, 64};
    int i;
    HRESULT hr;
    zero(v, sizeof v);
    for (i = 0; i < 4; i++) {
        v[i].sx = (i & 1) ? 64.0f : 0.0f;
        v[i].sy = (i & 2) ? 64.0f : 0.0f;
        v[i].sz = 0.000382f;
        v[i].rhw = (i & 1) ? right : left;
        v[i].color = 0xFFFFFFFF;
        v[i].specular = 0xFF000000;
        v[i].tu = (i & 1) ? 0.875f : 0.625f;
        v[i].tv = (i & 2) ? 0.5f : 0.25f;
        if (kind >= 14) {
            v[i].sx = (i & 1) ? 128.0f : 0.0f;
            v[i].tu = (i & 1) ? 1.0f : 0.0f;
            if (kind == 16)
                v[i].color = (i & 1) ? 0xFFFFFFFF : 0xFF000000;
        } else if (kind == 9 || kind == 10) {
            /* The fractional positions sampled after clipping. No
               cut and no varying W or UV in this control. */
            v[i].tu = kind == 9 ? 0.6f : 0.85f;
        } else if (kind == 11) {
            /* Vertex fog goes from clear to full blue. */
            v[i].specular = (i & 1) ? 0 : 0xFF000000;
        } else if (kind == 1 || (kind >= 3 && kind <= 8)) {
            v[i].sx = (i & 1) ? 64.0f : -4096.0f;
            if (kind == 3) v[i].sx = (i & 1) ? 64.0f : -64.0f;
            if (kind == 4) v[i].sx = (i & 1) ? 64.0f : -8.0f;
            if (kind == 5) v[i].sx = (i & 1) ? 128.0f : 0.0f;
            if (kind == 6) v[i].sx = (i & 1) ? 4096.0f : 0.0f;
            v[i].tu = (i & 1) ? 1.0f : 0.0f;
        } else if (kind == 2) {
            v[i].sz = 0.25f;
        }
    }
    if (inset) {
        r.x1 = 8; r.y1 = 8; r.x2 = 56; r.y2 = 56;
        for (i = 0; i < 4; ++i) {
            int side = i & (axis ? 2 : 1);
            v[i].sx = (i & 1) ? 64.0f : 0.0f;
            v[i].sy = (i & 2) ? 64.0f : 0.0f;
            v[i].tu = side ? 1.0f : 0.0f;
            v[i].rhw = side ? right : left;
        }
    }
    if (rows) {
        for (i = 0; i < 4; ++i) {
            if (route == 10) v[i].sx += 80;
            v[i].tv = 0.5f + v[i].tu * 0.5f;
            v[i].tu = 0.25f;
        }
    }
    hr = IDirect3DViewport3_Clear2(t->viewport, 1, &r,
                                   D3DCLEAR_TARGET | D3DCLEAR_ZBUFFER,
                                   0xFF808080, 1.0f, 0);
    if (FAILED(hr)) {
        out += wsprintfA(out, "Clear %08lx\r\n", hr);
        return;
    }
    hr = IDirect3DDevice3_BeginScene(t->device);
    if (SUCCEEDED(hr)) {
        if (kind >= 12 && kind <= 15)
            hr = execute(t, v, kind & 1);
        else if (route == 4 || (route >= 6 && route <= 8)) {
            IDirect3DVertexBuffer *vb = NULL;
            D3DVERTEXBUFFERDESC desc;
            D3DTLVERTEX *ptr;
            zero(&desc, sizeof desc);
            desc.dwSize = sizeof desc;
            desc.dwCaps = D3DVBCAPS_SYSTEMMEMORY;
            desc.dwFVF = route >= 7 ? D3DFVF_LVERTEX : D3DFVF_TLVERTEX;
            desc.dwNumVertices = 4;
            hr = IDirect3D3_CreateVertexBuffer(api, &desc, &vb, 0, NULL);
            if (SUCCEEDED(hr)) {
                hr = IDirect3DVertexBuffer_Lock(vb, DDLOCK_WAIT,
                                               (void **)&ptr, NULL);
                if (SUCCEEDED(hr)) {
                    if (route >= 7) wide((D3DLVERTEX *)ptr);
                    else for (i = 0; i < 4; ++i) ptr[i] = v[i];
                    hr = IDirect3DVertexBuffer_Unlock(vb);
                }
                if (SUCCEEDED(hr) && route == 6) {
                    WORD order[4] = {0, 1, 2, 3};
                    hr = IDirect3DDevice3_DrawIndexedPrimitiveVB(t->device,
                        D3DPT_TRIANGLESTRIP, vb, order, 4, 0);
                } else if (SUCCEEDED(hr) && route == 8) {
                    IDirect3DVertexBuffer *dest = NULL;
                    desc.dwFVF = D3DFVF_TLVERTEX;
                    hr = IDirect3D3_CreateVertexBuffer(api, &desc, &dest, 0, NULL);
                    if (SUCCEEDED(hr)) {
                        hr = IDirect3DVertexBuffer_ProcessVertices(dest,
                            D3DVOP_TRANSFORM | D3DVOP_CLIP, 0, 4, vb, 0,
                            t->device, 0);
                        if (SUCCEEDED(hr))
                            hr = IDirect3DDevice3_DrawPrimitiveVB(t->device,
                                D3DPT_TRIANGLESTRIP, dest, 0, 4, 0);
                        IDirect3DVertexBuffer_Release(dest);
                    }
                } else if (SUCCEEDED(hr))
                    hr = IDirect3DDevice3_DrawPrimitiveVB(t->device,
                        D3DPT_TRIANGLESTRIP, vb, 0, 4, 0);
                IDirect3DVertexBuffer_Release(vb);
            }
        } else if (route == 2) {
            WORD order[4] = {0, 1, 2, 3};
            hr = IDirect3DDevice3_DrawIndexedPrimitive(t->device,
                D3DPT_TRIANGLESTRIP, D3DFVF_TLVERTEX, v, 4, order, 4, 0);
        } else if (route == 3)
            hr = IDirect3DDevice3_DrawPrimitive(t->device,
                D3DPT_TRIANGLESTRIP, D3DFVF_TLVERTEX, v, 4, D3DDP_DONOTCLIP);
        else if (kind == 7 || kind == 8)
            hr = projected(t->device, kind == 8);
        else
            hr = IDirect3DDevice3_DrawPrimitive(t->device,
                D3DPT_TRIANGLESTRIP, D3DFVF_TLVERTEX, v, 4, 0);
        if (kind == 2 && SUCCEEDED(hr)) {
            /* The farther solid-red band must not replace the first. */
            for (i = 0; i < 4; ++i) {
                v[i].sz = 0.75f;
                v[i].rhw = wdepth ? 0.625f : 1.0f;
                v[i].tu = 0.25f;
                if (rows) v[i].tv = 0.625f;
            }
            hr = IDirect3DDevice3_DrawPrimitive(t->device,
                D3DPT_TRIANGLESTRIP, D3DFVF_TLVERTEX, v, 4, 0);
        }
        IDirect3DDevice3_EndScene(t->device);
    }
    out += wsprintfA(out, "%08lx", hr);
    Sleep(200);
    read_back(t->surface);
}


static void texture(IDirectDraw4 *dd, struct target *t)
{
    IDirect3DDevice3 *d = t->device;
    IDirectDrawSurface4 *surface = NULL;
    IDirect3DTexture2 *tex = NULL;
    DDSURFACEDESC2 desc;
    HRESULT hr;
    int x, y, p, f;
    zero(&desc, sizeof desc);
    desc.dwSize = sizeof desc;
    desc.dwFlags = DDSD_CAPS | DDSD_WIDTH | DDSD_HEIGHT | DDSD_PIXELFORMAT;
    desc.dwWidth = desc.dwHeight = 256;
    desc.ddsCaps.dwCaps = DDSCAPS_TEXTURE | DDSCAPS_VIDEOMEMORY;
    desc.ddpfPixelFormat.dwSize = sizeof desc.ddpfPixelFormat;
    desc.ddpfPixelFormat.dwFlags = DDPF_RGB | DDPF_ALPHAPIXELS;
    desc.ddpfPixelFormat.dwRGBBitCount = 16;
    desc.ddpfPixelFormat.dwRGBAlphaBitMask = 0x8000;
    desc.ddpfPixelFormat.dwRBitMask = 0x7C00;
    desc.ddpfPixelFormat.dwGBitMask = 0x03E0;
    desc.ddpfPixelFormat.dwBBitMask = 0x001F;
    hr = IDirectDraw4_CreateSurface(dd, &desc, &surface, NULL);
    out += wsprintfA(out, "texture %08lx\r\n", hr);
    if (FAILED(hr)) return;
    hr = IDirectDrawSurface4_Lock(surface, NULL, &desc, DDLOCK_WAIT, NULL);
    if (FAILED(hr)) goto end;
    for (y = 0; y < 256; ++y) {
        WORD *row = (WORD *)((BYTE *)desc.lpSurface + y * desc.lPitch);
        for (x = 0; x < 256; ++x) {
            int value = y >= 128 ? y : x;
            row[x] = 0x801f | ((value >> 3) << 10) | ((value & 7) << 7);
        }
    }
    IDirectDrawSurface4_Unlock(surface, NULL);
    hr = IDirectDrawSurface4_QueryInterface(surface, &iid_tex2, (void **)&tex);
    if (FAILED(hr)) goto end;
    hr = IDirect3DDevice3_SetTexture(d, 0, tex);
    out += wsprintfA(out, "SetTexture %08lx\r\n", hr);
    if (FAILED(hr)) goto end;
    IDirect3DDevice3_SetRenderState(d, D3DRENDERSTATE_ZENABLE, TRUE);
    IDirect3DDevice3_SetRenderState(d, D3DRENDERSTATE_ZWRITEENABLE, TRUE);
    IDirect3DDevice3_SetRenderState(d, D3DRENDERSTATE_ZFUNC, D3DCMP_LESSEQUAL);
    IDirect3DDevice3_SetRenderState(d, D3DRENDERSTATE_CULLMODE, D3DCULL_NONE);
    IDirect3DDevice3_SetRenderState(d, D3DRENDERSTATE_TEXTUREMAPBLEND,
                                   D3DTBLEND_MODULATE);
    for (f = 0; f <= 1; ++f) {
        DWORD mode = f ? D3DFILTER_LINEAR : D3DFILTER_NEAREST;
        IDirect3DDevice3_SetRenderState(d, D3DRENDERSTATE_TEXTUREMAG, mode);
        IDirect3DDevice3_SetRenderState(d, D3DRENDERSTATE_TEXTUREMIN, mode);
        for (p = 0; p <= 1; ++p) {
            hr = IDirect3DDevice3_SetRenderState(
                d, D3DRENDERSTATE_TEXTUREPERSPECTIVE, p);
            out += wsprintfA(out, "linear=%d persp=%d %08lx\r\n", f, p, hr);
            out += wsprintfA(out, "  low ");
            quad(t, 1, 1, 0);
            out += wsprintfA(out, "  high ");
            quad(t, 2617.5f, 2617.5f, 0);
            out += wsprintfA(out, "  varying ");
            quad(t, 1, 4, 0);
            out += wsprintfA(out, "  cut ");
            quad(t, 64, 1, 1);
            out += wsprintfA(out, "  depth ");
            quad(t, 1, 4, 2);
            out += wsprintfA(out, "  left64 ");
            quad(t, 1, 4, 3);
            out += wsprintfA(out, "  left8 ");
            quad(t, 1, 4, 4);
            out += wsprintfA(out, "  right128 ");
            quad(t, 1, 4, 5);
            out += wsprintfA(out, "  right4096 ");
            quad(t, 1, 64, 6);
            out += wsprintfA(out, "  rhw128 ");
            quad(t, 128, 128, 0);
            out += wsprintfA(out, "  rhw512 ");
            quad(t, 512, 512, 0);
            out += wsprintfA(out, "  rhw1024 ");
            quad(t, 1024, 1024, 0);
            out += wsprintfA(out, "  rhw1800 ");
            quad(t, 1800, 1800, 0);
            out += wsprintfA(out, "  rhw2048 ");
            quad(t, 2048, 2048, 0);
            out += wsprintfA(out, "  rhw2432 ");
            quad(t, 2432, 2432, 0);
            out += wsprintfA(out, "  rhw3072 ");
            quad(t, 3072, 3072, 0);
            out += wsprintfA(out, "  rhw4096 ");
            quad(t, 4096, 4096, 0);
            out += wsprintfA(out, "  rhw8192 ");
            quad(t, 8192, 8192, 0);
            out += wsprintfA(out, "  rhw512to2048 ");
            quad(t, 512, 2048, 0);
            out += wsprintfA(out, "  rhw2048to512 ");
            quad(t, 2048, 512, 0);
            out += wsprintfA(out, "  projected ");
            quad(t, 1, 4, 7);
            out += wsprintfA(out, "  projected128 ");
            quad(t, 1, 4, 8);
            out += wsprintfA(out, "  flat153 ");
            quad(t, 1, 1, 9);
            out += wsprintfA(out, "  flat217 ");
            quad(t, 1, 1, 10);
            hr = IDirect3DDevice3_SetRenderState(
                d, D3DRENDERSTATE_FOGCOLOR, 0x000000FF);
            if (SUCCEEDED(hr))
                hr = IDirect3DDevice3_SetRenderState(
                    d, D3DRENDERSTATE_FOGENABLE, TRUE);
            if (FAILED(hr)) goto end;
            out += wsprintfA(out, "  fog ");
            quad(t, 1, 4, 11);
            out += wsprintfA(out, "  fogFlat ");
            quad(t, 1, 1, 11);
            IDirect3DDevice3_SetRenderState(d, D3DRENDERSTATE_FOGENABLE,
                                           FALSE);
            out += wsprintfA(out, "  execute ");
            IDirect3DDevice3_SetRenderState(
                d, D3DRENDERSTATE_TEXTUREPERSPECTIVE, !p);
            quad(t, 1, 4, p ? 13 : 12);
            out += wsprintfA(out, "  execute128 ");
            IDirect3DDevice3_SetRenderState(
                d, D3DRENDERSTATE_TEXTUREPERSPECTIVE, !p);
            quad(t, 1, 4, p ? 15 : 14);
            if (!f && !p) {
                /* Neither channel consumes the bound texture. */
                IDirect3DDevice3_SetTextureStageState(
                    d, 0, D3DTSS_COLORARG1, D3DTA_DIFFUSE);
                IDirect3DDevice3_SetTextureStageState(
                    d, 0, D3DTSS_COLORARG2, D3DTA_TEXTURE);
                IDirect3DDevice3_SetTextureStageState(
                    d, 0, D3DTSS_COLOROP, D3DTOP_SELECTARG1);
                IDirect3DDevice3_SetTextureStageState(
                    d, 0, D3DTSS_ALPHAARG1, D3DTA_TEXTURE);
                IDirect3DDevice3_SetTextureStageState(
                    d, 0, D3DTSS_ALPHAARG2, D3DTA_DIFFUSE);
                IDirect3DDevice3_SetTextureStageState(
                    d, 0, D3DTSS_ALPHAOP, D3DTOP_SELECTARG2);
                out += wsprintfA(out, "  diffuseBound ");
                quad(t, 1, 4, 16);
                hr = IDirect3DDevice3_SetTexture(d, 0, NULL);
                if (FAILED(hr)) goto end;
                out += wsprintfA(out, "  diffuseUnbound ");
                quad(t, 1, 4, 16);
                hr = IDirect3DDevice3_SetTexture(d, 0, tex);
                if (FAILED(hr)) goto end;
            }
            IDirect3DDevice3_SetRenderState(
                d, D3DRENDERSTATE_TEXTUREMAPBLEND, D3DTBLEND_MODULATE);
        }
    }
    for (inset = 0; inset <= 1; ++inset) {
        int b;
        if (inset) {
            D3DVIEWPORT2 vp;
            zero(&vp, sizeof vp);
            vp.dwSize = sizeof vp;
            vp.dwX = vp.dwY = 8;
            vp.dwWidth = vp.dwHeight = 48;
            vp.dvClipX = -1; vp.dvClipY = 1;
            vp.dvClipWidth = vp.dvClipHeight = 2;
            vp.dvMaxZ = 1;
            hr = IDirect3DViewport3_SetViewport2(t->viewport, &vp);
            if (FAILED(hr)) goto end;
            hr = IDirect3DDevice3_SetCurrentViewport(d, t->viewport);
            if (FAILED(hr)) goto end;
        }
        IDirect3DDevice3_SetRenderState(d, D3DRENDERSTATE_TEXTUREMAG, D3DFILTER_NEAREST);
        IDirect3DDevice3_SetRenderState(d, D3DRENDERSTATE_TEXTUREMIN, D3DFILTER_NEAREST);
        for (p = 0; p < 2; ++p) {
            out += wsprintfA(out, "linear=0 persp=%d 00000000\r\n", p);
            if (!inset) {
                hr = IDirect3DDevice3_SetRenderState(
                    d, D3DRENDERSTATE_TEXTUREMAPBLEND, D3DTBLEND_MODULATE);
                if (FAILED(hr)) goto end;
                hr = IDirect3DDevice3_SetRenderState(
                    d, D3DRENDERSTATE_TEXTUREPERSPECTIVE, p);
                if (FAILED(hr)) goto end;
                route = 0;
                hr = IDirect3DDevice3_SetRenderState(
                    d, D3DRENDERSTATE_ZENABLE, D3DZB_USEW);
                if (FAILED(hr)) goto end;
                wdepth = 1;
                out += wsprintfA(out, "  depthW ");
                quad(t, 0.25f, 1, 2);
                wdepth = 0;
                hr = IDirect3DDevice3_SetRenderState(
                    d, D3DRENDERSTATE_ZENABLE, D3DZB_TRUE);
                if (FAILED(hr)) goto end;
                hr = IDirect3DDevice3_SetRenderState(
                    d, D3DRENDERSTATE_FOGTABLEMODE, D3DFOG_LINEAR);
                if (FAILED(hr)) goto end;
                IDirect3DDevice3_SetRenderState(
                    d, D3DRENDERSTATE_FOGSTART, 0x3fa00000); /* 1.25 */
                IDirect3DDevice3_SetRenderState(
                    d, D3DRENDERSTATE_FOGEND, 0x40000000); /* 2 */
                IDirect3DDevice3_SetRenderState(
                    d, D3DRENDERSTATE_FOGENABLE, TRUE);
                out += wsprintfA(out, "  tableFog ");
                quad(t, 0.25f, 1, 0);
                IDirect3DDevice3_SetRenderState(
                    d, D3DRENDERSTATE_FOGENABLE, FALSE);
                IDirect3DDevice3_SetRenderState(
                    d, D3DRENDERSTATE_FOGTABLEMODE, D3DFOG_NONE);
            }
            if (!inset) {
                blend = D3DTBLEND_DECAL;
                IDirect3DDevice3_SetRenderState(d, D3DRENDERSTATE_TEXTUREMAPBLEND, blend);
                for (route = 6; route <= 9; ++route) {
                    out += wsprintfA(out, "  wideDec%s ",
                        route == 6 ? "IndexedVB" : route == 7 ? "LitVB" :
                        route == 8 ? "ProcessedVB" : "TransformLight");
                    quad(t, 1, 4, route == 9 ? 14 + p : 5);
                }
            }
            for (b = 0; b < 2; ++b) {
                blend = b ? D3DTBLEND_MODULATE : D3DTBLEND_DECAL;
                for (axis = 0; axis <= inset; ++axis) {
                    for (route = 0; route <= (inset ? 4 : 5); ++route) {
                        hr = IDirect3DDevice3_SetRenderState(
                            d, D3DRENDERSTATE_TEXTUREMAPBLEND, blend);
                        if (FAILED(hr)) goto end;
                        hr = IDirect3DDevice3_SetRenderState(
                            d, D3DRENDERSTATE_TEXTUREPERSPECTIVE, p);
                        if (FAILED(hr)) goto end;
                        out += wsprintfA(out, "  %s%s%s ",
                            inset ? (axis ? "insetY" : "insetX") : "wide",
                            b ? "Mod" : "Dec",
                            route == 0 ? "Draw" : route == 1 ? "Exec" :
                            route == 2 ? "Indexed" : route == 3 ? "NoClip" :
                            route == 4 ? "VB" : "Transform");
                        quad(t, 1, 4, (route == 1 || route == 5) ? 14 + p : 5);
                    }
                }
            }
        }
    }
    /* The lower half of the same texture encodes the row. */
    rows = 1;
    axis = 1;
    blend = D3DTBLEND_MODULATE;
    for (p = 0; p < 2; ++p) {
        D3DSTATS before, after;
        HRESULT first, last;
        hr = IDirect3DDevice3_SetRenderState(d, D3DRENDERSTATE_TEXTUREPERSPECTIVE, p);
        if (FAILED(hr)) goto end;
        out += wsprintfA(out, "linear=0 persp=%d %08lx\r\n", p, hr);
        route = 0;
        zero(&before, sizeof before);
        zero(&after, sizeof after);
        before.dwSize = after.dwSize = sizeof before;
        first = IDirect3DDevice3_GetStats(d, &before);
        out += wsprintfA(out, "  insetV ");
        quad(t, 1, 4, 5);
        last = IDirect3DDevice3_GetStats(d, &after);
        out += wsprintfA(out, "stats %08lx %08lx triangles %lu %lu vertices %lu %lu\r\n",
                         first, last, before.dwTrianglesDrawn, after.dwTrianglesDrawn,
                         before.dwVerticesProcessed, after.dwVerticesProcessed);
        route = 10;
        out += wsprintfA(out, "  outsideV ");
        quad(t, 1, 4, 5);
        first = IDirect3DDevice3_GetStats(d, &before);
        out += wsprintfA(out, "outside stats %08lx triangles %lu vertices %lu\r\n",
                         first, before.dwTrianglesDrawn, before.dwVerticesProcessed);
        if (SUCCEEDED(first)) {
            D3DTLVERTEX edge[3];
            int i;
            zero(edge, sizeof edge);
            for (i = 0; i < 3; ++i) {
                edge[i].sx = i == 0 ? 56.0f : 60.0f;
                edge[i].sy = i == 2 ? 24.0f : 16.0f;
                edge[i].sz = 0.25f;
                edge[i].rhw = 1.0f;
                edge[i].color = 0xFFFFFFFF;
                edge[i].tu = i == 0 ? 0.0f : 1.0f;
                edge[i].tv = i == 2 ? 1.0f : 0.0f;
            }
            hr = IDirect3DDevice3_SetRenderState(d, D3DRENDERSTATE_CULLMODE, D3DCULL_CW);
            if (FAILED(hr)) goto end;
            hr = IDirect3DDevice3_BeginScene(d);
            if (FAILED(hr)) goto end;
            hr = IDirect3DDevice3_DrawPrimitive(d, D3DPT_TRIANGLELIST, D3DFVF_TLVERTEX,
                                               edge, 3, 0);
            last = IDirect3DDevice3_EndScene(d);
            if (FAILED(hr) || FAILED(last)) goto end;
            last = IDirect3DDevice3_GetStats(d, &after);
            out += wsprintfA(out, "edge stats %08lx triangles %lu vertices %lu\r\n",
                             last, after.dwTrianglesDrawn, after.dwVerticesProcessed);
            hr = IDirect3DDevice3_SetRenderState(d, D3DRENDERSTATE_CULLMODE, D3DCULL_NONE);
            if (FAILED(hr)) goto end;
        }
        route = 1;
        out += wsprintfA(out, "  insetVExec ");
        quad(t, 1, 4, 14 + p);
        route = 0;
        hr = IDirect3DDevice3_SetRenderState(d, D3DRENDERSTATE_ZENABLE, D3DZB_USEW);
        if (FAILED(hr)) goto end;
        wdepth = 1;
        out += wsprintfA(out, "  insetVDepth ");
        quad(t, 0.25f, 1, 2);
        wdepth = 0;
        IDirect3DDevice3_SetRenderState(d, D3DRENDERSTATE_ZENABLE, D3DZB_TRUE);
        IDirect3DDevice3_SetRenderState(d, D3DRENDERSTATE_FOGTABLEMODE, D3DFOG_LINEAR);
        IDirect3DDevice3_SetRenderState(d, D3DRENDERSTATE_FOGENABLE, TRUE);
        out += wsprintfA(out, "  insetVFog ");
        quad(t, 0.25f, 1, 0);
        IDirect3DDevice3_SetRenderState(d, D3DRENDERSTATE_FOGENABLE, FALSE);
        IDirect3DDevice3_SetRenderState(d, D3DRENDERSTATE_FOGTABLEMODE, D3DFOG_NONE);
    }
    IDirect3DDevice3_SetTexture(d, 0, NULL);
end:
    IDirect3DDevice3_SetTexture(d, 0, NULL);
    if (tex) IDirect3DTexture2_Release(tex);
    IDirectDrawSurface4_Release(surface);
}

static void device(IDirectDraw4 *dd, IDirect3D3 *d3d, const GUID *guid,
                   const char *name, DWORD memory)
{
    struct target t;
    IDirectDrawSurface4 *depth = NULL;
    DDSURFACEDESC2 d;
    D3DVIEWPORT2 vp;
    HRESULT hr;
    zero(&t, sizeof t);
    out += wsprintfA(out, "== %s\r\n", name);
    zero(&d, sizeof d);
    d.dwSize = sizeof d;
    d.dwFlags = DDSD_CAPS | DDSD_WIDTH | DDSD_HEIGHT | DDSD_PIXELFORMAT;
    d.dwWidth = d.dwHeight = 64;
    d.ddsCaps.dwCaps = DDSCAPS_OFFSCREENPLAIN | DDSCAPS_3DDEVICE | memory;
    d.ddpfPixelFormat.dwSize = sizeof d.ddpfPixelFormat;
    d.ddpfPixelFormat.dwFlags = DDPF_RGB;
    d.ddpfPixelFormat.dwRGBBitCount = 16;
    d.ddpfPixelFormat.dwRBitMask = 0xF800;
    d.ddpfPixelFormat.dwGBitMask = 0x07E0;
    d.ddpfPixelFormat.dwBBitMask = 0x001F;
    hr = IDirectDraw4_CreateSurface(dd, &d, &t.surface, NULL);
    out += wsprintfA(out, "target CreateSurface %08lx\r\n", hr);
    if (FAILED(hr))
        return;
    d.ddsCaps.dwCaps = DDSCAPS_ZBUFFER | memory;
    zero(&d.ddpfPixelFormat, sizeof d.ddpfPixelFormat);
    d.ddpfPixelFormat.dwSize = sizeof d.ddpfPixelFormat;
    d.ddpfPixelFormat.dwFlags = DDPF_ZBUFFER;
    d.ddpfPixelFormat.dwZBufferBitDepth = 16;
    d.ddpfPixelFormat.dwZBitMask = 0xffff;
    hr = IDirectDraw4_CreateSurface(dd, &d, &depth, NULL);
    if (SUCCEEDED(hr))
        hr = IDirectDrawSurface4_AddAttachedSurface(t.surface, depth);
    out += wsprintfA(out, "Z16 %08lx\r\n", hr);
    if (FAILED(hr)) goto done;
    hr = IDirect3D3_CreateDevice(d3d, guid, t.surface, &t.device, NULL);
    out += wsprintfA(out, "CreateDevice %08lx\r\n", hr);
    if (FAILED(hr))
        goto done;
    hr = IDirect3D3_CreateViewport(d3d, &t.viewport, NULL);
    if (FAILED(hr))
        goto done;
    IDirect3DDevice3_AddViewport(t.device, t.viewport);
    zero(&vp, sizeof vp);
    vp.dwSize = sizeof vp;
    vp.dwWidth = vp.dwHeight = 64;
    vp.dvClipX = -1.0f;
    vp.dvClipY = 1.0f;
    vp.dvClipWidth = vp.dvClipHeight = 2.0f;
    vp.dvMaxZ = 1.0f;
    IDirect3DViewport3_SetViewport2(t.viewport, &vp);
    IDirect3DDevice3_SetCurrentViewport(t.device, t.viewport);
    api = d3d;
    texture(dd, &t);
done:
    if (t.device)
        IDirect3DDevice3_Release(t.device);
    if (depth) IDirectDrawSurface4_Release(depth);
    IDirectDrawSurface4_Release(t.surface);
    save();
}

void entry(void)
{
    IDirectDraw *dd1 = NULL;
    IDirectDraw4 *dd = NULL;
    IDirect3D3 *d3d = NULL;
    DDDEVICEIDENTIFIER id;
    DWORD v = GetVersion();
    HWND wnd;
    HRESULT hr;
    out = text;
    out += wsprintfA(out, "GetVersion %08lx\r\n", v);
    hr = DirectDrawCreate(NULL, &dd1, NULL);
    out += wsprintfA(out, "DirectDrawCreate %08lx\r\n", hr);
    if (FAILED(hr))
        goto end;
    IDirectDraw_QueryInterface(dd1, &iid_dd4, (void **)&dd);
    IDirectDraw_QueryInterface(dd1, &iid_d3d3, (void **)&d3d);
    if (!dd || !d3d) {
        out += wsprintfA(out, "no IDirectDraw4 or IDirect3D3\r\n");
        goto end;
    }
    zero(&id, sizeof id);
    hr = IDirectDraw4_GetDeviceIdentifier(dd, &id, 0);
    out += wsprintfA(out, "GetDeviceIdentifier %08lx driver \"%s\" \"%s\"\r\n",
                     hr, id.szDriver, id.szDescription);
    IDirect3D3_EnumDevices(d3d, device_found, NULL);
    wnd = CreateWindowExA(WS_EX_TOPMOST, "STATIC", "RHW",
                          WS_POPUP | WS_VISIBLE, 0, 0, 640, 480, NULL, NULL,
                          NULL, NULL);
    hr = IDirectDraw4_SetCooperativeLevel(
        dd, wnd, DDSCL_EXCLUSIVE | DDSCL_FULLSCREEN | DDSCL_FPUSETUP);
    out += wsprintfA(out, "SetCooperativeLevel %08lx\r\n", hr);
    hr = IDirectDraw4_SetDisplayMode(dd, 640, 480, 16, 0, 0);
    out += wsprintfA(out, "SetDisplayMode %08lx\r\n", hr);
    save();
    device(dd, d3d, &iid_hal, "HAL", DDSCAPS_VIDEOMEMORY);
    IDirectDraw4_RestoreDisplayMode(dd);
    IDirectDraw4_SetCooperativeLevel(dd, wnd, DDSCL_NORMAL);
    DestroyWindow(wnd);
end:
    out += wsprintfA(out, "done\r\n");
    save();
    ExitProcess(0);
}
