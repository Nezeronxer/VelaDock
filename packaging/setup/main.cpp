#define _WIN32_WINNT 0x0A00
#define WINVER 0x0A00
#define NOMINMAX
#define WIN32_LEAN_AND_MEAN
#include <windows.h>
#include <shellapi.h>
#include <objbase.h>
#include <commctrl.h>
#include <shlobj.h>
#include <msi.h>
#include <gdiplus.h>
#include <dwmapi.h>
#include <strsafe.h>
#include <cmath>
#include <initializer_list>

using namespace Gdiplus;
namespace {
constexpr int W = 612, H = 412, finish = WM_APP + 1;
enum class Page { welcome, installing, ready, existing, error };
Page page = Page::welcome;
HWND primary, secondary, closeButton;
WCHAR folder[MAX_PATH], target[MAX_PATH], errorText[256];
float scale = 1;
int phase = 0;
int px(int n) { return int(n * scale + 0.5f); }
bool installed() {
    // The MSI component key is a registry value, so check the file separately.
    DWORD attr = GetFileAttributesW(target);
    return MsiQueryProductStateW(PRODUCT_CODE) == INSTALLSTATE_DEFAULT &&
           attr != INVALID_FILE_ATTRIBUTES &&
           !(attr & (FILE_ATTRIBUTE_DIRECTORY | FILE_ATTRIBUTE_REPARSE_POINT));
}
bool ready() { return page == Page::ready || page == Page::existing; }
bool busy() { return page == Page::installing; }
void update(HWND h, Page p) {
    page = p;
    SetWindowTextW(primary, ready()            ? L"Открыть"
                            : busy()           ? L"Установка…"
                            : p == Page::error ? L"Повторить"
                                               : L"Установить");
    SetWindowTextW(secondary, ready() ? L"Закрыть" : L"Отмена");
    for (HWND b : {primary, secondary, closeButton}) {
        EnableWindow(b, !busy());
        InvalidateRect(b, nullptr, FALSE);
    }
    ShowWindow(secondary, busy() ? SW_HIDE : SW_SHOW);
    if (!busy())
        SetFocus(primary);
    InvalidateRect(h, nullptr, FALSE);
}
void fail(HWND h, const WCHAR *reason, DWORD code = 0) {
    if (code)
        StringCchPrintfW(errorText, ARRAYSIZE(errorText), L"%s  Код %lu.", reason, code);
    else
        StringCchCopyW(errorText, ARRAYSIZE(errorText), reason);
    update(h, Page::error);
}

UINT install() {
    auto resource = FindResourceW(nullptr, MAKEINTRESOURCEW(2), RT_RCDATA);
    auto bytes = resource ? LockResource(LoadResource(nullptr, resource)) : nullptr;
    auto length = SizeofResource(nullptr, resource);
    if (!bytes || !length)
        return ERROR_INVALID_DATA;
    WCHAR temp[MAX_PATH], dir[MAX_PATH], path[MAX_PATH], id[40];
    GUID guid;
    auto n = GetTempPathW(ARRAYSIZE(temp), temp);
    if (!n || n >= ARRAYSIZE(temp) || FAILED(CoCreateGuid(&guid)) ||
        !StringFromGUID2(guid, id, ARRAYSIZE(id)) ||
        FAILED(StringCchPrintfW(dir, ARRAYSIZE(dir), L"%sVelaDock-%s", temp, id)) ||
        FAILED(StringCchPrintfW(path, ARRAYSIZE(path), L"%s\\VelaDock-Compact.msi", dir)))
        return ERROR_BAD_PATHNAME;
    if (!CreateDirectoryW(dir, nullptr))
        return GetLastError();
    HANDLE file =
        CreateFileW(path, GENERIC_WRITE, 0, nullptr, CREATE_NEW, FILE_ATTRIBUTE_NORMAL, nullptr);
    UINT result = GetLastError();
    if (file != INVALID_HANDLE_VALUE) {
        DWORD written = 0;
        bool ok = WriteFile(file, bytes, length, &written, nullptr) && written == length;
        CloseHandle(file);
        result = ERROR_WRITE_FAULT;
        if (ok) {
            MsiSetInternalUI(INSTALLUILEVEL_NONE, nullptr);
            bool repair = MsiQueryProductStateW(PRODUCT_CODE) == INSTALLSTATE_DEFAULT;
            result = MsiInstallProductW(
                path, repair ? L"REINSTALL=ALL REINSTALLMODE=vomus REBOOT=ReallySuppress"
                             : L"REBOOT=ReallySuppress");
        }
        DeleteFileW(path);
    }
    RemoveDirectoryW(dir);
    return result;
}
DWORD WINAPI worker(void *arg) {
    UINT result = install();
    PostMessageW(static_cast<HWND>(arg), finish, result, 0);
    return 0;
}
void proceed(HWND h) {
    if (busy())
        return;
    if (HANDLE lock = OpenMutexW(SYNCHRONIZE, FALSE, L"Local\\VelaDock.Desktop")) {
        CloseHandle(lock);
        fail(h, L"Закройте VelaDock через меню «•••» и повторите попытку.");
        return;
    }
    if (installed()) {
        if ((INT_PTR)ShellExecuteW(h, L"open", target, nullptr, folder, SW_SHOWNORMAL) > 32)
            DestroyWindow(h);
        else
            fail(h, L"Не удалось открыть приложение. Запустите его через меню «Пуск».");
        return;
    }
    update(h, Page::installing);
    HANDLE thread = CreateThread(nullptr, 0, worker, h, 0, nullptr);
    if (!thread) {
        fail(h, L"Не удалось запустить установку.", GetLastError());
        return;
    }
    CloseHandle(thread);
    SetTimer(h, 1, 40, nullptr);
}

constexpr DWORD ink = 0xfff8f8ff, muted = 0xffb3b4cd, bg = 0xff141520;
void roundbox(Graphics &g, RectF r, REAL radius, DWORD color) {
    GraphicsPath path;
    float d = 2 * radius;
    path.AddArc(r.X, r.Y, d, d, 180, 90);
    path.AddArc(r.GetRight() - d, r.Y, d, d, 270, 90);
    path.AddArc(r.GetRight() - d, r.GetBottom() - d, d, d, 0, 90);
    path.AddArc(r.X, r.GetBottom() - d, d, d, 90, 90);
    path.CloseFigure();
    SolidBrush fill{Color(color)};
    g.FillPath(&fill, &path);
}
void text(Graphics &g, const WCHAR *str, RectF r, float size, DWORD color = ink, bool bold = false,
          bool center = false) {
    Font f(bold ? L"Segoe UI Semibold" : L"Segoe UI", size, FontStyleRegular, UnitPixel);
    SolidBrush brush{Color(color)};
    StringFormat fmt;
    fmt.SetLineAlignment(StringAlignmentCenter);
    fmt.SetAlignment(center ? StringAlignmentCenter : StringAlignmentNear);
    fmt.SetTrimming(StringTrimmingEllipsisPath);
    fmt.SetFormatFlags(StringFormatFlagsNoWrap);
    g.DrawString(str, -1, &f, r, &fmt, &brush);
}

void hero(Graphics &g) {
    RectF rect(0, 0, W, 161);
    LinearGradientBrush sky(rect, Color(0xff171933), Color(0xff493a94), 12.f);
    g.FillRectangle(&sky, rect);
    g.SetClip(rect);
    // Fine, overlapping curves keep the artwork sharp at arbitrary display scaling.
    for (int layer = 0; layer < 3; layer++) {
        for (int i = 0; i < 126; i++) {
            float v = i / 125.f;
            DWORD hue = layer == 0 ? 0x6759ec : layer == 1 ? 0x68ceff : 0x9b7aff;
            Pen line(Color(((int(12 + 90 * std::pow(1 - v, 4))) << 24) | hue), 1.45f);
            if (layer == 0)
                g.DrawBezier(&line, 190.f, 201.f, 411.f, 36.f + v * 210, 505.f, 128.f - v * 194, 636.f,
                             -57.f + v * 120);
            if (layer == 1)
                g.DrawBezier(&line, 188.f, 192.f, 385.f, 206.f - v * 65, 458.f, 20.f + v * 203, 646.f,
                             63.f - v * 118);
            if (layer == 2)
                g.DrawBezier(&line, 225.f, 181.f, 463.f, 76.f + v * 205, 427.f, 191.f - v * 113, 650.f,
                             29.f + v * 72);
        }
    }
    LinearGradientBrush shade(rect, Color(0xe418192f), Color(0x0018192f), 0.f);
    g.FillRectangle(&shade, rect);
    for (int i = 0; i < 45; i++) {
        float x = 332 + (i * 101 % 278), y = 8 + (i * 59 % 148);
        float d = (i % 5 == 0) ? 2.4f : 1.3f;
        SolidBrush light(Color(100 + i % 4 * 30, 224, 233, 255));
        g.FillEllipse(&light, x, y, d, d);
    }
    g.ResetClip();
    auto ico = (HICON)LoadImageW(GetModuleHandle(nullptr), MAKEINTRESOURCEW(1), IMAGE_ICON, 256, 256,
                                 LR_SHARED);
    if (ico) {
        Bitmap logo(ico);
        g.DrawImage(&logo, 32, 49, 66, 66);
    }
    text(g, L"VelaDock", {112, 43, 199, 46}, 36, ink, true);
    roundbox(g, {285, 56, 86, 26}, 9, 0x354f85ff);
    text(g, L"Compact", {285, 55, 86, 26}, 14, 0xffd5dafd, true, true);
    text(g, L"Версия " VERSION_TEXT L"    ·    Windows x64", {115, 90, 300, 26}, 15, 0xffc7c9e6);
}
void paint(Graphics &g) {
    g.Clear(Color(bg));
    g.ScaleTransform(scale, scale);
    g.SetSmoothingMode(SmoothingModeAntiAlias);
    g.SetTextRenderingHint(TextRenderingHintAntiAliasGridFit);
    hero(g);
    if (busy()) {
        text(g, L"Устанавливаем VelaDock", {34, 186, 545, 36}, 23, ink, true);
        text(g, L"Копируем файлы и добавляем ярлык в меню «Пуск».", {35, 226, 550, 30}, 15, muted);
        roundbox(g, {36, 280, 540, 7}, 3, 0xff31334c);
        roundbox(g, {36.f + float(phase), 280, 120, 7}, 3, 0xff9a8bff);
    } else if (ready() || page == Page::error) {
        auto badge = page == Page::error ? 0xffffa781 : 0xff69e4c0;
        roundbox(g, {35, 213, 58, 58}, 29, page == Page::error ? 0xff492d2d : 0xff183c40);
        if (ready()) {
            Pen pen(Color(badge), 3.7f);
            pen.SetLineCap(LineCapRound, LineCapRound, DashCapRound);
            g.DrawLine(&pen, 52, 242, 60, 250);
            g.DrawLine(&pen, 60, 250, 77, 233);
        } else
            text(g, L"!", {35, 210, 58, 58}, 30, badge, true, true);
        text(g,
             page == Page::error      ? L"Нужна ещё одна попытка"
             : page == Page::existing ? L"VelaDock уже установлен"
                                      : L"Всё готово",
             {108, 197, 483, 40}, 24, ink, true);
        text(g, ready() ? L"Запустите панель сейчас или откройте её из меню «Пуск»." : errorText,
             {109, 237, 480, 34}, 15, muted);
    } else {
        text(g, L"Папка установки", {34, 185, 550, 30}, 19, ink, true);
        roundbox(g, {36, 227, 540, 51}, 12, 0xff232537);
        GraphicsPath f;
        PointF points[] = {{54, 244}, {63, 244}, {67, 248}, {78, 248}, {78, 262}, {54, 262}};
        f.AddPolygon(points, 6);
        SolidBrush lilac(Color(0xff9f99ff));
        g.FillPath(&lilac, &f);
        roundbox(g, {54, 249, 24, 13}, 2, 0xffc7c1ff);
        text(g, folder, {87, 226, 473, 51}, 14.5f, 0xffe6e7fa);
        text(g, L"Только для вашего профиля Windows. Ярлык появится в меню «Пуск».", {34, 284, 550, 30},
             14, muted);
    }
    Pen divider(Color(0xff2e3042));
    g.DrawLine(&divider, 36, 329, 576, 329);
}
void drawButton(const DRAWITEMSTRUCT &d) {
    Graphics g(d.hDC);
    g.SetSmoothingMode(SmoothingModeAntiAlias);
    g.SetTextRenderingHint(TextRenderingHintAntiAliasGridFit);
    g.ScaleTransform(scale, scale);
    bool focus = (d.itemState & ODS_FOCUS) && !(d.itemState & ODS_NOFOCUSRECT);
    bool down = d.itemState & ODS_SELECTED;
    POINT pt;
    GetCursorPos(&pt);
    ScreenToClient(d.hwndItem, &pt);
    bool hover = PtInRect(&d.rcItem, pt) && !busy();
    WCHAR label[48];
    GetWindowTextW(d.hwndItem, label, 48);
    bool main = d.hwndItem == primary;
    float width = d.rcItem.right / scale, height = d.rcItem.bottom / scale;
    if (d.hwndItem == closeButton) {
        g.Clear(Color(0xff393563));
        roundbox(g, {0, 0, width, height}, 8, hover ? 0xffb34865 : 0xff393563);
        Pen line(Color(ink), 1.6f);
        g.DrawLine(&line, 11, 11, 21, 21);
        g.DrawLine(&line, 11, 21, 21, 11);
        return;
    }
    g.Clear(Color(bg));
    if (focus)
        roundbox(g, {0, 0, width, height}, 14, 0xffe8e4ff);
    roundbox(g, {2, 2, width - 4, height - 4}, 12,
             main ? (busy()  ? 0xff5d568a
                     : down  ? 0xff8476d8
                     : hover ? 0xffb7acff
                             : 0xffa496ff)
                  : (hover ? 0xff36384f : 0xff252739));
    text(g, label, {0, -1, width, height}, 16, main && !busy() ? 0xff13142b : ink, true, true);
}
LRESULT CALLBACK mouse(HWND h, UINT msg, WPARAM wp, LPARAM lp, UINT_PTR, DWORD_PTR) {
    if (msg == WM_MOUSEMOVE) {
        TRACKMOUSEEVENT t = {sizeof(t), TME_LEAVE, h, 0};
        TrackMouseEvent(&t);
        InvalidateRect(h, nullptr, FALSE);
    }
    if (msg == WM_MOUSELEAVE)
        InvalidateRect(h, nullptr, FALSE);
    return DefSubclassProc(h, msg, wp, lp);
}
void layout(HWND h) {
    scale = GetDpiForWindow(h) / 96.f;
    MoveWindow(primary, px(400), px(346), px(178), px(49), TRUE);
    MoveWindow(secondary, px(270), px(346), px(120), px(49), TRUE);
    MoveWindow(closeButton, px(W - 48), px(16), px(32), px(32), TRUE);
    auto closeShape = CreateRoundRectRgn(0, 0, px(32) + 1, px(32) + 1, px(16), px(16));
    if (!SetWindowRgn(closeButton, closeShape, TRUE))
        DeleteObject(closeShape);
    auto region = CreateRoundRectRgn(0, 0, px(W) + 1, px(H) + 1, px(34), px(34));
    if (!SetWindowRgn(h, region, TRUE))
        DeleteObject(region);
}
LRESULT CALLBACK proc(HWND h, UINT msg, WPARAM wp, LPARAM lp) {
    switch (msg) {
    case WM_CREATE: {
        auto button = [&](int id, const WCHAR *title) {
            HWND b =
                CreateWindowW(L"BUTTON", title, WS_CHILD | WS_VISIBLE | WS_TABSTOP | BS_OWNERDRAW, 0, 0,
                              0, 0, h, (HMENU)(INT_PTR)id, GetModuleHandleW(nullptr), nullptr);
            SetWindowSubclass(b, mouse, 1, 0);
            return b;
        };
        primary = button(IDOK, L"Установить");
        secondary = button(IDCANCEL, L"Отмена");
        closeButton = button(3, L"Закрыть");
        if (!primary || !secondary || !closeButton)
            return -1;
        layout(h);
        update(h, installed() ? Page::existing : Page::welcome);
        return 0;
    }
    case WM_DPICHANGED: {
        RECT *r = (RECT *)lp;
        SetWindowPos(h, nullptr, r->left, r->top, r->right - r->left, r->bottom - r->top,
                     SWP_NOZORDER | SWP_NOACTIVATE);
        layout(h);
        return 0;
    }
    case WM_LBUTTONDOWN:
        if (!busy() && HIWORD(lp) < px(161)) {
            ReleaseCapture();
            SendMessageW(h, WM_NCLBUTTONDOWN, HTCAPTION, 0);
        }
        return 0;
    case WM_PAINT: {
        PAINTSTRUCT ps;
        HDC dc = BeginPaint(h, &ps);
        {
            Bitmap bmp(px(W), px(H), PixelFormat32bppPARGB);
            {
                Graphics g(&bmp);
                paint(g);
            }
            Graphics out(dc);
            out.DrawImage(&bmp, 0, 0, px(W), px(H));
        }
        EndPaint(h, &ps);
        return 0;
    }
    case WM_ERASEBKGND:
        return 1;
    case WM_DRAWITEM:
        drawButton(*(DRAWITEMSTRUCT *)lp);
        return TRUE;
    case WM_TIMER: {
        if (!busy())
            return 0;
        phase = (phase + 9) % 420;
        RECT bar = {px(36), px(278), px(577), px(290)};
        InvalidateRect(h, &bar, FALSE);
        return 0;
    }
    case WM_COMMAND:
        if (HIWORD(wp) == BN_CLICKED) {
            if (LOWORD(wp) == IDOK)
                proceed(h);
            if (LOWORD(wp) == IDCANCEL || LOWORD(wp) == 3)
                SendMessageW(h, WM_CLOSE, 0, 0);
        }
        return 0;
    case finish:
        KillTimer(h, 1);
        if ((wp == ERROR_SUCCESS || wp == ERROR_SUCCESS_REBOOT_REQUIRED) && installed())
            update(h, Page::ready);
        else if (wp == ERROR_INSTALL_ALREADY_RUNNING)
            fail(h, L"Дождитесь окончания другой установки и повторите попытку.");
        else if (wp == ERROR_PRODUCT_VERSION)
            fail(h, L"На компьютере уже есть другая версия VelaDock Compact.");
        else
            fail(h, L"Windows не смогла завершить установку.", DWORD(wp));
        return 0;
    case WM_CLOSE:
        if (!busy())
            DestroyWindow(h);
        return 0;
    case WM_DESTROY:
        PostQuitMessage(0);
        return 0;
    }
    return DefWindowProcW(h, msg, wp, lp);
}
} // namespace
int WINAPI wWinMain(HINSTANCE instance, HINSTANCE, LPWSTR, int) {
    SetDefaultDllDirectories(LOAD_LIBRARY_SEARCH_SYSTEM32);
    HANDLE singleton = CreateMutexW(nullptr, FALSE, L"Local\\VelaDock.Compact.Setup");
    if (!singleton || GetLastError() == ERROR_ALREADY_EXISTS) {
        if (HWND other = FindWindowW(L"VelaDock.Setup", nullptr))
            SetForegroundWindow(other);
        return 0;
    }
    if (FAILED(SHGetFolderPathW(nullptr, CSIDL_LOCAL_APPDATA, nullptr, SHGFP_TYPE_CURRENT, folder)) ||
        FAILED(StringCchCatW(folder, MAX_PATH, L"\\Programs\\VelaDock Compact")) ||
        FAILED(StringCchPrintfW(target, MAX_PATH, L"%s\\VelaDock.exe", folder)))
        return 1;
    GdiplusStartupInput input;
    ULONG_PTR token;
    if (GdiplusStartup(&token, &input, nullptr) != Ok)
        return 1;
    WNDCLASSW c = {};
    c.lpfnWndProc = proc;
    c.hInstance = instance;
    c.lpszClassName = L"VelaDock.Setup";
    c.hCursor = LoadCursorW(nullptr, IDC_ARROW);
    c.hIcon = LoadIconW(instance, MAKEINTRESOURCEW(1));
    if (!RegisterClassW(&c))
        return 1;
    scale = GetDpiForSystem() / 96.f;
    RECT work;
    SystemParametersInfoW(SPI_GETWORKAREA, 0, &work, 0);
    HWND h = CreateWindowExW(WS_EX_APPWINDOW, c.lpszClassName, L"Установка VelaDock Compact",
                             WS_POPUP | WS_CLIPCHILDREN, (work.left + work.right - px(W)) / 2,
                             (work.top + work.bottom - px(H)) / 2, px(W), px(H), nullptr, nullptr,
                             instance, nullptr);
    if (!h)
        return 1;
    ShowWindow(h, SW_SHOW);
    SetFocus(primary);
    MSG m;
    while (GetMessageW(&m, nullptr, 0, 0) > 0) {
        if (m.message == WM_KEYDOWN && (m.wParam == VK_ESCAPE || m.wParam == VK_RETURN)) {
            if (m.wParam == VK_ESCAPE)
                SendMessageW(h, WM_CLOSE, 0, 0);
            else
                SendMessageW(GetFocus(), BM_CLICK, 0, 0);
        } else if (!IsDialogMessageW(h, &m)) {
            TranslateMessage(&m);
            DispatchMessageW(&m);
        }
    }
    GdiplusShutdown(token);
    CloseHandle(singleton);
    return 0;
}
