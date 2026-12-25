// Optional Win10 backdrop. All calls run on the HWND thread. No CPU readback.
#define NOMINMAX
#include <windows.h>
#include <d3d11.h>
#include <dxgi1_2.h>
#include <initguid.h>
#include <d2d1_1.h>
#include <d2d1effects.h>
#include <dcomp.h>
#include <memory>
#include <wrl/client.h>
#pragma comment(lib, "dcomp.lib")
using Microsoft::WRL::ComPtr;

extern "C" int cockpit_blur_supported()
{
    using Version = LONG(WINAPI *)(OSVERSIONINFOW *);
    auto version = reinterpret_cast<Version>(GetProcAddress(GetModuleHandleW(L"ntdll.dll"), "RtlGetVersion"));
    OSVERSIONINFOEXW info{};
    info.dwOSVersionInfoSize = sizeof(info);
    return version && !version(reinterpret_cast<OSVERSIONINFOW *>(&info)) && info.wProductType == VER_NT_WORKSTATION &&
           info.dwMajorVersion == 10 && info.dwBuildNumber >= 19041 && info.dwBuildNumber < 22000;
}

namespace
{
#define CHECK(expr)                                                                                                    \
    do                                                                                                                 \
    {                                                                                                                  \
        if (FAILED(expr))                                                                                              \
            return false;                                                                                              \
    } while (0)
// Normalized client coordinates keep the two panel clips aligned across DPI changes.
thread_local D2D1_RECT_F panels[2]{};
thread_local bool panelsDirty = false;
struct Backdrop
{
    RECT bounds{}, desktop{}, clip{};
    ComPtr<ID3D11Device> dev;
    ComPtr<ID3D11DeviceContext> ctx;
    ComPtr<IDXGIOutputDuplication> dup;
    ComPtr<IDXGISwapChain1> swap;
    ComPtr<IDCompositionDevice> composition;
    ComPtr<IDCompositionTarget> layer;
    ComPtr<IDCompositionVisual> visual;
    ComPtr<ID2D1DeviceContext> dc;
    ComPtr<ID2D1Bitmap1> source;
    ComPtr<ID3D11Texture2D> crop;
    ComPtr<ID2D1Effect> blur;
    ComPtr<ID2D1Effect> panelBlur;
    bool visible = false;
    unsigned misses = 0;
    bool init(HWND hwnd, RECT rect)
    {
        bounds = rect;
        UINT w = rect.right - rect.left, h = rect.bottom - rect.top;
        auto monitor = MonitorFromRect(&rect, MONITOR_DEFAULTTONULL);
        ComPtr<IDXGIFactory2> factory;
        CHECK(CreateDXGIFactory1(IID_PPV_ARGS(&factory)));
        ComPtr<IDXGIAdapter1> gpu;
        ComPtr<IDXGIOutput1> output;
        for (UINT i = 0; !output; ++i)
        {
            CHECK(factory->EnumAdapters1(i, gpu.ReleaseAndGetAddressOf()));
            ComPtr<IDXGIOutput> o;
            for (UINT j = 0; SUCCEEDED(gpu->EnumOutputs(j, o.ReleaseAndGetAddressOf())); ++j)
            {
                DXGI_OUTPUT_DESC d{};
                CHECK(o->GetDesc(&d));
                if (d.AttachedToDesktop && d.Monitor == monitor)
                {
                    desktop = d.DesktopCoordinates;
                    if (d.Rotation != DXGI_MODE_ROTATION_IDENTITY || !IntersectRect(&clip, &desktop, &rect) ||
                        IsRectEmpty(&clip))
                        return false;
                    CHECK(o.As(&output));
                    break;
                }
            }
        }
        CHECK(D3D11CreateDevice(gpu.Get(), D3D_DRIVER_TYPE_UNKNOWN, nullptr,
                                D3D11_CREATE_DEVICE_BGRA_SUPPORT | D3D11_CREATE_DEVICE_SINGLETHREADED, nullptr, 0,
                                D3D11_SDK_VERSION, &dev, nullptr, &ctx));
        CHECK(output->DuplicateOutput(dev.Get(), &dup));
        DXGI_SWAP_CHAIN_DESC1 sd{};
        sd.Width = w;
        sd.Height = h;
        sd.Format = DXGI_FORMAT_B8G8R8A8_UNORM;
        sd.SampleDesc.Count = 1;
        sd.BufferUsage = DXGI_USAGE_RENDER_TARGET_OUTPUT;
        sd.BufferCount = 2;
        sd.SwapEffect = DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL;
        sd.AlphaMode = DXGI_ALPHA_MODE_IGNORE;
        CHECK(factory->CreateSwapChainForComposition(dev.Get(), &sd, nullptr, &swap));
        ComPtr<IDXGIDevice> dx;
        CHECK(dev.As(&dx));
        CHECK(DCompositionCreateDevice(dx.Get(), IID_PPV_ARGS(&composition)));
        // GPUI owns the topmost tree. DWM clips both trees to the window region.
        CHECK(composition->CreateTargetForHwnd(hwnd, FALSE, &layer));
        CHECK(composition->CreateVisual(&visual));
        CHECK(visual->SetContent(swap.Get()));
        CHECK(layer->SetRoot(visual.Get()));
        ComPtr<ID2D1Device> d2;
        CHECK(D2D1CreateDevice(dx.Get(), nullptr, &d2));

        CHECK(d2->CreateDeviceContext(D2D1_DEVICE_CONTEXT_OPTIONS_NONE, &dc));
        ComPtr<IDXGISurface> back;
        CHECK(swap->GetBuffer(0, IID_PPV_ARGS(&back)));
        auto props = D2D1::BitmapProperties1(D2D1_BITMAP_OPTIONS_TARGET | D2D1_BITMAP_OPTIONS_CANNOT_DRAW,
                                             D2D1::PixelFormat(sd.Format, D2D1_ALPHA_MODE_IGNORE));
        ComPtr<ID2D1Bitmap1> target;
        CHECK(dc->CreateBitmapFromDxgiSurface(back.Get(), &props, &target));
        dc->SetTarget(target.Get());
        D3D11_TEXTURE2D_DESC td{};
        td.Width = w;
        td.Height = h;
        td.MipLevels = td.ArraySize = td.SampleDesc.Count = 1;
        td.Format = sd.Format;
        td.BindFlags = D3D11_BIND_SHADER_RESOURCE;

        CHECK(dev->CreateTexture2D(&td, nullptr, &crop));
        ComPtr<IDXGISurface> surface;
        CHECK(crop.As(&surface));
        props.bitmapOptions = D2D1_BITMAP_OPTIONS_NONE;
        CHECK(dc->CreateBitmapFromDxgiSurface(surface.Get(), &props, &source));

        CHECK(dc->CreateEffect(CLSID_D2D1GaussianBlur, &blur));
        blur->SetInput(0, source.Get());
        CHECK(dc->CreateEffect(CLSID_D2D1GaussianBlur, &panelBlur));
        panelBlur->SetInput(0, source.Get());
        CHECK(panelBlur->SetValue(D2D1_GAUSSIANBLUR_PROP_STANDARD_DEVIATION, 14.f));
        CHECK(panelBlur->SetValue(D2D1_GAUSSIANBLUR_PROP_BORDER_MODE, D2D1_BORDER_MODE_HARD));
        // Match macOS NSVisualEffectView's creamy behind-window blur radius so desktop
        // icons and shapes soften into smooth ambient color fields.
        CHECK(blur->SetValue(D2D1_GAUSSIANBLUR_PROP_STANDARD_DEVIATION, 34.f));
        CHECK(blur->SetValue(D2D1_GAUSSIANBLUR_PROP_BORDER_MODE, D2D1_BORDER_MODE_HARD));

        return true;
    }
    bool renderBlur()
    {
        dc->BeginDraw();
        blur->SetInput(0, source.Get(), TRUE);
        dc->DrawImage(blur.Get());
        // Reuse the same frame. Restrict the lighter pass to the visible panel bounds.
        panelBlur->SetInput(0, source.Get(), TRUE);
        const float w = float(bounds.right - bounds.left);
        const float h = float(bounds.bottom - bounds.top);
        for (const auto &p : panels)
        {
            if (p.right <= p.left || p.bottom <= p.top)
                continue;
            D2D1_RECT_F area{p.left * w, p.top * h, p.right * w, p.bottom * h};
            D2D1_POINT_2F origin{area.left, area.top};
            dc->DrawImage(panelBlur.Get(), &origin, &area);
        }
        CHECK(dc->EndDraw());
        CHECK(swap->Present(0, DXGI_PRESENT_DO_NOT_WAIT));
        if (!visible)
        {
            CHECK(composition->Commit());
            visible = true;
        }
        panelsDirty = false;
        return true;
    }
    bool draw()
    {
        DXGI_OUTDUPL_FRAME_INFO info{};
        ComPtr<IDXGIResource> resource;
        HRESULT hr = dup->AcquireNextFrame(0, &info, &resource);
        if (hr == DXGI_ERROR_WAIT_TIMEOUT)
        {
            if (visible && panelsDirty)
                return renderBlur();
            return visible || ++misses < 30;
        }
        CHECK(hr);
        // Skip full-screen capture copy on cursor-only desktop updates; still re-render
        // blur from cached `source` if panel clip bounds changed (e.g. sidebar toggle).
        if (visible && info.LastPresentTime.QuadPart == 0 && info.TotalMetadataBufferSize == 0)
        {
            CHECK(dup->ReleaseFrame());
            return panelsDirty ? renderBlur() : true;
        }
        ComPtr<ID3D11Texture2D> frame;
        CHECK(resource.As(&frame));
        D3D11_BOX region{UINT(clip.left - desktop.left),  UINT(clip.top - desktop.top),    0,
                         UINT(clip.right - desktop.left), UINT(clip.bottom - desktop.top), 1};
        UINT dstX = UINT(clip.left - bounds.left);
        UINT dstY = UINT(clip.top - bounds.top);
        ctx->CopySubresourceRegion(crop.Get(), 0, dstX, dstY, 0, frame.Get(), 0, &region);
        CHECK(dup->ReleaseFrame());
        return renderBlur();
    }
};

thread_local std::unique_ptr<Backdrop> backdrop;
thread_local HWND active = nullptr;
thread_local RECT previous{};
thread_local bool excluded = false;
thread_local UINT_PTR timer = 0;
void clear()
{
    backdrop.reset();
    if (excluded)
    {
        SetWindowDisplayAffinity(active, WDA_NONE);
        excluded = false;
    }
}
void stop()
{
    if (timer)
        KillTimer(active, timer);
    timer = 0;
    clear();
    active = nullptr;
    previous = {};
}
void CALLBACK tick(HWND hwnd, UINT, UINT_PTR id, DWORD)
{
    if (hwnd != active || id != timer)
        return;
    RECT rect{};
    if (IsIconic(hwnd) || !IsWindowVisible(hwnd) || !GetClientRect(hwnd, &rect) || IsRectEmpty(&rect))
    {
        clear();
        return;
    }
    MapWindowPoints(hwnd, nullptr, reinterpret_cast<POINT *>(&rect), 2);
    // Wait for movement to settle before rebuilding capture resources.
    if (!EqualRect(&rect, &previous))
    {
        clear();
        previous = rect;
        return;
    }
    if (!backdrop)
    {
        DWORD affinity = 0;
        if (!GetWindowDisplayAffinity(hwnd, &affinity) || affinity != WDA_NONE || !SetWindowDisplayAffinity(hwnd, 0x11))
        {
            stop();
            return;
        }
        excluded = true;
        backdrop.reset(new (std::nothrow) Backdrop);
        if (!backdrop || !backdrop->init(hwnd, rect))
        {
            stop();
            return;
        }
    }
    if (!backdrop->draw())
        stop();
}
} // namespace
extern "C" void cockpit_blur_panels(const float *rects)
{
    for (auto &p : panels)
    {
        D2D1_RECT_F next{rects[0], rects[1], rects[2], rects[3]};
        if (next.left != p.left || next.top != p.top || next.right != p.right || next.bottom != p.bottom)
        {
            p = next;
            panelsDirty = true;
        }
        rects += 4;
    }
}
extern "C" void cockpit_blur_sync(HWND hwnd, int enable)
{
    if (!enable)
    {
        if (active == hwnd)
            stop();
        return;
    }
    if (active == hwnd || !cockpit_blur_supported())
        return;
    stop();
    timer = SetTimer(hwnd, reinterpret_cast<UINT_PTR>(&tick), 33, tick);
    if (timer)
        active = hwnd;
}
