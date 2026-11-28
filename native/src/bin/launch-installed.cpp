// Ask the signed-in user's Explorer to open Monapad after an elevated upgrade.
// The installer's token can belong to a different user.
#include <windows.h>
#include <exdisp.h>
#include <shlobj.h>
#include <shlguid.h>
#include <shobjidl.h>
#include <wrl/client.h>

using Microsoft::WRL::ComPtr;

static HRESULT launch_from_desktop(const wchar_t* executable) {
    ComPtr<IShellWindows> windows;
    HRESULT result = CoCreateInstance(CLSID_ShellWindows, nullptr, CLSCTX_LOCAL_SERVER,
                                      IID_PPV_ARGS(&windows));
    if (FAILED(result)) return result;

    VARIANT empty{};
    VARIANT location{};
    location.vt = VT_I4;
    location.lVal = CSIDL_DESKTOP;
    long hwnd = 0;
    ComPtr<IDispatch> desktop;
    result = windows->FindWindowSW(&location, &empty, SWC_DESKTOP, &hwnd, SWFO_NEEDDISPATCH, &desktop);
    if (result != S_OK || !desktop) return E_FAIL;

    ComPtr<IServiceProvider> services;
    ComPtr<IShellBrowser> browser;
    ComPtr<IShellView> view;
    ComPtr<IDispatch> background;
    ComPtr<IShellFolderViewDual> folder;
    ComPtr<IDispatch> application;
    ComPtr<IShellDispatch2> shell;
    if (FAILED(result = desktop.As(&services)) ||
        FAILED(result = services->QueryService(SID_STopLevelBrowser, IID_PPV_ARGS(&browser))) ||
        FAILED(result = browser->QueryActiveShellView(&view)) ||
        FAILED(result = view->GetItemObject(SVGIO_BACKGROUND, IID_PPV_ARGS(&background))) ||
        FAILED(result = background.As(&folder)) ||
        FAILED(result = folder->get_Application(&application)) ||
        FAILED(result = application.As(&shell))) return result;

    BSTR path = SysAllocString(executable);
    if (!path) return E_OUTOFMEMORY;
    result = shell->ShellExecute(path, empty, empty, empty, empty);
    SysFreeString(path);
    return result;
}

extern "C" bool launch_installed_as_desktop_user(const wchar_t* executable) {
    if (FAILED(CoInitializeEx(nullptr, COINIT_APARTMENTTHREADED))) return false;
    HRESULT result = launch_from_desktop(executable);
    CoUninitialize();
    return SUCCEEDED(result);
}
