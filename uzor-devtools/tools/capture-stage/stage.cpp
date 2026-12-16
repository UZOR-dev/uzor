// Capture a resizable window and its optional dock preview on one transparent stage.
// The monitor supplies dimensions only. Every pixel comes from a verified HWND.
#define WIN32_LEAN_AND_MEAN
#define NOMINMAX
#include <windows.h>
#include <dwmapi.h>
#include <d3d11.h>
#include <wrl/client.h>
#include <winrt/Windows.Foundation.h>
#include <winrt/Windows.Graphics.h>
#include <winrt/Windows.Graphics.Capture.h>
#include <winrt/Windows.Graphics.DirectX.h>
#include <winrt/Windows.Graphics.DirectX.Direct3D11.h>
#include <windows.graphics.capture.interop.h>
#include <windows.graphics.directx.direct3d11.interop.h>
#include <cstdio>
#include <io.h>
#include <fcntl.h>
#include <vector>
#include <thread>
#include <chrono>
#include <algorithm>
#include <memory>
#include <string>
using namespace winrt;
using namespace winrt::Windows::Graphics::Capture;
using namespace winrt::Windows::Graphics::DirectX;
using namespace winrt::Windows::Graphics::DirectX::Direct3D11;
using Microsoft::WRL::ComPtr;
using Pixel = unsigned int;
using Clock = std::chrono::steady_clock;
ComPtr<ID3D11Device> dev;
ComPtr<ID3D11DeviceContext> ctx;
ComPtr<ID3D11Texture2D> staging;
IDirect3DDevice dd{nullptr};
HWND root;
DWORD pid;
std::wstring preview_title;
int W, H;
RECT origin, work;
int n;
static bool owned(HWND w) {
    DWORD p = 0;
    return GetWindowThreadProcessId(w, &p) && p == pid && IsWindowVisible(w) && !IsIconic(w);
}
BOOL CALLBACK finder(HWND w, LPARAM r) {
    if (GetWindow(w, GW_OWNER) == root && owned(w)) {
        wchar_t title[256] = {};
        if (GetWindowTextW(w, title, 256) > 0 && std::wstring(title) == preview_title) {
            *reinterpret_cast<HWND *>(r) = w;
            return FALSE;
        }
    }
    return TRUE;
}
struct Track {
    HWND h;
    GraphicsCaptureItem item{nullptr};
    Direct3D11CaptureFramePool pool{nullptr};
    GraphicsCaptureSession sess{nullptr};
    std::vector<Pixel> pixels;
    int w = 0, t = 0, x = 0, y = 0;
    Track(HWND win) : h(win) {
        if (!owned(win) || (win != root && GetWindow(win, GW_OWNER) != root))
            throw hresult_error(E_INVALIDARG);
        auto factory = get_activation_factory<GraphicsCaptureItem, IGraphicsCaptureItemInterop>();
        check_hresult(factory->CreateForWindow(win, guid_of<GraphicsCaptureItem>(), put_abi(item)));
        pool = Direct3D11CaptureFramePool::CreateFreeThreaded(
            dd, DirectXPixelFormat::B8G8R8A8UIntNormalized, 3, {W, H});
        sess = pool.CreateCaptureSession(item);
        sess.IsCursorCaptureEnabled(false);
        try {
            sess.IsBorderRequired(false);
        } catch (...) {
        }
        sess.StartCapture();
    }
    ~Track() {
        try {
            if (sess)
                sess.Close();
            if (pool)
                pool.Close();
        } catch (...) {
        }
    }
    void poll() {
        auto frame = pool.TryGetNextFrame();
        if (!frame)
            return;
        for (int i = 0; i < 2; ++i) {
            auto next = pool.TryGetNextFrame();
            if (!next)
                break;
            frame.Close();
            frame = next;
        }
        auto s = frame.ContentSize();
        if (s.Width < 1 || s.Height < 1)
            return;
        if (s.Width > W || s.Height > H)
            throw hresult_error(E_BOUNDS);
        RECT rect{};
        if (FAILED(DwmGetWindowAttribute(h, DWMWA_EXTENDED_FRAME_BOUNDS, &rect, sizeof(rect))) &&
            !GetWindowRect(h, &rect))
            return;
        auto acc = frame.Surface()
                       .as<::Windows::Graphics::DirectX::Direct3D11::IDirect3DDxgiInterfaceAccess>();
        ComPtr<ID3D11Texture2D> tx;
        check_hresult(acc->GetInterface(IID_PPV_ARGS(&tx)));
        D3D11_TEXTURE2D_DESC desc{};
        tx->GetDesc(&desc);
        if (UINT(s.Width) > desc.Width || UINT(s.Height) > desc.Height)
            return;
        D3D11_BOX src{0, 0, 0, (UINT)s.Width, (UINT)s.Height, 1};
        ctx->CopySubresourceRegion(staging.Get(), 0, 0, 0, 0, tx.Get(), 0, &src);
        D3D11_MAPPED_SUBRESOURCE map{};
        check_hresult(ctx->Map(staging.Get(), 0, D3D11_MAP_READ, 0, &map));
        if (w != s.Width || t != s.Height)
            fprintf(stderr, "%d %s %dx%d at %ld,%ld\n", n, h == root ? "main" : "dock", s.Width,
                    s.Height, rect.left - origin.left, rect.top - origin.top);
        w = s.Width;
        t = s.Height;
        // The compositor can lead the delivered frame by one resize.
        // Keep the entire previously presented size on the monitor work area.
        x = std::clamp(int(rect.left), int(work.left), std::max(int(work.left), int(work.right) - w)) -
            origin.left;
        y = std::clamp(int(rect.top), int(work.top), std::max(int(work.top), int(work.bottom) - t)) -
            origin.top;
        pixels.resize(w * t);
        for (int j = 0; j < t; ++j)
            memcpy(&pixels[j * w], (BYTE *)map.pData + size_t(j) * map.RowPitch, w * 4);
        ctx->Unmap(staging.Get(), 0);
        frame.Close();
    }
    void render(std::vector<Pixel> &plane) const {
        if (!w || !t)
            return;
        int left = std::max(0, -x), right = std::min(w, W - x);
        if (right <= left)
            return;
        for (int j = std::max(0, -y); j < std::min(t, H - y); ++j) {
            Pixel *dst = &plane[(j + y) * W + x + left];
            const Pixel *src = &pixels[j * w + left];
            if (h == root) {
                memcpy(dst, src, 4 * (right - left));
                continue;
            }
            for (int col = left; col < right; ++col, ++src, ++dst) {
                unsigned alpha = *src >> 24;
                if (!alpha)
                    continue;
                if (alpha == 255 || !*dst) {
                    *dst = *src;
                    continue;
                }
                auto channel = [&](int bit) {
                    return std::min(255u, ((*src >> bit) & 255) +
                                              (((*dst >> bit) & 255) * (255 - alpha) + 127) / 255)
                           << bit;
                };
                *dst = channel(24) | channel(16) | channel(8) | channel(0);
            }
        }
    }
};
static Pixel straight(Pixel p) {
    const unsigned a = p >> 24;
    if (!a)
        return 0;
    if (a == 255)
        return p;
    auto c = [&](int bit) { return std::min(255u, (((p >> bit) & 255) * 255 + a / 2) / a) << bit; };
    return (a << 24) | c(16) | c(8) | c(0);
}
int wmain(int argc, wchar_t **argv) try {
    if (argc < 5 || argc > 7 || _isatty(_fileno(stdout))) {
        fprintf(stderr, "usage: uzor-dev-stage PID HWND FPS FRAME_COUNT [PREVIEW_TITLE] [STOP_FILE] > "
                        "frames.bgra\n");
        return 2;
    }
    SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    init_apartment(apartment_type::multi_threaded);
    pid = std::stoul(argv[1]);
    root = (HWND)(UINT_PTR)std::stoull(argv[2]);
    int fps = std::stoi(argv[3]);
    const int frames = std::stoi(argv[4]);
    if (argc >= 6)
        preview_title = argv[5];
    if (!pid || !root || fps < 1 || fps > 60 || frames < 1 || frames > fps * 3600 ||
        preview_title.size() > 254)
        return 2;
    if (!owned(root))
        return 3;
    MONITORINFO mi{sizeof(MONITORINFO)};
    if (!GetMonitorInfoW(MonitorFromWindow(root, MONITOR_DEFAULTTONEAREST), &mi))
        return 4;
    origin = mi.rcMonitor;
    work = mi.rcWork;
    W = origin.right - origin.left;
    H = origin.bottom - origin.top;
    if (W < 1 || H < 1 || 1LL * W * H > 64LL * 1024 * 1024)
        return 4;
    _setmode(_fileno(stdout), _O_BINARY);
    check_hresult(D3D11CreateDevice(nullptr, D3D_DRIVER_TYPE_HARDWARE, nullptr,
                                    D3D11_CREATE_DEVICE_BGRA_SUPPORT, nullptr, 0, D3D11_SDK_VERSION,
                                    &dev, nullptr, &ctx));
    ComPtr<IDXGIDevice> dx;
    check_hresult(dev.As(&dx));
    check_hresult(CreateDirect3D11DeviceFromDXGIDevice(
        dx.Get(), reinterpret_cast<::IInspectable **>(put_abi(dd))));
    D3D11_TEXTURE2D_DESC desc{};
    desc.Width = W;
    desc.Height = H;
    desc.MipLevels = desc.ArraySize = 1;
    desc.Format = DXGI_FORMAT_B8G8R8A8_UNORM;
    desc.SampleDesc.Count = 1;
    desc.Usage = D3D11_USAGE_STAGING;
    desc.CPUAccessFlags = D3D11_CPU_ACCESS_READ;
    check_hresult(dev->CreateTexture2D(&desc, nullptr, &staging));
    Track mainwin(root);
    std::unique_ptr<Track> popup;
    std::vector<Pixel> canvas(W * H);
    for (int i = 0; i < 500 && !mainwin.w; ++i) {
        Sleep(8);
        mainwin.poll();
    }
    if (!mainwin.w)
        return 5;
    fprintf(stderr, "stage %d %d\n", W, H);
    fflush(stderr);
    auto t0 = Clock::now();
    for (n = 0; n < frames && (argc < 7 || GetFileAttributesW(argv[6]) == INVALID_FILE_ATTRIBUTES);
         ++n) {
        std::this_thread::sleep_until(t0 + std::chrono::microseconds(1000000LL * n / fps));
        if (!owned(root))
            return 6;
        HWND aux = nullptr;
        if (!preview_title.empty())
            EnumWindows(finder, (LPARAM)&aux);
        try {
            if (popup && popup->h != aux)
                popup.reset();
            if (aux && !popup)
                popup = std::make_unique<Track>(aux);
            if (popup)
                popup->poll();
        } catch (hresult_error const &e) {
            fprintf(stderr, "auxiliary error: %s\n", to_string(e.message()).c_str());
            popup.reset();
        }
        mainwin.poll();
        std::fill(canvas.begin(), canvas.end(), 0);
        mainwin.render(canvas);
        if (popup)
            popup->render(canvas);
        for (auto &c : canvas)
            c = straight(c);
        if (fwrite(canvas.data(), 4, canvas.size(), stdout) != canvas.size())
            return 7;
    }
    fprintf(stderr, "end %d %.4f\n", n, std::chrono::duration<double>(Clock::now() - t0).count());
    return 0;
} catch (hresult_error const &e) {
    fprintf(stderr, "failure: %s\n", to_string(e.message()).c_str());
    return 8;
} catch (std::exception const &e) {
    fprintf(stderr, "stage: %s\n", e.what());
    return 2;
}
