/* What colour Direct3D 9 gives a texel of a D3DFMT_A8 texture.
 *
 * A HAL device draws a quad of pre-transformed vertices with a 4x4 A8
 * texture whose texels are all 0x80, into a render target cleared to
 * grey (0x808080), in three ways:
 *
 *   select: COLOROP and ALPHAOP SELECTARG1 TEXTURE, no blending; the
 *           pixel is the texel's colour.
 *   blend:  the same with SRCALPHA, INVSRCALPHA blending: the texel's
 *           colour over the grey by its alpha, what The Sims 2's
 *           shadows under trees and houses do.
 *   alpha:  COLOROP SELECTARG2 with COLORARG2 left at CURRENT (the
 *           white diffuse colour), ALPHAOP SELECTARG1 TEXTURE,
 *           blending: shows the alpha alone.
 *
 * It prints the device's name and each pixel at the quad's centre.
 * Build with MSVC: cl /nologo /O1 a8.c d3d9.lib user32.lib
 */
#include <stdio.h>
#include <string.h>
#include <windows.h>
#include <d3d9.h>

struct vertex {
    float x, y, z, rhw;
    D3DCOLOR diffuse;
    float u, v;
};

#define FVF (D3DFVF_XYZRHW | D3DFVF_DIFFUSE | D3DFVF_TEX1)

static IDirect3DDevice9 *dev;
static IDirect3DSurface9 *target, *readback;

static DWORD draw(const char *name, DWORD colourop, BOOL blend)
{
    static const struct vertex quad[4] = {
        {0, 0, 0.5f, 1, 0xFFFFFFFF, 0, 0},
        {64, 0, 0.5f, 1, 0xFFFFFFFF, 1, 0},
        {0, 64, 0.5f, 1, 0xFFFFFFFF, 0, 1},
        {64, 64, 0.5f, 1, 0xFFFFFFFF, 1, 1},
    };
    D3DLOCKED_RECT lr;
    DWORD pixel;
    HRESULT hr;

    IDirect3DDevice9_Clear(dev, 0, NULL, D3DCLEAR_TARGET, 0xFF808080, 1.0f, 0);
    IDirect3DDevice9_SetTextureStageState(dev, 0, D3DTSS_COLOROP, colourop);
    IDirect3DDevice9_SetTextureStageState(dev, 0, D3DTSS_COLORARG1,
                                          colourop == D3DTOP_SELECTARG1 ? D3DTA_TEXTURE : 0);
    IDirect3DDevice9_SetTextureStageState(dev, 0, D3DTSS_ALPHAOP, D3DTOP_SELECTARG1);
    IDirect3DDevice9_SetTextureStageState(dev, 0, D3DTSS_ALPHAARG1, D3DTA_TEXTURE);
    IDirect3DDevice9_SetRenderState(dev, D3DRS_ALPHABLENDENABLE, blend);
    IDirect3DDevice9_SetRenderState(dev, D3DRS_SRCBLEND, D3DBLEND_SRCALPHA);
    IDirect3DDevice9_SetRenderState(dev, D3DRS_DESTBLEND, D3DBLEND_INVSRCALPHA);
    IDirect3DDevice9_BeginScene(dev);
    hr = IDirect3DDevice9_DrawPrimitiveUP(dev, D3DPT_TRIANGLESTRIP, 2, quad, sizeof(quad[0]));
    IDirect3DDevice9_EndScene(dev);
    IDirect3DDevice9_GetRenderTargetData(dev, target, readback);
    IDirect3DSurface9_LockRect(readback, &lr, NULL, D3DLOCK_READONLY);
    pixel = ((DWORD *)((BYTE *)lr.pBits + 32 * lr.Pitch))[32];
    IDirect3DSurface9_UnlockRect(readback);
    printf("%-6s draw %08lX pixel %08lX\n", name, (unsigned long)hr,
           (unsigned long)(pixel & 0xFFFFFF));
    return pixel;
}

int main(void)
{
    IDirect3D9 *d3d;
    D3DPRESENT_PARAMETERS pp = {0};
    D3DADAPTER_IDENTIFIER9 id;
    IDirect3DTexture9 *tex;
    D3DLOCKED_RECT lr;
    HWND wnd;
    HRESULT hr;
    int y;

    wnd = CreateWindowA("STATIC", "a8", WS_POPUP, 0, 0, 64, 64, NULL, NULL, NULL, NULL);
    d3d = Direct3DCreate9(D3D_SDK_VERSION);
    if (!d3d) {
        printf("no Direct3D 9\n");
        return 1;
    }
    IDirect3D9_GetAdapterIdentifier(d3d, D3DADAPTER_DEFAULT, 0, &id);
    printf("adapter %s\n", id.Description);
    hr = IDirect3D9_CheckDeviceFormat(d3d, D3DADAPTER_DEFAULT, D3DDEVTYPE_HAL, D3DFMT_X8R8G8B8,
                                      0, D3DRTYPE_TEXTURE, D3DFMT_A8);
    printf("A8 texture format %08lX\n", (unsigned long)hr);
    pp.Windowed = TRUE;
    pp.SwapEffect = D3DSWAPEFFECT_DISCARD;
    pp.BackBufferWidth = 64;
    pp.BackBufferHeight = 64;
    pp.BackBufferFormat = D3DFMT_X8R8G8B8;
    pp.hDeviceWindow = wnd;
    hr = IDirect3D9_CreateDevice(d3d, D3DADAPTER_DEFAULT, D3DDEVTYPE_HAL, wnd,
                                 D3DCREATE_HARDWARE_VERTEXPROCESSING, &pp, &dev);
    if (FAILED(hr)) {
        printf("CreateDevice %08lX\n", (unsigned long)hr);
        return 1;
    }
    IDirect3DDevice9_GetRenderTarget(dev, 0, &target);
    IDirect3DDevice9_CreateOffscreenPlainSurface(dev, 64, 64, D3DFMT_X8R8G8B8, D3DPOOL_SYSTEMMEM,
                                                 &readback, NULL);
    hr = IDirect3DDevice9_CreateTexture(dev, 4, 4, 1, 0, D3DFMT_A8, D3DPOOL_MANAGED, &tex, NULL);
    if (FAILED(hr)) {
        printf("CreateTexture %08lX\n", (unsigned long)hr);
        return 1;
    }
    IDirect3DTexture9_LockRect(tex, 0, &lr, NULL, 0);
    for (y = 0; y < 4; y++)
        memset((BYTE *)lr.pBits + y * lr.Pitch, 0x80, 4);
    IDirect3DTexture9_UnlockRect(tex, 0);
    IDirect3DDevice9_SetTexture(dev, 0, (IDirect3DBaseTexture9 *)tex);
    IDirect3DDevice9_SetFVF(dev, FVF);
    IDirect3DDevice9_SetRenderState(dev, D3DRS_LIGHTING, FALSE);
    IDirect3DDevice9_SetRenderState(dev, D3DRS_ZENABLE, FALSE);
    IDirect3DDevice9_SetRenderState(dev, D3DRS_CULLMODE, D3DCULL_NONE);
    draw("select", D3DTOP_SELECTARG1, FALSE);
    draw("blend", D3DTOP_SELECTARG1, TRUE);
    draw("alpha", D3DTOP_SELECTARG2, TRUE);
    return 0;
}
