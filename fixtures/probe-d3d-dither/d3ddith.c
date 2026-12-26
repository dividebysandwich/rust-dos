/* D3DDITH.EXE: what 3dfx's Direct3D driver sets on a 3dfx card for a
   dithered draw and a blended one, and what the draws leave.

   It draws with IDirect3DDevice2 on the HAL, full screen at 640x480 in 16
   bits: on the last DirectDraw device there is, which is a Voodoo Graphics
   or Voodoo2 beside another card, or else the first display. After each draw it locks the back buffer, which waits for the
   card, reads the card's own registers and logs them with a 4x4 block of
   raw pixels. The registers are found through the page tables, which
   Windows 98 maps at FF800000: the page whose physical address is the
   card's first base address, plus 2 MB on a Banshee or Voodoo3. Only ring 0 can read the tables,
   so the program sets an interrupt gate of its own for a moment. A build
   with /DNO_RING0, for rust-dos's built-in Windows, leaves that out.

   Writes C:\PRB\D3DDITH.TXT. Built without the C runtime (build.cmd). */
#define COBJMACROS
#define WIN32_LEAN_AND_MEAN
#include <windows.h>
#include <ddraw.h>
#include <d3d.h>

int _fltused;
static HANDLE file;
static IDirectDraw *dd;
static IDirect3DDevice2 *dev;
static IDirectDrawSurface *front, *back;
static volatile DWORD *regs;
static D3DTEXTUREHANDLE texture;
static IDirectDrawSurface *card_texture;

#pragma function(memset)
void *__cdecl memset(void *p, int c, size_t n)
{
    volatile unsigned char *q = p;
    while (n--)
        *q++ = (unsigned char)c;
    return p;
}

static void put(const char *fmt, ...)
{
    char line[512];
    DWORD w;
    int n;
    va_list ap;
    va_start(ap, fmt);
    n = wvsprintfA(line, fmt, ap);
    va_end(ap);
    WriteFile(file, line, n, &w, 0);
    FlushFileBuffers(file);
}

static DWORD pci(DWORD at)
{
    DWORD v;
    __asm {
        mov dx, 0CF8h
        mov eax, at
        out dx, eax
        mov dx, 0CFCh
        in eax, dx
        mov v, eax
    }
    return v;
}

static DWORD card, registers, status, values[5];

/* In ring 0: the card's 3D registers in the linear address space, and
   what they hold once the card is idle. */
static void __cdecl ring0_work(void)
{
    const DWORD *tables = (const DWORD *)0xFF800000;
    const DWORD *directory = (const DWORD *)0xFFBFE000;
    DWORD page, i;
    if (!regs)
        for (page = 0x80000; page < 0xFF800; page++) {
            if (!(directory[page >> 10] & 1) || (directory[page >> 10] & 0x80)) {
                page |= 0x3FF;
                continue;
            }
            if ((tables[page] & 1) && (tables[page] & ~0xFFFu) == registers) {
                regs = (volatile DWORD *)(page << 12);
                break;
            }
        }
    if (!regs)
        return;
    for (i = 0; i < 1000000 && regs[0] & 0x380; i++)
        ;
    status = regs[0];
    for (i = 0; i < 5; i++)
        values[i] = regs[(0x104 + 4 * i) / 4];
}

static __declspec(naked) void gate(void)
{
    __asm {
        pushad
        call ring0_work
        popad
        iretd
    }
}

/* Read the registers through an interrupt gate of our own: Windows 98
   lets a program write to the interrupt table. */
static void ring0(void)
{
    BYTE idtr[6];
    WORD *entry;
    WORD low, high, kind;
    DWORD to = (DWORD)gate;
    __asm sidt fword ptr idtr
    entry = (WORD *)(*(DWORD *)(idtr + 2) + 5 * 8);
    low = entry[0];
    kind = entry[2];
    high = entry[3];
    entry[0] = (WORD)to;
    entry[2] = 0xEE00;
    entry[3] = (WORD)(to >> 16);
    __asm int 5
    entry[0] = low;
    entry[2] = kind;
    entry[3] = high;
}

static void find_registers(void)
{
    DWORD bus, slot, id;
    OSVERSIONINFOA os;
    os.dwOSVersionInfoSize = sizeof os;
    GetVersionExA(&os);
    put("Windows %u.%u.%u platform %u\r\n", os.dwMajorVersion, os.dwMinorVersion,
        LOWORD(os.dwBuildNumber), os.dwPlatformId);
    for (bus = 0; bus < 2 && !card; bus++)
        for (slot = 0; slot < 32; slot++) {
            DWORD at = 0x80000000 | bus << 16 | slot << 11;
            id = pci(at);
            if ((id & 0xFFFF) == 0x121A) {
                card = pci(at | 0x10) & ~15u;
                /* 1 is a Voodoo Graphics and 2 a Voodoo2. */
                registers = card + (id >> 16 > 2 ? 0x200000 : 0);
                put("3dfx card %08lX\r\n", id);
                break;
            }
        }
#ifndef NO_RING0
    if (card)
        ring0();
#endif
    put(regs ? "the card's registers are mapped\r\n" : "the card's registers weren't found\r\n");
}

static void result(const char *what)
{
    DDSURFACEDESC sd;
    HRESULT hr;
    int x, y;
    memset(&sd, 0, sizeof sd);
    sd.dwSize = sizeof sd;
    hr = IDirectDrawSurface_Lock(back, 0, &sd, DDLOCK_WAIT | DDLOCK_READONLY, 0);
    put("%s\r\n", what);
    if (hr) {
        put("  Lock %08lX\r\n", hr);
        return;
    }
    if (regs) {
        ring0();
        put("  status %08lX fbzColorPath %08lX fogMode %08lX alphaMode %08lX fbzMode %08lX lfbMode %08lX\r\n",
            status, values[0], values[1], values[2], values[3], values[4]);
    }
    for (y = 16; y < 20; y++) {
        const WORD *p = (const WORD *)((const BYTE *)sd.lpSurface + y * sd.lPitch);
        put("  ");
        for (x = 16; x < 20; x++)
            put(" %02u,%02u,%02u", p[x] >> 11, p[x] >> 5 & 63, p[x] & 31);
        put("\r\n");
    }
    IDirectDrawSurface_Unlock(back, 0);
}

static void set(D3DRENDERSTATETYPE s, DWORD v)
{
    HRESULT hr = IDirect3DDevice2_SetRenderState(dev, s, v);
    if (hr)
        put("  state %u = %u: %08lX\r\n", s, v, hr);
}

/* Draw `count` layers of `color` over a background of 5-6-5 `under`. */
static void layers(const char *what, WORD under, DWORD color, int count, DWORD dither,
    DWORD blend, DWORD src, DWORD dest, D3DTEXTUREHANDLE tex)
{
    static D3DTLVERTEX v[4];
    char line[160];
    DDBLTFX fx;
    HRESULT hr;
    int i;
    memset(&fx, 0, sizeof fx);
    fx.dwSize = sizeof fx;
    fx.dwFillColor = under;
    IDirectDrawSurface_Blt(back, 0, 0, 0, DDBLT_COLORFILL | DDBLT_WAIT, &fx);
    for (i = 0; i < 4; i++) {
        memset(&v[i], 0, sizeof v[i]);
        v[i].sx = i & 1 ? 64.0f : 0.0f;
        v[i].sy = i & 2 ? 64.0f : 0.0f;
        v[i].sz = 0.5f;
        v[i].rhw = 1.0f;
        v[i].color = color;
        v[i].specular = 0xFF000000;
        v[i].tu = i & 1 ? 1.0f : 0.0f;
        v[i].tv = i & 2 ? 1.0f : 0.0f;
    }
    set(D3DRENDERSTATE_TEXTUREHANDLE, tex);
    set(D3DRENDERSTATE_TEXTUREMAPBLEND, tex ? D3DTBLEND_DECAL : D3DTBLEND_MODULATE);
    set(D3DRENDERSTATE_DITHERENABLE, dither);
    set(D3DRENDERSTATE_ALPHABLENDENABLE, blend);
    set(D3DRENDERSTATE_SRCBLEND, src);
    set(D3DRENDERSTATE_DESTBLEND, dest);
    hr = IDirect3DDevice2_BeginScene(dev);
    for (i = 0; i < count && !hr; i++)
        hr = IDirect3DDevice2_DrawPrimitive(dev, D3DPT_TRIANGLESTRIP, D3DVT_TLVERTEX, v, 4, D3DDP_WAIT);
    IDirect3DDevice2_EndScene(dev);
    if (hr)
        put("  draw %08lX\r\n", hr);
    wsprintfA(line, "%s: %d x %08lX over %04X, dither %u, blend %u (%u, %u)%s", what, count, color,
        under, dither, blend, src, dest, tex ? ", texture" : "");
    result(line);
}

static HRESULT CALLBACK format(DDSURFACEDESC *sd, void *p)
{
    DDPIXELFORMAT *f = &sd->ddpfPixelFormat;
    put("  texture format: flags %08lX FourCC %08lX bits %u masks %08lX %08lX %08lX %08lX\r\n",
        f->dwFlags, f->dwFourCC, f->dwRGBBitCount, f->dwRBitMask, f->dwGBitMask, f->dwBBitMask,
        f->dwRGBAlphaBitMask);
    return D3DENUMRET_OK;
}

/* A 4-4-4-4 texture of dark grey with an alpha of 5/15, as smoke has. */
static void make_texture(void)
{
    DDSURFACEDESC sd;
    IDirectDrawSurface *system = 0, *video = 0;
    IDirect3DTexture2 *from = 0, *to = 0;
    HRESULT hr;
    int x, y;
    memset(&sd, 0, sizeof sd);
    sd.dwSize = sizeof sd;
    sd.dwFlags = DDSD_CAPS | DDSD_WIDTH | DDSD_HEIGHT | DDSD_PIXELFORMAT;
    sd.dwWidth = sd.dwHeight = 64;
    sd.ddpfPixelFormat.dwSize = sizeof sd.ddpfPixelFormat;
    sd.ddpfPixelFormat.dwFlags = DDPF_RGB | DDPF_ALPHAPIXELS;
    sd.ddpfPixelFormat.dwRGBBitCount = 16;
    sd.ddpfPixelFormat.dwRBitMask = 0x0F00;
    sd.ddpfPixelFormat.dwGBitMask = 0x00F0;
    sd.ddpfPixelFormat.dwBBitMask = 0x000F;
    sd.ddpfPixelFormat.dwRGBAlphaBitMask = 0xF000;
    sd.ddsCaps.dwCaps = DDSCAPS_TEXTURE | DDSCAPS_SYSTEMMEMORY;
    hr = IDirectDraw_CreateSurface(dd, &sd, &system, 0);
    if (!hr) {
        DDSURFACEDESC l;
        memset(&l, 0, sizeof l);
        l.dwSize = sizeof l;
        hr = IDirectDrawSurface_Lock(system, 0, &l, DDLOCK_WAIT, 0);
        for (y = 0; y < 64 && !hr; y++)
            for (x = 0; x < 64; x++)
                ((WORD *)((BYTE *)l.lpSurface + y * l.lPitch))[x] = 0x5111;
        IDirectDrawSurface_Unlock(system, 0);
    }
    sd.ddsCaps.dwCaps = DDSCAPS_TEXTURE | DDSCAPS_VIDEOMEMORY | DDSCAPS_ALLOCONLOAD;
    if (!hr)
        hr = IDirectDraw_CreateSurface(dd, &sd, &video, 0);
    if (!hr)
        hr = IDirectDrawSurface_QueryInterface(system, &IID_IDirect3DTexture2, (void **)&from);
    if (!hr)
        hr = IDirectDrawSurface_QueryInterface(video, &IID_IDirect3DTexture2, (void **)&to);
    if (!hr)
        hr = IDirect3DTexture2_Load(to, from);
    if (!hr)
        hr = IDirect3DTexture2_GetHandle(to, dev, &texture);
    if (!hr) {
        DDCOLORKEY key = { 0, 0 };
        IDirectDrawSurface_SetColorKey(video, DDCKEY_SRCBLT, &key);
        card_texture = video;
    }
    put("texture %08lX\r\n", hr);
}

/* The same registers for each kind of draw, on a device of Direct3D 5, 6
   or 7. */
static IDirect3DDevice3 *dev3;
static IDirect3DDevice7 *dev7;
static IDirectDrawSurface7 *back7;
/* Whether `back` has a depth buffer. */
static int depth;
static GUID other, *which;

/* Set while `row` reads the registers and prints nothing. */
static int quiet;

static void row(const char *what)
{
    DDSURFACEDESC2 sd;
    HRESULT hr;
    const WORD *p;
    int i;
    char text[80];
    memset(&sd, 0, sizeof sd);
    sd.dwSize = back7 ? sizeof sd : sizeof(DDSURFACEDESC);
    if (back7)
        hr = IDirectDrawSurface7_Lock(back7, 0, &sd, DDLOCK_WAIT | DDLOCK_READONLY, 0);
    else
        hr = IDirectDrawSurface_Lock(back, 0, (DDSURFACEDESC *)&sd, DDLOCK_WAIT | DDLOCK_READONLY, 0);
    if (hr) {
        put("%s: Lock %08lX\r\n", what, hr);
        return;
    }
    if (regs)
        ring0();
    text[0] = 0;
    for (i = 0; i < 8; i++) {
        p = (const WORD *)((const BYTE *)sd.lpSurface + (16 + i / 4) * sd.lPitch);
        wsprintfA(text + 5 * i, " %04X", p[16 + (i & 3)]);
    }
    if (!quiet)
        put("%-34s fbzMode %08lX alphaMode %08lX fbzColorPath %08lX pixels%s\r\n", what,
            values[3], values[2], values[0], text);
    if (back7)
        IDirectDrawSurface7_Unlock(back7, 0);
    else
        IDirectDrawSurface_Unlock(back, 0);
}

static void any(D3DRENDERSTATETYPE s, DWORD v)
{
    if (dev7)
        IDirect3DDevice7_SetRenderState(dev7, s, v);
    else if (dev3)
        IDirect3DDevice3_SetRenderState(dev3, s, v);
    else
        IDirect3DDevice2_SetRenderState(dev, s, v);
}

static void kinds(int version, void *tex)
{
    static const struct {
        const char *name;
        DWORD blend, src, dest, test, key, textured;
    } k[] = {
        { "opaque", 0, 2, 1, 0, 0, 0 },
        { "opaque, texture", 0, 2, 1, 0, 0, 1 },
        { "SRCALPHA INVSRCALPHA", 1, 5, 6, 0, 0, 0 },
        { "SRCALPHA INVSRCALPHA, texture", 1, 5, 6, 0, 0, 1 },
        { "SRCALPHA ONE, texture", 1, 5, 2, 0, 0, 1 },
        { "ONE ONE", 1, 2, 2, 0, 0, 0 },
        { "ONE ONE, texture", 1, 2, 2, 0, 0, 1 },
        { "ZERO SRCCOLOR", 1, 1, 3, 0, 0, 0 },
        { "alpha test, texture", 0, 2, 1, 1, 0, 1 },
        { "alpha test and blend, texture", 1, 5, 6, 1, 0, 1 },
        { "color key, texture", 0, 2, 1, 0, 1, 1 },
        { "color key and blend, texture", 1, 5, 6, 0, 1, 1 },
    };
    static D3DTLVERTEX v[4];
    char line[96];
    int i, j, dither;
    HRESULT hr;
    put("Direct3D %d\r\n", version);
    for (i = 0; i < 4; i++) {
        memset(&v[i], 0, sizeof v[i]);
        v[i].sx = i & 1 ? 64.0f : 0.0f;
        v[i].sy = i & 2 ? 64.0f : 0.0f;
        v[i].sz = 0.5f;
        v[i].rhw = 1.0f;
        v[i].color = 0x558A8A8A;
        v[i].specular = 0xFF000000;
        v[i].tu = i & 1 ? 1.0f : 0.0f;
        v[i].tv = i & 2 ? 1.0f : 0.0f;
    }
    any(D3DRENDERSTATE_ZENABLE, 0);
    any(D3DRENDERSTATE_CULLMODE, D3DCULL_NONE);
    if (version != 5) {
        /* The texture alone where there is one, the vertices' color
           where there isn't. */
        for (i = 0; i < 2; i++)
            if (dev7) {
                IDirect3DDevice7_SetTextureStageState(dev7, 0, D3DTSS_COLOROP + 3 * i, D3DTOP_MODULATE);
                IDirect3DDevice7_SetTextureStageState(dev7, 0, D3DTSS_COLORARG1 + 3 * i, D3DTA_TEXTURE);
            } else {
                IDirect3DDevice3_SetTextureStageState(dev3, 0, D3DTSS_COLOROP + 3 * i, D3DTOP_MODULATE);
                IDirect3DDevice3_SetTextureStageState(dev3, 0, D3DTSS_COLORARG1 + 3 * i, D3DTA_TEXTURE);
            }
    }
    for (dither = 1; dither >= 0; dither--)
        for (j = 0; j < sizeof k / sizeof *k; j++) {
            if (k[j].textured && !tex)
                continue;
            any(D3DRENDERSTATE_DITHERENABLE, dither);
            any(D3DRENDERSTATE_ALPHABLENDENABLE, k[j].blend);
            any(D3DRENDERSTATE_SRCBLEND, k[j].src);
            any(D3DRENDERSTATE_DESTBLEND, k[j].dest);
            any(D3DRENDERSTATE_ALPHATESTENABLE, k[j].test);
            any(D3DRENDERSTATE_ALPHAREF, 8);
            any(D3DRENDERSTATE_ALPHAFUNC, D3DCMP_GREATEREQUAL);
            any(D3DRENDERSTATE_COLORKEYENABLE, k[j].key);
            hr = 0;
            if (dev7) {
                IDirect3DDevice7_SetTexture(dev7, 0, k[j].textured ? tex : 0);
                IDirect3DDevice7_BeginScene(dev7);
                hr = IDirect3DDevice7_DrawPrimitive(dev7, D3DPT_TRIANGLESTRIP, D3DFVF_TLVERTEX, v, 4, D3DDP_WAIT);
                IDirect3DDevice7_EndScene(dev7);
            } else if (dev3) {
                IDirect3DDevice3_SetTexture(dev3, 0, k[j].textured ? tex : 0);
                IDirect3DDevice3_BeginScene(dev3);
                hr = IDirect3DDevice3_DrawPrimitive(dev3, D3DPT_TRIANGLESTRIP, D3DFVF_TLVERTEX, v, 4, D3DDP_WAIT);
                IDirect3DDevice3_EndScene(dev3);
            } else {
                any(D3DRENDERSTATE_TEXTUREHANDLE, k[j].textured ? texture : 0);
                any(D3DRENDERSTATE_TEXTUREMAPBLEND, D3DTBLEND_MODULATE);
                IDirect3DDevice2_BeginScene(dev);
                hr = IDirect3DDevice2_DrawPrimitive(dev, D3DPT_TRIANGLESTRIP, D3DVT_TLVERTEX, v, 4, D3DDP_WAIT);
                IDirect3DDevice2_EndScene(dev);
            }
            if (hr)
                put("draw %08lX\r\n", hr);
            wsprintfA(line, "dither %d %s", dither, k[j].name);
            row(line);
        }
}

/* One draw of `count` vertices as `type`, and its registers. */
static HRESULT draw(D3DPRIMITIVETYPE type, D3DTLVERTEX *v, int count)
{
    HRESULT hr;
    if (dev7) {
        IDirect3DDevice7_BeginScene(dev7);
        hr = IDirect3DDevice7_DrawPrimitive(dev7, type, D3DFVF_TLVERTEX, v, count, D3DDP_WAIT);
        IDirect3DDevice7_EndScene(dev7);
    } else if (dev3) {
        IDirect3DDevice3_BeginScene(dev3);
        hr = IDirect3DDevice3_DrawPrimitive(dev3, type, D3DFVF_TLVERTEX, v, count, D3DDP_WAIT);
        IDirect3DDevice3_EndScene(dev3);
    } else {
        IDirect3DDevice2_BeginScene(dev);
        hr = IDirect3DDevice2_DrawPrimitive(dev, type, D3DVT_TLVERTEX, v, count, D3DDP_WAIT);
        IDirect3DDevice2_EndScene(dev);
    }
    return hr;
}

static void use_texture(void *tex)
{
    if (dev7)
        IDirect3DDevice7_SetTexture(dev7, 0, tex);
    else if (dev3)
        IDirect3DDevice3_SetTexture(dev3, 0, tex);
    else
        any(D3DRENDERSTATE_TEXTUREHANDLE, tex ? texture : 0);
}

/* Fog, specular, depth, a second texture stage, lines and points, and
   every pair of blend factors. `depth` says whether there is a depth
   buffer. */
static void more_kinds(void *tex, int depth)
{
    static D3DTLVERTEX v[4];
    char line[96];
    DWORD seen[8], times[8];
    int i, j, n, dither, count = 0;
    HRESULT hr;
    for (i = 0; i < 4; i++) {
        memset(&v[i], 0, sizeof v[i]);
        v[i].sx = i & 1 ? 64.0f : 0.0f;
        v[i].sy = i & 2 ? 64.0f : 0.0f;
        v[i].sz = 0.5f;
        v[i].rhw = 1.0f;
        v[i].color = 0x558A8A8A;
        v[i].specular = 0x80303030;
        v[i].tu = i & 1 ? 1.0f : 0.0f;
        v[i].tv = i & 2 ? 1.0f : 0.0f;
    }
    any(D3DRENDERSTATE_ALPHATESTENABLE, 0);
    any(D3DRENDERSTATE_COLORKEYENABLE, 0);
    any(D3DRENDERSTATE_FOGCOLOR, 0x00808080);
    for (dither = 1; dither >= 0; dither--) {
        any(D3DRENDERSTATE_DITHERENABLE, dither);
        for (j = 0; j < 2; j++) {
            static const char *const blends[] = { "", " and blend" };
            any(D3DRENDERSTATE_ALPHABLENDENABLE, j);
            any(D3DRENDERSTATE_SRCBLEND, j ? 5 : 2);
            any(D3DRENDERSTATE_DESTBLEND, j ? 6 : 1);
            for (i = 0; i < 9; i++) {
                static const char *const names[] = { "fog", "fog, texture", "specular",
                    "specular, texture", "Z", "W", "two textures", "lines", "points" };
                int textured = i == 1 || i == 3 || i == 6;
                if ((i == 4 || i == 5) && !depth)
                    continue;
                if (i == 6 && !dev3 && !dev7)
                    continue;
                if (textured && !tex)
                    continue;
                any(D3DRENDERSTATE_FOGENABLE, i < 2);
                any(D3DRENDERSTATE_SPECULARENABLE, i == 2 || i == 3);
                any(D3DRENDERSTATE_ZENABLE, i == 4 ? 1 : i == 5 ? 2 : 0);
                any(D3DRENDERSTATE_ZFUNC, D3DCMP_ALWAYS);
                use_texture(textured ? tex : 0);
                if (dev7) {
                    IDirect3DDevice7_SetTexture(dev7, 1, i == 6 ? tex : 0);
                    IDirect3DDevice7_SetTextureStageState(dev7, 1, D3DTSS_COLOROP,
                        i == 6 ? D3DTOP_MODULATE : D3DTOP_DISABLE);
                    IDirect3DDevice7_SetTextureStageState(dev7, 1, D3DTSS_COLORARG1, D3DTA_TEXTURE);
                } else if (dev3) {
                    IDirect3DDevice3_SetTexture(dev3, 1, i == 6 ? tex : 0);
                    IDirect3DDevice3_SetTextureStageState(dev3, 1, D3DTSS_COLOROP,
                        i == 6 ? D3DTOP_MODULATE : D3DTOP_DISABLE);
                    IDirect3DDevice3_SetTextureStageState(dev3, 1, D3DTSS_COLORARG1, D3DTA_TEXTURE);
                }
                hr = draw(i == 7 ? D3DPT_LINELIST : i == 8 ? D3DPT_POINTLIST : D3DPT_TRIANGLESTRIP, v, 4);
                if (hr)
                    put("draw %08lX\r\n", hr);
                wsprintfA(line, "dither %d %s%s", dither, names[i], blends[j]);
                row(line);
                put("    fogMode %08lX\r\n", values[1]);
            }
        }
        any(D3DRENDERSTATE_FOGENABLE, 0);
        any(D3DRENDERSTATE_SPECULARENABLE, 0);
        any(D3DRENDERSTATE_ZENABLE, 0);
        any(D3DRENDERSTATE_ALPHABLENDENABLE, 1);
        for (n = 0; n < (tex ? 2 : 1); n++) {
            use_texture(n ? tex : 0);
            count = 0;
            for (i = 1; i <= 11; i++)
                for (j = 1; j <= 10; j++) {
                    any(D3DRENDERSTATE_SRCBLEND, i);
                    any(D3DRENDERSTATE_DESTBLEND, j);
                    if (draw(D3DPT_TRIANGLESTRIP, v, 4))
                        continue;
                    quiet = 1;
                    row("");
                    quiet = 0;
                    for (hr = 0; hr < count && seen[hr] != values[3]; hr++)
                        ;
                    if (hr == count) {
                        if (count == 8)
                            continue;
                        seen[count] = values[3];
                        times[count++] = 0;
                    }
                    times[hr]++;
                }
            for (i = 0; i < count; i++)
                put("dither %d every pair of factors%s: fbzMode %08lX in %u\r\n", dither,
                    n ? ", texture" : "", seen[i], times[i]);
        }
    }
    any(D3DRENDERSTATE_ALPHABLENDENABLE, 0);
}

static void clear7(int dither)
{
    any(D3DRENDERSTATE_DITHERENABLE, dither);
    IDirect3DDevice7_Clear(dev7, 0, 0, D3DCLEAR_TARGET, 0xFF8A8A8A, 1.0f, 0);
    row(dither ? "dither 1 Clear FF8A8A8A" : "dither 0 Clear FF8A8A8A");
}

static void more6(IDirect3D3 *d3d3)
{
    IDirectDrawSurface4 *b4 = 0;
    IDirect3DTexture2 *t2 = 0;
    IDirect3DViewport3 *view = 0;
    D3DVIEWPORT2 vp;
    D3DRECT all = { 0, 0, 640, 480 };
    HRESULT hr;
    int i;
    hr = IDirectDrawSurface_QueryInterface(back, &IID_IDirectDrawSurface4, (void **)&b4);
    if (!hr)
        hr = IDirect3D3_CreateDevice(d3d3, &IID_IDirect3DHALDevice, b4, &dev3, 0);
    if (!hr)
        hr = IDirect3D3_CreateViewport(d3d3, &view, 0);
    put("Direct3D 6 device %08lX\r\n", hr);
    if (hr)
        return;
    memset(&vp, 0, sizeof vp);
    vp.dwSize = sizeof vp;
    vp.dwWidth = 640;
    vp.dwHeight = 480;
    vp.dvClipX = -1.0f;
    vp.dvClipY = 1.0f;
    vp.dvClipWidth = 2.0f;
    vp.dvClipHeight = 2.0f;
    vp.dvMaxZ = 1.0f;
    IDirect3DDevice3_AddViewport(dev3, view);
    IDirect3DViewport3_SetViewport2(view, &vp);
    IDirect3DDevice3_SetCurrentViewport(dev3, view);
    if (card_texture)
        IDirectDrawSurface_QueryInterface(card_texture, &IID_IDirect3DTexture2, (void **)&t2);
    kinds(6, t2);
    more_kinds(t2, depth);
    for (i = 1; i >= 0; i--) {
        any(D3DRENDERSTATE_DITHERENABLE, i);
        hr = IDirect3DViewport3_Clear2(view, 1, &all, D3DCLEAR_TARGET, 0xFF8A8A8A, 1.0f, 0);
        row(i ? "dither 1 Clear2 FF8A8A8A" : "dither 0 Clear2 FF8A8A8A");
    }
    IDirect3DDevice3_SetTexture(dev3, 0, 0);
    IDirect3DDevice3_DeleteViewport(dev3, view);
    IDirect3DDevice3_Release(dev3);
    dev3 = 0;
}

static void more7(HWND window)
{
    HRESULT(WINAPI * ex)(GUID *, void **, REFIID, IUnknown *);
    IDirectDraw7 *dd7 = 0;
    IDirect3D7 *i7 = 0;
    IDirectDrawSurface7 *front7 = 0, *t7 = 0, *z7 = 0;
    DDSURFACEDESC2 sd;
    DDSCAPS2 want;
    DDCOLORKEY key = { 0, 0 };
    HRESULT hr;
    int x, y;
    ex = (void *)GetProcAddress(GetModuleHandleA("DDRAW.DLL"), "DirectDrawCreateEx");
    if (!ex) {
        put("no Direct3D 7\r\n");
        return;
    }
    hr = ex(which, (void **)&dd7, &IID_IDirectDraw7, 0);
    if (!hr)
        hr = IDirectDraw7_SetCooperativeLevel(dd7, window, DDSCL_EXCLUSIVE | DDSCL_FULLSCREEN);
    if (!hr)
        hr = IDirectDraw7_SetDisplayMode(dd7, 640, 480, 16, 0, 0);
    memset(&sd, 0, sizeof sd);
    sd.dwSize = sizeof sd;
    sd.dwFlags = DDSD_CAPS | DDSD_BACKBUFFERCOUNT;
    sd.dwBackBufferCount = 1;
    sd.ddsCaps.dwCaps = DDSCAPS_PRIMARYSURFACE | DDSCAPS_FLIP | DDSCAPS_COMPLEX | DDSCAPS_3DDEVICE;
    if (!hr)
        hr = IDirectDraw7_CreateSurface(dd7, &sd, &front7, 0);
    memset(&want, 0, sizeof want);
    want.dwCaps = DDSCAPS_BACKBUFFER;
    if (!hr)
        hr = IDirectDrawSurface7_GetAttachedSurface(front7, &want, &back7);
    memset(&sd, 0, sizeof sd);
    sd.dwSize = sizeof sd;
    sd.dwFlags = DDSD_CAPS | DDSD_WIDTH | DDSD_HEIGHT | DDSD_PIXELFORMAT;
    sd.dwWidth = 640;
    sd.dwHeight = 480;
    sd.ddsCaps.dwCaps = DDSCAPS_ZBUFFER | DDSCAPS_VIDEOMEMORY;
    sd.ddpfPixelFormat.dwSize = sizeof sd.ddpfPixelFormat;
    sd.ddpfPixelFormat.dwFlags = DDPF_ZBUFFER;
    sd.ddpfPixelFormat.dwZBufferBitDepth = 16;
    sd.ddpfPixelFormat.dwZBitMask = 0xFFFF;
    if (!hr && !IDirectDraw7_CreateSurface(dd7, &sd, &z7, 0))
        put("depth buffer %08lX\r\n", IDirectDrawSurface7_AddAttachedSurface(back7, z7));
    if (!hr)
        hr = IDirectDraw7_QueryInterface(dd7, &IID_IDirect3D7, (void **)&i7);
    if (!hr)
        hr = IDirect3D7_CreateDevice(i7, &IID_IDirect3DHALDevice, back7, &dev7);
    put("Direct3D 7 device %08lX\r\n", hr);
    if (hr)
        return;
    memset(&sd, 0, sizeof sd);
    sd.dwSize = sizeof sd;
    sd.dwFlags = DDSD_CAPS | DDSD_WIDTH | DDSD_HEIGHT | DDSD_PIXELFORMAT;
    sd.dwWidth = sd.dwHeight = 64;
    sd.ddpfPixelFormat.dwSize = sizeof sd.ddpfPixelFormat;
    sd.ddpfPixelFormat.dwFlags = DDPF_RGB | DDPF_ALPHAPIXELS;
    sd.ddpfPixelFormat.dwRGBBitCount = 16;
    sd.ddpfPixelFormat.dwRBitMask = 0x0F00;
    sd.ddpfPixelFormat.dwGBitMask = 0x00F0;
    sd.ddpfPixelFormat.dwBBitMask = 0x000F;
    sd.ddpfPixelFormat.dwRGBAlphaBitMask = 0xF000;
    sd.ddsCaps.dwCaps = DDSCAPS_TEXTURE;
    sd.ddsCaps.dwCaps2 = DDSCAPS2_TEXTUREMANAGE;
    hr = IDirectDraw7_CreateSurface(dd7, &sd, &t7, 0);
    if (!hr) {
        memset(&sd, 0, sizeof sd);
        sd.dwSize = sizeof sd;
        hr = IDirectDrawSurface7_Lock(t7, 0, &sd, DDLOCK_WAIT, 0);
        for (y = 0; y < 64 && !hr; y++)
            for (x = 0; x < 64; x++)
                ((WORD *)((BYTE *)sd.lpSurface + y * sd.lPitch))[x] = 0x5111;
        IDirectDrawSurface7_Unlock(t7, 0);
        IDirectDrawSurface7_SetColorKey(t7, DDCKEY_SRCBLT, &key);
    }
    put("texture %08lX\r\n", hr);
    any(D3DRENDERSTATE_LIGHTING, 0);
    kinds(7, hr ? 0 : t7);
    more_kinds(hr ? 0 : t7, z7 != 0);
    clear7(1);
    clear7(0);
}

static BOOL CALLBACK display(GUID *id, char *name, char *driver, void *p)
{
    put("DirectDraw device \"%s\"%s\r\n", name, id ? "" : ", the first display");
    if (id) {
        other = *id;
        which = &other;
    }
    return TRUE;
}

/* The driver's "Alpha Blending" setting in the registry: 1 Automatic, 2
   Sharper, 3 Smoother. */
static void setting(void)
{
    char path[96], text[64];
    DWORD n;
    HKEY key;
    int i;
    for (i = 0; i < 10; i++) {
        wsprintfA(path, "System\\CurrentControlSet\\Services\\Class\\Display\\%04d\\D3D", i);
        if (RegOpenKeyExA(HKEY_LOCAL_MACHINE, path, 0, KEY_READ, &key))
            continue;
        memset(text, 0, sizeof text);
        n = sizeof text - 1;
        if (!RegQueryValueExA(key, "SSTH3_ALPHADITHERMODE", 0, 0, (BYTE *)text, &n))
            put("SSTH3_ALPHADITHERMODE \"%s\"\r\n", text);
        RegCloseKey(key);
    }
}

void start(void)
{
    static const DWORD greys[5] = { 0xFF040404, 0xFF111111, 0xFF848484, 0xFF8A8A8A, 0xFFFBFBFB };
    static const int counts[4] = { 1, 5, 20, 40 };
    WNDCLASSA wc;
    HWND window;
    DDSURFACEDESC sd;
    DDSCAPS want;
    D3DDEVICEDESC hw, sw;
    IDirect3D2 *d3d = 0;
    IDirect3DViewport2 *view = 0;
    D3DVIEWPORT2 vp;
    HRESULT hr;
    HRESULT(WINAPI * create)(GUID *, IDirectDraw **, IUnknown *);
    HRESULT(WINAPI * list)(LPDDENUMCALLBACKA, void *);
    IDirectDrawSurface *z = 0;
    int i;

    file = CreateFileA("C:\\PRB\\D3DDITH.TXT", GENERIC_WRITE, FILE_SHARE_READ, 0, CREATE_ALWAYS, 0, 0);
    setting();
    memset(&wc, 0, sizeof wc);
    wc.lpfnWndProc = DefWindowProcA;
    wc.hInstance = GetModuleHandleA(0);
    wc.lpszClassName = "D3DDITH";
    RegisterClassA(&wc);
    window = CreateWindowExA(WS_EX_TOPMOST, "D3DDITH", "D3DDITH", WS_POPUP | WS_VISIBLE, 0, 0, 640, 480, 0, 0,
        wc.hInstance, 0);
    SetForegroundWindow(window);
    create = (void *)GetProcAddress(LoadLibraryA("DDRAW.DLL"), "DirectDrawCreate");
    list = (void *)GetProcAddress(GetModuleHandleA("DDRAW.DLL"), "DirectDrawEnumerateA");
    list(display, 0);
    hr = create(which, &dd, 0);
    if (!hr)
        hr = IDirectDraw_SetCooperativeLevel(dd, window, DDSCL_EXCLUSIVE | DDSCL_FULLSCREEN);
    if (!hr)
        hr = IDirectDraw_SetDisplayMode(dd, 640, 480, 16);
    memset(&sd, 0, sizeof sd);
    sd.dwSize = sizeof sd;
    sd.dwFlags = DDSD_CAPS | DDSD_BACKBUFFERCOUNT;
    sd.dwBackBufferCount = 1;
    sd.ddsCaps.dwCaps = DDSCAPS_PRIMARYSURFACE | DDSCAPS_FLIP | DDSCAPS_COMPLEX | DDSCAPS_3DDEVICE;
    if (!hr)
        hr = IDirectDraw_CreateSurface(dd, &sd, &front, 0);
    want.dwCaps = DDSCAPS_BACKBUFFER;
    if (!hr)
        hr = IDirectDrawSurface_GetAttachedSurface(front, &want, &back);
    memset(&sd, 0, sizeof sd);
    sd.dwSize = sizeof sd;
    sd.dwFlags = DDSD_CAPS | DDSD_WIDTH | DDSD_HEIGHT | DDSD_ZBUFFERBITDEPTH;
    sd.dwWidth = 640;
    sd.dwHeight = 480;
    sd.dwZBufferBitDepth = 16;
    sd.ddsCaps.dwCaps = DDSCAPS_ZBUFFER | DDSCAPS_VIDEOMEMORY;
    if (!hr && !IDirectDraw_CreateSurface(dd, &sd, &z, 0))
        depth = !IDirectDrawSurface_AddAttachedSurface(back, z);
    if (!hr)
        hr = IDirectDraw_QueryInterface(dd, &IID_IDirect3D2, (void **)&d3d);
    if (!hr)
        hr = IDirect3D2_CreateDevice(d3d, &IID_IDirect3DHALDevice, back, &dev);
    if (!hr)
        hr = IDirect3D2_CreateViewport(d3d, &view, 0);
    put("device %08lX\r\n", hr);
    if (hr)
        goto done;
    IDirect3DDevice2_AddViewport(dev, view);
    memset(&vp, 0, sizeof vp);
    vp.dwSize = sizeof vp;
    vp.dwWidth = 640;
    vp.dwHeight = 480;
    vp.dvClipX = -1.0f;
    vp.dvClipY = 1.0f;
    vp.dvClipWidth = 2.0f;
    vp.dvClipHeight = 2.0f;
    vp.dvMaxZ = 1.0f;
    IDirect3DViewport2_SetViewport2(view, &vp);
    IDirect3DDevice2_SetCurrentViewport(dev, view);
    find_registers();

    memset(&hw, 0, sizeof hw);
    memset(&sw, 0, sizeof sw);
    hw.dwSize = sw.dwSize = sizeof hw;
    IDirect3DDevice2_GetCaps(dev, &hw, &sw);
    put("triangle caps: misc %08lX raster %08lX z %08lX src %08lX dest %08lX alpha %08lX shade %08lX"
        " texture %08lX filter %08lX blend %08lX address %08lX\r\n",
        hw.dpcTriCaps.dwMiscCaps, hw.dpcTriCaps.dwRasterCaps, hw.dpcTriCaps.dwZCmpCaps,
        hw.dpcTriCaps.dwSrcBlendCaps, hw.dpcTriCaps.dwDestBlendCaps, hw.dpcTriCaps.dwAlphaCmpCaps,
        hw.dpcTriCaps.dwShadeCaps, hw.dpcTriCaps.dwTextureCaps, hw.dpcTriCaps.dwTextureFilterCaps,
        hw.dpcTriCaps.dwTextureBlendCaps, hw.dpcTriCaps.dwTextureAddressCaps);
    IDirect3DDevice2_EnumTextureFormats(dev, format, 0);
    {
        DWORD v = 99;
        hr = IDirect3DDevice2_GetRenderState(dev, D3DRENDERSTATE_DITHERENABLE, &v);
        put("DITHERENABLE of a new device: %08lX %u\r\n", hr, v);
    }
    set(D3DRENDERSTATE_ZENABLE, 0);
    set(D3DRENDERSTATE_ZWRITEENABLE, 0);
    set(D3DRENDERSTATE_CULLMODE, D3DCULL_NONE);
    set(D3DRENDERSTATE_SHADEMODE, D3DSHADE_GOURAUD);
    set(D3DRENDERSTATE_TEXTUREMAG, D3DFILTER_LINEAR);
    set(D3DRENDERSTATE_TEXTUREMIN, D3DFILTER_LINEAR);
    make_texture();

    for (i = 0; i < 5; i++)
        layers("opaque", 0, greys[i], 1, 1, 0, D3DBLEND_ONE, D3DBLEND_ZERO, 0);
    layers("opaque", 0, 0xFF8A8A8A, 1, 0, 0, D3DBLEND_ONE, D3DBLEND_ZERO, 0);
    for (i = 0; i < 4; i++)
        layers("added", 0x8D1A, 0x55111111, counts[i], 1, 1, D3DBLEND_SRCALPHA, D3DBLEND_ONE, 0);
    layers("added", 0x8D1A, 0x55111111, 20, 0, 1, D3DBLEND_SRCALPHA, D3DBLEND_ONE, 0);
    for (i = 0; i < 4; i++)
        layers("nothing added", 0x8D1A, 0x55000000, counts[i], 1, 1, D3DBLEND_SRCALPHA, D3DBLEND_ONE, 0);
    for (i = 0; i < 4; i++)
        layers("mixed", 0x8D1A, 0x11111111, counts[i], 1, 1, D3DBLEND_SRCALPHA, D3DBLEND_INVSRCALPHA, 0);
    layers("mixed", 0x8D1A, 0x11111111, 20, 0, 1, D3DBLEND_SRCALPHA, D3DBLEND_INVSRCALPHA, 0);
    if (texture)
        for (i = 0; i < 4; i++)
            layers("added", 0x8D1A, 0xFFFFFFFF, counts[i], 1, 1, D3DBLEND_SRCALPHA, D3DBLEND_ONE, texture);

    kinds(5, (void *)texture);
    more_kinds((void *)texture, depth);
    {
        DDBLTFX fx;
        IDirectDraw4 *dd4 = 0;
        IDirect3D3 *d3d3 = 0;
        memset(&fx, 0, sizeof fx);
        fx.dwSize = sizeof fx;
        fx.dwFillColor = 0x8C51;
        IDirectDrawSurface_Blt(back, 0, 0, 0, DDBLT_COLORFILL | DDBLT_WAIT, &fx);
        row("Blt COLORFILL 8C51");
        IDirect3DDevice2_Release(dev);
        dev = 0;
        if (!IDirectDraw_QueryInterface(dd, &IID_IDirectDraw4, (void **)&dd4)
            && !IDirectDraw4_QueryInterface(dd4, &IID_IDirect3D3, (void **)&d3d3))
            more6(d3d3);
        else
            put("no Direct3D 6\r\n");
        IDirectDrawSurface_Release(front);
        IDirectDraw_RestoreDisplayMode(dd);
        IDirectDraw_SetCooperativeLevel(dd, window, DDSCL_NORMAL);
        dd = 0;
        more7(window);
    }
done:
    if (dd)
        IDirectDraw_RestoreDisplayMode(dd);
    put("done\r\n");
    CloseHandle(file);
    ExitProcess(0);
}
