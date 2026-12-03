/* d3dprobe: which devices Direct3D lists through IDirect3D, IDirect3D2,
 * IDirect3D3 and IDirect3D7, and whether IDirect3D3 takes the Ramp
 * device's GUID (#2862). Writes C:\D3DPROBE.TXT. */
#define INITGUID
#include <windows.h>
#include <stdio.h>
#include <ddraw.h>
#include <d3d.h>

static FILE *out;
static int count;

static void guid_text(const GUID *g, char *s)
{
    sprintf(s, "%08lX-%04X-%04X-%02X%02X-%02X%02X%02X%02X%02X%02X",
            g->Data1, g->Data2, g->Data3, g->Data4[0], g->Data4[1],
            g->Data4[2], g->Data4[3], g->Data4[4], g->Data4[5],
            g->Data4[6], g->Data4[7]);
}

static HRESULT WINAPI enum_cb(GUID *g, LPSTR desc, LPSTR name,
                              LPD3DDEVICEDESC hw, LPD3DDEVICEDESC sw,
                              void *ctx)
{
    char s[64];
    guid_text(g, s);
    fprintf(out, "  %d %s \"%s\" \"%s\" hw.color=%lx sw.color=%lx\n",
            count++, s, name, desc, hw->dcmColorModel, sw->dcmColorModel);
    return D3DENUMRET_OK;
}

static HRESULT WINAPI enum7_cb(LPSTR desc, LPSTR name, LPD3DDEVICEDESC7 d,
                               void *ctx)
{
    char s[64];
    guid_text(&d->deviceGUID, s);
    fprintf(out, "  %d %s \"%s\" \"%s\"\n", count++, s, name, desc);
    return D3DENUMRET_OK;
}

static HRESULT WINAPI zcb(LPDDPIXELFORMAT f, void *ctx)
{
    fprintf(out, "  z format flags=%lx bits=%lu\n", f->dwFlags,
            f->dwZBufferBitDepth);
    (*(int *)ctx)++;
    return D3DENUMRET_OK;
}

static void find(const char *what, HRESULT (WINAPI *fn)(void *, LPD3DFINDDEVICESEARCH, LPD3DFINDDEVICERESULT), void *d3d, DWORD flags, BOOL hw, DWORD model)
{
    D3DFINDDEVICESEARCH q;
    D3DFINDDEVICERESULT r;
    char s[64];
    HRESULT hr;
    memset(&q, 0, sizeof q);
    memset(&r, 0, sizeof r);
    q.dwSize = sizeof q;
    q.dwFlags = flags;
    q.bHardware = hw;
    q.dcmColorModel = model;
    r.dwSize = sizeof r;
    hr = fn(d3d, &q, &r);
    guid_text(&r.guid, s);
    fprintf(out, "  FindDevice %s: hr=%08lx guid=%s\n", what, hr,
            hr == 0 ? s : "-");
}

int main(void)
{
    LPDIRECTDRAW dd = NULL;
    LPDIRECTDRAW4 dd4 = NULL;
    LPDIRECT3D d1 = NULL;
    LPDIRECT3D2 d2 = NULL;
    LPDIRECT3D3 d3 = NULL;
    LPDIRECT3D7 d7 = NULL;
    LPDIRECTDRAW7 dd7 = NULL;
    HRESULT hr;
    int n;

    out = fopen("C:\\D3DPROBE.TXT", "w");
    if (!out)
        return 1;
    hr = DirectDrawCreate(NULL, &dd, NULL);
    fprintf(out, "DirectDrawCreate %08lx\n", hr);
    if (hr)
        goto end;
    IDirectDraw_SetCooperativeLevel(dd, NULL, DDSCL_NORMAL);

    hr = IDirectDraw_QueryInterface(dd, &IID_IDirect3D, (void **)&d1);
    fprintf(out, "IDirect3D %08lx\n", hr);
    if (!hr) {
        count = 0;
        hr = IDirect3D_EnumDevices(d1, enum_cb, NULL);
        fprintf(out, " EnumDevices %08lx\n", hr);
        find("none", (void *)d1->lpVtbl->FindDevice, d1, 0, 0, 0);
        find("sw", (void *)d1->lpVtbl->FindDevice, d1, D3DFDS_HARDWARE, FALSE, 0);
        find("mono", (void *)d1->lpVtbl->FindDevice, d1, D3DFDS_COLORMODEL, 0, D3DCOLOR_MONO);
    }
    hr = IDirectDraw_QueryInterface(dd, &IID_IDirect3D2, (void **)&d2);
    fprintf(out, "IDirect3D2 %08lx\n", hr);
    if (!hr) {
        count = 0;
        hr = IDirect3D2_EnumDevices(d2, enum_cb, NULL);
        fprintf(out, " EnumDevices %08lx\n", hr);
        find("none", (void *)d2->lpVtbl->FindDevice, d2, 0, 0, 0);
        find("sw", (void *)d2->lpVtbl->FindDevice, d2, D3DFDS_HARDWARE, FALSE, 0);
        find("mono", (void *)d2->lpVtbl->FindDevice, d2, D3DFDS_COLORMODEL, 0, D3DCOLOR_MONO);
    }

    hr = IDirectDraw_QueryInterface(dd, &IID_IDirectDraw4, (void **)&dd4);
    fprintf(out, "IDirectDraw4 %08lx\n", hr);
    if (!hr) {
        hr = IDirectDraw4_QueryInterface(dd4, &IID_IDirect3D3, (void **)&d3);
        fprintf(out, "IDirect3D3 %08lx\n", hr);
    }
    if (d3) {
        DDSURFACEDESC2 sd;
        LPDIRECTDRAWSURFACE4 s = NULL;
        LPDIRECT3DDEVICE3 dev = NULL;
        count = 0;
        hr = IDirect3D3_EnumDevices(d3, enum_cb, NULL);
        fprintf(out, " EnumDevices %08lx\n", hr);
        find("none", (void *)d3->lpVtbl->FindDevice, d3, 0, 0, 0);
        find("sw", (void *)d3->lpVtbl->FindDevice, d3, D3DFDS_HARDWARE, FALSE, 0);
        find("mono", (void *)d3->lpVtbl->FindDevice, d3, D3DFDS_COLORMODEL, 0, D3DCOLOR_MONO);
        n = 0;
        hr = IDirect3D3_EnumZBufferFormats(d3, &IID_IDirect3DRampDevice, zcb, &n);
        fprintf(out, " EnumZBufferFormats(Ramp) %08lx, %d formats\n", hr, n);
        n = 0;
        hr = IDirect3D3_EnumZBufferFormats(d3, &IID_IDirect3DRGBDevice, zcb, &n);
        fprintf(out, " EnumZBufferFormats(RGB) %08lx, %d formats\n", hr, n);

        memset(&sd, 0, sizeof sd);
        sd.dwSize = sizeof sd;
        sd.dwFlags = DDSD_CAPS | DDSD_WIDTH | DDSD_HEIGHT;
        sd.ddsCaps.dwCaps = DDSCAPS_OFFSCREENPLAIN | DDSCAPS_3DDEVICE | DDSCAPS_SYSTEMMEMORY;
        sd.dwWidth = 64;
        sd.dwHeight = 64;
        hr = IDirectDraw4_CreateSurface(dd4, &sd, &s, NULL);
        fprintf(out, " CreateSurface %08lx\n", hr);
        if (!hr) {
            hr = IDirect3D3_CreateDevice(d3, &IID_IDirect3DRampDevice, s, &dev, NULL);
            fprintf(out, " IDirect3D3 CreateDevice(Ramp) %08lx\n", hr);
            if (!hr)
                IDirect3DDevice3_Release(dev);
            dev = NULL;
            hr = IDirect3D3_CreateDevice(d3, &IID_IDirect3DRGBDevice, s, &dev, NULL);
            fprintf(out, " IDirect3D3 CreateDevice(RGB) %08lx\n", hr);
            if (!hr)
                IDirect3DDevice3_Release(dev);
        }
        if (d2) {
            DDSURFACEDESC sd1;
            LPDIRECTDRAWSURFACE s1 = NULL;
            LPDIRECT3DDEVICE2 dev2 = NULL;
            memset(&sd1, 0, sizeof sd1);
            sd1.dwSize = sizeof sd1;
            sd1.dwFlags = DDSD_CAPS | DDSD_WIDTH | DDSD_HEIGHT;
            sd1.ddsCaps.dwCaps = DDSCAPS_OFFSCREENPLAIN | DDSCAPS_3DDEVICE | DDSCAPS_SYSTEMMEMORY;
            sd1.dwWidth = 64;
            sd1.dwHeight = 64;
            hr = IDirectDraw_CreateSurface(dd, &sd1, &s1, NULL);
            fprintf(out, " CreateSurface (1) %08lx\n", hr);
            if (!hr) {
                hr = IDirect3D2_CreateDevice(d2, &IID_IDirect3DRampDevice, s1, &dev2);
                fprintf(out, " IDirect3D2 CreateDevice(Ramp) %08lx\n", hr);
                if (!hr)
                    IDirect3DDevice2_Release(dev2);
            }
        }
    }

    hr = DirectDrawCreateEx(NULL, (void **)&dd7, &IID_IDirectDraw7, NULL);
    fprintf(out, "DirectDrawCreateEx %08lx\n", hr);
    if (!hr) {
        hr = IDirectDraw7_QueryInterface(dd7, &IID_IDirect3D7, (void **)&d7);
        fprintf(out, "IDirect3D7 %08lx\n", hr);
        if (!hr) {
            count = 0;
            hr = IDirect3D7_EnumDevices(d7, enum7_cb, NULL);
            fprintf(out, " EnumDevices %08lx\n", hr);
        }
    }
end:
    fprintf(out, "done\n");
    fclose(out);
    return 0;
}
