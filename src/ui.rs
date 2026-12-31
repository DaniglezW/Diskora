use crate::drives::{list_drives, Drive};
use crate::format::{format_count, format_duration, format_pct, format_size_base};
use crate::scan::{largest_files, start_scan_with, ScanHandle, ScanOptions, Tree};
use crate::settings::{
    palette_for, ColorSlot, Density, Settings, SizeBase, ThemeKind, ToolbarStyle, SWATCHES,
};
use crate::treemap::{color_for, layout, Rect as TRect, Tile};
use std::ffi::c_void;
use windows::core::{w, BOOL, PCWSTR};
use windows::Win32::Foundation::{D2DERR_RECREATE_TARGET, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Direct2D::Common::{
    D2D1_ALPHA_MODE_UNKNOWN, D2D1_COLOR_F, D2D1_PIXEL_FORMAT, D2D_RECT_F,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1CreateFactory, ID2D1Factory, ID2D1HwndRenderTarget, ID2D1SolidColorBrush,
    D2D1_ANTIALIAS_MODE_PER_PRIMITIVE, D2D1_DRAW_TEXT_OPTIONS_CLIP, D2D1_FACTORY_TYPE_SINGLE_THREADED,
    D2D1_HWND_RENDER_TARGET_PROPERTIES, D2D1_PRESENT_OPTIONS_NONE, D2D1_RENDER_TARGET_PROPERTIES,
    D2D1_RENDER_TARGET_TYPE_SOFTWARE, D2D1_ROUNDED_RECT,
};
use windows::Win32::Graphics::DirectWrite::{
    DWriteCreateFactory, IDWriteFactory, IDWriteTextFormat, DWRITE_FACTORY_TYPE_SHARED,
    DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_WEIGHT_NORMAL,
    DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_MEASURING_MODE_NATURAL, DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
    DWRITE_TEXT_ALIGNMENT_CENTER, DWRITE_TEXT_ALIGNMENT_LEADING, DWRITE_TEXT_ALIGNMENT_TRAILING,
    DWRITE_WORD_WRAPPING_NO_WRAP,
};
use windows::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_USE_IMMERSIVE_DARK_MODE};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_UNKNOWN;
use windows::Win32::Graphics::Gdi::{BeginPaint, EndPaint, InvalidateRect, PAINTSTRUCT};
use windows::Win32::System::Com::{CoInitializeEx, COINIT_APARTMENTTHREADED};
use windows::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE};
use windows::Win32::System::Ole::CF_UNICODETEXT;
use windows::Win32::UI::Controls::WM_MOUSELEAVE;
use windows::Win32::UI::HiDpi::{
    GetDpiForWindow, SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, ReleaseCapture, SetCapture, TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT, VK_BACK,
    VK_CONTROL, VK_DELETE, VK_DOWN, VK_END, VK_ESCAPE, VK_F1, VK_F5, VK_HOME, VK_LEFT, VK_MENU,
    VK_NEXT, VK_OEM_COMMA, VK_PRIOR, VK_RETURN, VK_RIGHT, VK_SHIFT, VK_UP,
};
use windows::Win32::UI::Shell::{
    DragAcceptFiles, DragFinish, DragQueryFileW, SHFileOperationW, FO_DELETE, FOF_ALLOWUNDO,
    FOF_NOCONFIRMATION, HDROP, SHFILEOPSTRUCTW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyMenu, DispatchMessageW,
    GetClientRect, GetCursorPos, GetMessageW, GetWindowLongPtrW, GetWindowRect, LoadCursorW,
    LoadIconW, MessageBoxW, PostQuitMessage, RegisterClassW, SendMessageW, SetForegroundWindow,
    SetTimer, SetWindowLongPtrW, SetWindowPos, ShowWindow, TrackPopupMenu, TranslateMessage,
    CREATESTRUCTW, CS_DBLCLKS, CS_HREDRAW, CS_VREDRAW, CW_USEDEFAULT, GWLP_USERDATA, HICON,
    ICON_BIG, ICON_SMALL, IDC_ARROW, MB_ICONWARNING, MB_OKCANCEL, MF_SEPARATOR, MF_STRING,
    MINMAXINFO, MSG, SWP_NOACTIVATE, SWP_NOZORDER, SW_SHOW, TPM_RETURNCMD, TPM_RIGHTBUTTON,
    WM_CAPTURECHANGED, WM_COMMAND, WM_DESTROY, WM_DPICHANGED, WM_ERASEBKGND, WM_GETMINMAXINFO,
    WM_CHAR, WM_DROPFILES, WM_KEYDOWN, WM_LBUTTONDBLCLK, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE,
    WM_MOUSEWHEEL, WM_NCCREATE, WM_PAINT, WM_RBUTTONUP, WM_SETICON, WM_SIZE, WM_TIMER, WNDCLASSW,
    WS_OVERLAPPEDWINDOW, WS_VISIBLE,
};

const ACCENTS: [u32; 9] = [
    0x0078D4, 0x6CB6FF, 0x7EC49A, 0xE8B86D, 0xE06C75, 0xC792EA, 0x56B6C2, 0xF78C6C, 0xF2F2F2,
];

const TIMER_SCAN: usize = 1;
const IDM_OPEN: usize = 1001;
const IDM_COPY: usize = 1002;
const IDM_SCAN: usize = 1003;
const IDM_RECYCLE: usize = 1004;

#[derive(Clone, Copy, PartialEq)]
enum View {
    Home,
    Scan,
    Settings,
}

#[derive(Clone, Copy, PartialEq)]
enum Tab {
    Folders,
    Files,
}

#[derive(Clone, Copy)]
enum Hit {
    None,
    Drive(usize),
    Home,
    Back,
    Stop,
    Rescan,
    Settings,
    TabFolders,
    TabFiles,
    Row(u32),
    Tile(u32),
    Splitter,
    PathBar,
    Crumb(u32),
    LastPath,
    CloseSettings,
    Theme(ThemeKind),
    Color(ColorSlot),
    Swatch(u32),
    Density(Density),
    FontDec,
    FontInc,
    ToggleMap,
    ToggleTypes,
    ToggleAlt,
    TogglePct,
    ToggleCounts,
    SizeBin,
    SizeDec,
    Workers(u32),
    ToggleHidden,
    ToggleSystem,
    ToggleConfirm,
    TogglePathEnter,
    ToggleRemember,
    ToggleRestore,
    ToggleIcons,
    ToggleCompact,
    ToggleWinAccent,
    Toolbar(ToolbarStyle),
    SettingsPage(u8),
    Accent(u32),
    Reset,
}

struct Layout {
    toolbar: TRect,
    crumbs: TRect,
    header: TRect,
    list: TRect,
    map: TRect,
    types: TRect,
    status: TRect,
    split_x: f32,
}

struct App {
    hwnd: HWND,
    dpi: u32,
    factory: ID2D1Factory,
    dwrite: IDWriteFactory,
    font: IDWriteTextFormat,
    font_small: IDWriteTextFormat,
    font_bold: IDWriteTextFormat,
    font_icon: IDWriteTextFormat,
    target: Option<ID2D1HwndRenderTarget>,
    brush: Option<ID2D1SolidColorBrush>,
    drives: Vec<Drive>,
    view: View,
    prev_view: View,
    tab: Tab,
    scan: Option<ScanHandle>,
    current: u32,
    selected: Option<u32>,
    hover: Hit,
    scroll: f32,
    split: f32,
    dragging_split: bool,
    rows: Vec<u32>,
    tiles: Vec<Tile>,
    layout: Layout,
    settings: Settings,
    settings_page: u8,
    color_pick: Option<ColorSlot>,
    settings_scroll: f32,
    path_focus: bool,
    path_text: String,
    path_select_all: bool,
    filter: String,
    filter_focus: bool,
    show_help: bool,
    history_back: Vec<u32>,
    history_forward: Vec<u32>,
    notice: String,
    mouse_x: f32,
    mouse_y: f32,
}

pub fn run() -> windows::core::Result<()> {
    run_with_path(None)
}

pub fn run_with_path(start: Option<String>) -> windows::core::Result<()> {
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
    }

    let settings = Settings::load();
    let instance = unsafe { GetModuleHandleW(None)? };
    let icon = unsafe { LoadIconW(Some(instance.into()), PCWSTR(1 as *const u16)) }.ok();
    let class = WNDCLASSW {
        style: CS_HREDRAW | CS_VREDRAW | CS_DBLCLKS,
        lpfnWndProc: Some(wndproc),
        hInstance: instance.into(),
        hIcon: icon.unwrap_or(HICON::default()),
        hCursor: unsafe { LoadCursorW(None, IDC_ARROW)? },
        lpszClassName: w!("AnalizadorWnd"),
        ..Default::default()
    };
    unsafe { RegisterClassW(&class) };

    let factory: ID2D1Factory =
        unsafe { D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)? };
    let dwrite: IDWriteFactory = unsafe { DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)? };
    let font = make_font(&dwrite, settings.font_size, false)?;
    let font_small = make_font(&dwrite, (settings.font_size - 1.5).max(10.0), false)?;
    let font_bold = make_font(&dwrite, settings.font_size, true)?;
    let font_icon = make_icon_font(&dwrite, 14.0)?;
    let split = settings.split;

    let app = Box::new(App {
        hwnd: HWND::default(),
        dpi: 96,
        factory,
        dwrite,
        font,
        font_small,
        font_bold,
        font_icon,
        target: None,
        brush: None,
        drives: list_drives(),
        view: View::Home,
        prev_view: View::Home,
        tab: Tab::Folders,
        scan: None,
        current: 0,
        selected: None,
        hover: Hit::None,
        scroll: 0.0,
        split,
        dragging_split: false,
        rows: Vec::new(),
        tiles: Vec::new(),
        layout: empty_layout(),
        settings,
        settings_page: 0,
        color_pick: None,
        settings_scroll: 0.0,
        path_focus: false,
        path_text: String::new(),
        path_select_all: false,
        filter: String::new(),
        filter_focus: false,
        show_help: false,
        history_back: Vec::new(),
        history_forward: Vec::new(),
        notice: String::new(),
        mouse_x: 0.0,
        mouse_y: 0.0,
    });
    let ptr = Box::into_raw(app);
    let settings_ref = unsafe { &(*ptr).settings };

    let (x, y, ww, hh) = if settings_ref.remember_window && settings_ref.win_x != i32::MIN {
        (
            settings_ref.win_x,
            settings_ref.win_y,
            settings_ref.win_w.max(760),
            settings_ref.win_h.max(480),
        )
    } else {
        (CW_USEDEFAULT, CW_USEDEFAULT, 1120, 720)
    };

    let hwnd = unsafe {
        CreateWindowExW(
            Default::default(),
            w!("AnalizadorWnd"),
            w!("Diskora"),
            WS_OVERLAPPEDWINDOW | WS_VISIBLE,
            x,
            y,
            ww,
            hh,
            None,
            None,
            Some(instance.into()),
            Some(ptr as *const c_void),
        )?
    };

    unsafe {
        if let Some(icon) = icon {
            SendMessageW(hwnd, WM_SETICON, Some(WPARAM(ICON_BIG as usize)), Some(LPARAM(icon.0 as isize)));
            SendMessageW(hwnd, WM_SETICON, Some(WPARAM(ICON_SMALL as usize)), Some(LPARAM(icon.0 as isize)));
        }
        let _ = ShowWindow(hwnd, SW_SHOW);
        DragAcceptFiles(hwnd, true);
    }

    unsafe {
        let app = &mut *ptr;
        app.apply_titlebar();
        let start_path = start.or_else(|| {
            if app.settings.restore_last && !app.settings.last_path.is_empty() {
                Some(app.settings.last_path.clone())
            } else {
                None
            }
        });
        if let Some(path) = start_path {
            app.begin_scan(path);
        }
    }

    let mut msg = MSG::default();
    unsafe {
        while GetMessageW(&mut msg, None, 0, 0).into() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
    Ok(())
}

fn make_icon_font(dwrite: &IDWriteFactory, size: f32) -> windows::core::Result<IDWriteTextFormat> {
    let fluent = make_font_family(dwrite, w!("Segoe Fluent Icons"), size, false);
    if fluent.is_ok() {
        fluent
    } else {
        make_font_family(dwrite, w!("Segoe MDL2 Assets"), size, false)
    }
}

fn make_font(
    dwrite: &IDWriteFactory,
    size: f32,
    bold: bool,
) -> windows::core::Result<IDWriteTextFormat> {
    make_font_family(dwrite, w!("Segoe UI"), size, bold)
}

fn make_font_family(
    dwrite: &IDWriteFactory,
    family: PCWSTR,
    size: f32,
    bold: bool,
) -> windows::core::Result<IDWriteTextFormat> {
    let format = unsafe {
        dwrite.CreateTextFormat(
            family,
            None,
            if bold {
                DWRITE_FONT_WEIGHT_SEMI_BOLD
            } else {
                DWRITE_FONT_WEIGHT_NORMAL
            },
            DWRITE_FONT_STYLE_NORMAL,
            DWRITE_FONT_STRETCH_NORMAL,
            size,
            w!("es-es"),
        )?
    };
    unsafe {
        let _ = format.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP);
        let _ = format.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
    }
    Ok(format)
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if msg == WM_NCCREATE {
        let cs = &*(lparam.0 as *const CREATESTRUCTW);
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, cs.lpCreateParams as isize);
        let app = &mut *(cs.lpCreateParams as *mut App);
        app.hwnd = hwnd;
        app.dpi = GetDpiForWindow(hwnd).max(96);
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    }

    let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut App;
    if ptr.is_null() {
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    }
    let app = &mut *ptr;

    match msg {
        WM_ERASEBKGND => LRESULT(1),
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            let _ = BeginPaint(hwnd, &mut ps);
            app.paint();
            let _ = EndPaint(hwnd, &ps);
            LRESULT(0)
        }
        WM_SIZE => {
            app.resize();
            app.invalidate();
            LRESULT(0)
        }
        WM_DPICHANGED => {
            app.dpi = GetDpiForWindow(hwnd).max(96);
            if let Some(target) = &app.target {
                target.SetDpi(app.dpi as f32, app.dpi as f32);
            }
            let rect = &*(lparam.0 as *const RECT);
            let _ = SetWindowPos(
                hwnd,
                None,
                rect.left,
                rect.top,
                rect.right - rect.left,
                rect.bottom - rect.top,
                SWP_NOZORDER | SWP_NOACTIVATE,
            );
            app.invalidate();
            LRESULT(0)
        }
        WM_GETMINMAXINFO => {
            let info = &mut *(lparam.0 as *mut MINMAXINFO);
            info.ptMinTrackSize.x = app.px(760);
            info.ptMinTrackSize.y = app.px(480);
            LRESULT(0)
        }
        WM_TIMER => {
            if wparam.0 == TIMER_SCAN {
                app.on_tick();
            }
            LRESULT(0)
        }
        WM_MOUSEMOVE => {
            let (x, y) = app.dip_from_lparam(lparam);
            if app.dragging_split {
                let width = app.client_dip().0;
                app.split = ((x / width).clamp(0.28, 0.62) * 1000.0).round() / 1000.0;
                app.settings.split = app.split;
                app.invalidate();
            } else {
                app.mouse_x = x;
                app.mouse_y = y;
                let hit = app.hit_test(x, y);
                if !same_hit(app.hover, hit) {
                    app.hover = hit;
                    app.invalidate();
                }
                let mut tme = TRACKMOUSEEVENT {
                    cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                    dwFlags: TME_LEAVE,
                    hwndTrack: hwnd,
                    dwHoverTime: 0,
                };
                let _ = TrackMouseEvent(&mut tme);
            }
            LRESULT(0)
        }
        WM_MOUSELEAVE => {
            app.hover = Hit::None;
            app.mouse_x = -1.0;
            app.mouse_y = -1.0;
            app.invalidate();
            LRESULT(0)
        }
        WM_LBUTTONDOWN => {
            let (x, y) = app.dip_from_lparam(lparam);
            app.on_click(x, y, false);
            LRESULT(0)
        }
        WM_LBUTTONDBLCLK => {
            let (x, y) = app.dip_from_lparam(lparam);
            app.on_click(x, y, true);
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            if app.dragging_split {
                app.dragging_split = false;
                app.settings.split = app.split;
                app.settings.save();
                let _ = ReleaseCapture();
            }
            LRESULT(0)
        }
        WM_CAPTURECHANGED => {
            app.dragging_split = false;
            LRESULT(0)
        }
        WM_RBUTTONUP => {
            let (x, y) = app.dip_from_lparam(lparam);
            app.on_right_click(x, y);
            LRESULT(0)
        }
        WM_MOUSEWHEEL => {
            let delta = ((wparam.0 >> 16) as i16) as f32;
            if app.view == View::Settings {
                let max = app.settings_scroll_max();
                app.settings_scroll = (app.settings_scroll - delta / 120.0 * 48.0).clamp(0.0, max);
            } else {
                app.scroll = (app.scroll - delta / 120.0 * app.row_h() * 3.0).max(0.0);
                app.clamp_scroll();
            }
            app.invalidate();
            LRESULT(0)
        }
        WM_KEYDOWN => {
            app.on_key(wparam.0 as u32);
            LRESULT(0)
        }
        WM_CHAR => {
            app.on_char(wparam.0 as u32);
            LRESULT(0)
        }
        WM_DROPFILES => {
            app.on_drop(HDROP(wparam.0 as *mut c_void));
            LRESULT(0)
        }
        WM_COMMAND => {
            app.on_command(wparam.0 & 0xFFFF);
            LRESULT(0)
        }
        WM_DESTROY => {
            app.persist_window();
            if let Some(scan) = &app.scan {
                scan.progress
                    .cancel
                    .store(true, std::sync::atomic::Ordering::Relaxed);
            }
            PostQuitMessage(0);
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

impl App {
    fn px(&self, dip: i32) -> i32 {
        (dip as f32 * self.dpi as f32 / 96.0).round() as i32
    }

    fn dip(&self, px: i32) -> f32 {
        px as f32 * 96.0 / self.dpi as f32
    }

    fn dip_from_lparam(&self, lparam: LPARAM) -> (f32, f32) {
        let x = (lparam.0 as u32 & 0xFFFF) as i16 as i32;
        let y = ((lparam.0 as u32 >> 16) & 0xFFFF) as i16 as i32;
        (self.dip(x), self.dip(y))
    }

    fn client_dip(&self) -> (f32, f32) {
        let mut rc = RECT::default();
        unsafe {
            let _ = GetClientRect(self.hwnd, &mut rc);
        }
        (self.dip(rc.right - rc.left), self.dip(rc.bottom - rc.top))
    }

    fn invalidate(&self) {
        unsafe {
            let _ = InvalidateRect(Some(self.hwnd), None, false);
        }
    }

    fn row_h(&self) -> f32 {
        self.settings.row_h()
    }

    fn pal(&self) -> &crate::settings::Palette {
        &self.settings.palette
    }

    fn fmt_size(&self, bytes: u64) -> String {
        format_size_base(bytes, self.settings.size_unit())
    }

    fn apply_titlebar(&self) {
        let dark = !matches!(
            self.settings.resolved_theme(),
            ThemeKind::Light | ThemeKind::Sand
        );
        unsafe {
            let value = BOOL(if dark { 1 } else { 0 });
            let _ = DwmSetWindowAttribute(
                self.hwnd,
                DWMWA_USE_IMMERSIVE_DARK_MODE,
                &value as *const _ as *const c_void,
                std::mem::size_of_val(&value) as u32,
            );
        }
    }

    fn rebuild_fonts(&mut self) {
        if let (Ok(font), Ok(small), Ok(bold)) = (
            make_font(&self.dwrite, self.settings.font_size, false),
            make_font(&self.dwrite, (self.settings.font_size - 1.5).max(10.0), false),
            make_font(&self.dwrite, self.settings.font_size, true),
        ) {
            self.font = font;
            self.font_small = small;
            self.font_bold = bold;
        }
    }

    fn persist_window(&mut self) {
        if self.settings.remember_window {
            let mut rc = RECT::default();
            unsafe {
                let _ = GetWindowRect(self.hwnd, &mut rc);
            }
            self.settings.win_x = rc.left;
            self.settings.win_y = rc.top;
            self.settings.win_w = rc.right - rc.left;
            self.settings.win_h = rc.bottom - rc.top;
        }
        self.settings.split = self.split;
        if let Some(scan) = &self.scan {
            if let Ok(tree) = scan.tree.lock() {
                self.settings.last_path = tree.root_path.clone();
            }
        }
        self.settings.save();
    }

    fn resize(&mut self) {
        if let Some(target) = &self.target {
            let mut rc = RECT::default();
            unsafe {
                let _ = GetClientRect(self.hwnd, &mut rc);
            }
            let size = windows::Win32::Graphics::Direct2D::Common::D2D_SIZE_U {
                width: (rc.right - rc.left).max(1) as u32,
                height: (rc.bottom - rc.top).max(1) as u32,
            };
            if unsafe { target.Resize(&size) }.is_err() {
                self.target = None;
                self.brush = None;
            }
        }
    }

    fn ensure_target(&mut self) -> bool {
        if self.target.is_some() && self.brush.is_some() {
            return true;
        }
        let mut rc = RECT::default();
        unsafe {
            let _ = GetClientRect(self.hwnd, &mut rc);
        }
        let props = D2D1_RENDER_TARGET_PROPERTIES {
            r#type: D2D1_RENDER_TARGET_TYPE_SOFTWARE,
            pixelFormat: D2D1_PIXEL_FORMAT {
                format: DXGI_FORMAT_UNKNOWN,
                alphaMode: D2D1_ALPHA_MODE_UNKNOWN,
            },
            dpiX: self.dpi as f32,
            dpiY: self.dpi as f32,
            ..Default::default()
        };
        let hwnd_props = D2D1_HWND_RENDER_TARGET_PROPERTIES {
            hwnd: self.hwnd,
            pixelSize: windows::Win32::Graphics::Direct2D::Common::D2D_SIZE_U {
                width: (rc.right - rc.left).max(1) as u32,
                height: (rc.bottom - rc.top).max(1) as u32,
            },
            presentOptions: D2D1_PRESENT_OPTIONS_NONE,
        };
        let target = match unsafe { self.factory.CreateHwndRenderTarget(&props, &hwnd_props) } {
            Ok(t) => t,
            Err(_) => return false,
        };
        let brush = match unsafe { target.CreateSolidColorBrush(&rgb(0xffffff), None) } {
            Ok(b) => b,
            Err(_) => return false,
        };
        self.target = Some(target);
        self.brush = Some(brush);
        true
    }

    fn paint(&mut self) {
        if !self.ensure_target() {
            return;
        }
        self.rebuild_view();
        let target = self.target.clone().unwrap();
        let brush = self.brush.clone().unwrap();
        unsafe { target.BeginDraw() };
        unsafe { target.Clear(Some(&rgb(self.pal().bg))) };

        match self.view {
            View::Home => self.paint_home(&target, &brush),
            View::Scan => self.paint_scan(&target, &brush),
            View::Settings => self.paint_settings(&target, &brush),
        }

        match unsafe { target.EndDraw(None, None) } {
            Ok(()) => {}
            Err(e) if e.code() == D2DERR_RECREATE_TARGET => {
                self.target = None;
                self.brush = None;
            }
            Err(_) => {}
        }
    }

    fn rebuild_view(&mut self) {
        let (w, h) = self.client_dip();
        if self.view != View::Scan {
            self.layout = empty_layout();
            self.rows.clear();
            self.tiles.clear();
            return;
        }

        let toolbar_h = if self.settings.compact_window { 34.0 } else { 40.0 };
        let crumb_h = 26.0;
        let header_h = 22.0;
        let types_h = if self.settings.show_types { 26.0 } else { 0.0 };
        let status_h = 24.0;
        let show_map = self.settings.show_map;
        let split_x = if show_map {
            (w * self.split).round()
        } else {
            w
        };
        self.layout = Layout {
            toolbar: TRect {
                x: 0.0,
                y: 0.0,
                w,
                h: toolbar_h,
            },
            crumbs: TRect {
                x: 0.0,
                y: toolbar_h,
                w,
                h: crumb_h,
            },
            header: TRect {
                x: 0.0,
                y: toolbar_h + crumb_h,
                w: split_x,
                h: header_h,
            },
            list: TRect {
                x: 0.0,
                y: toolbar_h + crumb_h + header_h,
                w: split_x,
                h: (h - toolbar_h - crumb_h - header_h - types_h - status_h).max(0.0),
            },
            map: TRect {
                x: split_x + 4.0,
                y: toolbar_h + crumb_h + 4.0,
                w: (w - split_x - 8.0).max(0.0),
                h: (h - toolbar_h - crumb_h - types_h - status_h - 8.0).max(0.0),
            },
            types: TRect {
                x: 0.0,
                y: h - types_h - status_h,
                w,
                h: types_h,
            },
            status: TRect {
                x: 0.0,
                y: h - status_h,
                w,
                h: status_h,
            },
            split_x,
        };

        self.rows.clear();
        if let Some(scan) = &self.scan {
            if let Ok(tree) = scan.tree.lock() {
                if self.current as usize >= tree.nodes.len() {
                    self.current = 0;
                }
                self.rows = match self.tab {
                    Tab::Folders => tree.children_sorted(self.current),
                    Tab::Files => largest_files(&tree, self.current, 250),
                };
                if !self.filter.is_empty() {
                    let needle = self.filter.to_lowercase();
                    self.rows
                        .retain(|&id| tree.node(id).name.to_lowercase().contains(&needle));
                }
            }
        }
        self.clamp_scroll();

        self.tiles.clear();
        if show_map && self.tab == Tab::Folders {
            if let Some(scan) = &self.scan {
                if let Ok(tree) = scan.tree.lock() {
                    let items: Vec<(u32, u64)> = self
                        .rows
                        .iter()
                        .map(|&id| (id, tree.node(id).size))
                        .collect();
                    self.tiles = layout(&items, self.layout.map);
                }
            }
        }
    }

    fn clamp_scroll(&mut self) {
        let content = self.rows.len() as f32 * self.row_h();
        let max = (content - self.layout.list.h).max(0.0);
        if self.scroll > max {
            self.scroll = max;
        }
    }

    fn paint_home(&self, target: &ID2D1HwndRenderTarget, brush: &ID2D1SolidColorBrush) {
        let (w, h) = self.client_dip();
        let p = self.pal();
        fill(target, brush, TRect { x: 0.0, y: 0.0, w, h: 56.0 }, p.chrome);
        fill_round(
            target,
            brush,
            TRect {
                x: 16.0,
                y: 14.0,
                w: 22.0,
                h: 22.0,
            },
            4.0,
            p.accent,
        );
        text(
            target,
            brush,
            &self.font_bold,
            "Diskora",
            TRect {
                x: 46.0,
                y: 10.0,
                w: 240.0,
                h: 22.0,
            },
            p.text,
            Align::Left,
        );
        text(
            target,
            brush,
            &self.font_small,
            "Qué está ocupando el disco",
            TRect {
                x: 46.0,
                y: 30.0,
                w: 320.0,
                h: 18.0,
            },
            p.muted,
            Align::Left,
        );
        self.tool_button(
            target,
            brush,
            TRect {
                x: w - 108.0,
                y: 16.0,
                w: 92.0,
                h: 24.0,
            },
            "\u{E713}",
            "Ajustes",
            matches!(self.hover, Hit::Settings),
        );

        let mut y = 76.0;
        text(
            target,
            brush,
            &self.font_small,
            "UNIDADES",
            TRect {
                x: 16.0,
                y,
                w: 200.0,
                h: 18.0,
            },
            p.muted,
            Align::Left,
        );
        y += 24.0;
        for (i, drive) in self.drives.iter().enumerate() {
            let row = TRect {
                x: 16.0,
                y,
                w: w - 32.0,
                h: 62.0,
            };
            let hover = matches!(self.hover, Hit::Drive(idx) if idx == i);
            fill_round(
                target,
                brush,
                row,
                8.0,
                if hover { p.hover } else { p.panel },
            );
            if self.settings.show_icons {
                self.icon(
                    target,
                    brush,
                    "\u{EDA2}",
                    TRect {
                        x: row.x + 12.0,
                        y: row.y + 16.0,
                        w: 22.0,
                        h: 22.0,
                    },
                    p.accent,
                );
            }
            fill(
                target,
                brush,
                TRect {
                    x: row.x,
                    y: row.y + 10.0,
                    w: 3.0,
                    h: 42.0,
                },
                p.accent,
            );
            let title = if drive.label.is_empty() {
                format!("{}  {}", drive.root, drive.kind)
            } else {
                format!("{}  {}", drive.root, drive.label)
            };
            text(
                target,
                brush,
                &self.font_bold,
                &title,
                TRect {
                    x: row.x + if self.settings.show_icons { 40.0 } else { 14.0 },
                    y: row.y + 8.0,
                    w: row.w - 180.0,
                    h: 20.0,
                },
                p.text,
                Align::Left,
            );
            text(
                target,
                brush,
                &self.font_small,
                &format!(
                    "{} usados · {} libres · {}",
                    self.fmt_size(drive.used()),
                    self.fmt_size(drive.free),
                    self.fmt_size(drive.total)
                ),
                TRect {
                    x: row.x + 14.0,
                    y: row.y + 30.0,
                    w: row.w - 28.0,
                    h: 16.0,
                },
                p.muted,
                Align::Left,
            );
            let bar = TRect {
                x: row.x + 14.0,
                y: row.y + 50.0,
                w: row.w - 28.0,
                h: 5.0,
            };
            fill_round(target, brush, bar, 2.0, p.bar_track);
            let used_w = if drive.total > 0 {
                bar.w * (drive.used() as f32 / drive.total as f32)
            } else {
                0.0
            };
            fill_round(
                target,
                brush,
                TRect {
                    x: bar.x,
                    y: bar.y,
                    w: used_w,
                    h: bar.h,
                },
                2.0,
                if drive.free < drive.total / 10 {
                    p.danger
                } else {
                    p.accent
                },
            );
            y += 72.0;
        }

        if !self.settings.last_path.is_empty() {
            let row = TRect {
                x: 16.0,
                y: y + 8.0,
                w: w - 32.0,
                h: 36.0,
            };
            fill_round(
                target,
                brush,
                row,
                8.0,
                if matches!(self.hover, Hit::LastPath) {
                    p.hover
                } else {
                    p.panel
                },
            );
            text(
                target,
                brush,
                &self.font_small,
                &format!("Último análisis: {}", self.settings.last_path),
                TRect {
                    x: row.x + 12.0,
                    y: row.y,
                    w: row.w - 24.0,
                    h: row.h,
                },
                p.text2,
                Align::Left,
            );
        }

        text(
            target,
            brush,
            &self.font_small,
            "Pulsa una unidad, o arrastra una carpeta. F1 muestra los atajos.",
            TRect {
                x: 16.0,
                y: h - 28.0,
                w: w - 32.0,
                h: 18.0,
            },
            p.muted,
            Align::Left,
        );
    }

    fn paint_scan(&self, target: &ID2D1HwndRenderTarget, brush: &ID2D1SolidColorBrush) {
        let (w, _) = self.client_dip();
        let p = self.pal();
        let row_h = self.row_h();
        fill(target, brush, self.layout.toolbar, p.chrome);
        for (hit, rect, icon, label, active) in self.toolbar_buttons() {
            self.tool_button(target, brush, rect, icon, label, active || same_hit(self.hover, hit));
        }

        fill(target, brush, self.layout.crumbs, p.bg);
        let path_rect = TRect {
            x: 8.0,
            y: self.layout.crumbs.y + 2.0,
            w: w - 16.0,
            h: self.layout.crumbs.h - 4.0,
        };
        if self.path_focus || self.filter_focus {
            fill_round(
                target,
                brush,
                path_rect,
                6.0,
                if self.path_focus { p.select } else { p.panel },
            );
            stroke_round(target, brush, path_rect, 6.0, p.focus);
        } else if matches!(self.hover, Hit::PathBar) {
            fill_round(target, brush, path_rect, 6.0, p.hover);
        }
        if self.filter_focus || !self.filter.is_empty() {
            let label = format!("Filtro: {}{}", self.filter, if self.filter_focus { "▌" } else { "" });
            text(
                target,
                brush,
                &self.font_small,
                &label,
                TRect {
                    x: 14.0,
                    y: self.layout.crumbs.y,
                    w: w - 28.0,
                    h: self.layout.crumbs.h,
                },
                p.text,
                Align::Left,
            );
        } else if self.path_focus {
            let shown = if self.path_select_all {
                format!("[{}]", self.path_text)
            } else {
                format!("{}▌", self.path_text)
            };
            text(
                target,
                brush,
                &self.font_small,
                &shown,
                TRect {
                    x: 14.0,
                    y: self.layout.crumbs.y,
                    w: w - 28.0,
                    h: self.layout.crumbs.h,
                },
                p.text,
                Align::Left,
            );
        } else if let Some(scan) = &self.scan {
            if let Ok(tree) = scan.tree.lock() {
                let crumbs = crumb_list(&tree, self.current);
                let mut x = 12.0;
                for (i, (id, label)) in crumbs.iter().enumerate() {
                    if i > 0 {
                        text(
                            target,
                            brush,
                            &self.font_small,
                            "›",
                            TRect {
                                x,
                                y: self.layout.crumbs.y,
                                w: 12.0,
                                h: self.layout.crumbs.h,
                            },
                            p.muted,
                            Align::Left,
                        );
                        x += 12.0;
                    }
                    let tw = (label.len() as f32 * 6.6 + 8.0).min(220.0);
                    let hot = id.is_some_and(|cid| matches!(self.hover, Hit::Crumb(h) if h == cid));
                    text(
                        target,
                        brush,
                        &self.font_small,
                        label,
                        TRect {
                            x,
                            y: self.layout.crumbs.y,
                            w: tw,
                            h: self.layout.crumbs.h,
                        },
                        if hot { p.accent } else { p.text2 },
                        Align::Left,
                    );
                    x += tw;
                    if x > w - 20.0 {
                        break;
                    }
                }
            }
        }

        fill(target, brush, self.layout.header, p.chrome);
        text(target, brush, &self.font_small, "Nombre", TRect { x: 10.0, y: self.layout.header.y, w: self.layout.list.w - 210.0, h: 22.0 }, p.muted, Align::Left);
        text(target, brush, &self.font_small, "Tamaño", TRect { x: self.layout.list.w - 196.0, y: self.layout.header.y, w: 80.0, h: 22.0 }, p.muted, Align::Right);
        if self.settings.show_percent {
            text(target, brush, &self.font_small, "%", TRect { x: self.layout.list.w - 108.0, y: self.layout.header.y, w: 44.0, h: 22.0 }, p.muted, Align::Right);
        }
        if self.settings.show_counts {
            text(target, brush, &self.font_small, "Elem.", TRect { x: self.layout.list.w - 60.0, y: self.layout.header.y, w: 50.0, h: 22.0 }, p.muted, Align::Right);
        }

        unsafe {
            target.PushAxisAlignedClip(&d2d(self.layout.list), D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
        }
        if let Some(scan) = &self.scan {
            if let Ok(tree) = scan.tree.lock() {
                let parent_size = tree.node(self.current).size.max(1);
                let first = (self.scroll / row_h).floor() as usize;
                let visible = (self.layout.list.h / row_h).ceil() as usize + 1;
                for i in first..self.rows.len().min(first + visible) {
                    let id = self.rows[i];
                    let node = tree.node(id);
                    let y = self.layout.list.y + i as f32 * row_h - self.scroll;
                    let row = TRect {
                        x: 0.0,
                        y,
                        w: self.layout.list.w,
                        h: row_h,
                    };
                    let selected = self.selected == Some(id);
                    let hover = matches!(self.hover, Hit::Row(rid) if rid == id);
                    let row_draw = TRect {
                        x: 4.0,
                        y: y + 1.0,
                        w: (self.layout.list.w - 8.0).max(0.0),
                        h: (row_h - 2.0).max(0.0),
                    };
                    if selected {
                        fill_round(target, brush, row_draw, 6.0, p.select);
                        stroke_round(target, brush, row_draw, 6.0, p.focus);
                    } else if hover {
                        fill_round(target, brush, row_draw, 6.0, p.hover);
                    } else if self.settings.alt_rows && i % 2 == 1 {
                        fill(target, brush, row, p.row_alt);
                    }
                    let name_x = if self.settings.show_icons { 28.0 } else { 10.0 };
                    if self.settings.show_icons {
                        self.icon(
                            target,
                            brush,
                            if node.is_dir { "\u{E8B7}" } else { "\u{E7C3}" },
                            TRect {
                                x: 8.0,
                                y,
                                w: 18.0,
                                h: row_h,
                            },
                            if node.is_dir { p.accent } else { p.muted },
                        );
                    }
                    let bar_w = (self.layout.list.w - 8.0) * (node.size as f32 / parent_size as f32);
                    fill(
                        target,
                        brush,
                        TRect {
                            x: 4.0,
                            y: y + row_h - 4.0,
                            w: bar_w.max(0.0),
                            h: 2.0,
                        },
                        p.bar,
                    );
                    let label = if node.is_dir {
                        format!("{}\\", node.name)
                    } else {
                        node.name.clone()
                    };
                    text(target, brush, &self.font, &label, TRect { x: name_x, y, w: self.layout.list.w - 214.0 - (name_x - 10.0), h: row_h }, p.text, Align::Left);
                    text(target, brush, &self.font_small, &self.fmt_size(node.size), TRect { x: self.layout.list.w - 196.0, y, w: 80.0, h: row_h }, p.text2, Align::Right);
                    if self.settings.show_percent {
                        text(target, brush, &self.font_small, &format_pct(node.size, tree.node(self.current).size), TRect { x: self.layout.list.w - 108.0, y, w: 44.0, h: row_h }, p.muted, Align::Right);
                    }
                    if self.settings.show_counts {
                        let extra = if node.is_dir {
                            format_count(node.files as u64)
                        } else {
                            String::new()
                        };
                        text(target, brush, &self.font_small, &extra, TRect { x: self.layout.list.w - 60.0, y, w: 50.0, h: row_h }, p.muted, Align::Right);
                    }
                }
            }
        }
        unsafe { target.PopAxisAlignedClip() };

        if self.settings.show_map {
            fill(
                target,
                brush,
                TRect {
                    x: self.layout.split_x,
                    y: self.layout.list.y - 22.0,
                    w: 4.0,
                    h: self.layout.list.h + 22.0,
                },
                p.chrome,
            );
        }

        if self.settings.show_map && self.tab == Tab::Folders {
            if let Some(scan) = &self.scan {
                if let Ok(tree) = scan.tree.lock() {
                    for tile in &self.tiles {
                        if tile.rect.w < 1.0 || tile.rect.h < 1.0 {
                            continue;
                        }
                        let node = tree.node(tile.id);
                        let (r, g, b) = color_for(&node.name, node.is_dir);
                        let selected = self.selected == Some(tile.id);
                        let hover = matches!(self.hover, Hit::Tile(id) if id == tile.id);
                        let color = (((r * 255.0) as u32) << 16)
                            | (((g * 255.0) as u32) << 8)
                            | ((b * 255.0) as u32);
                        fill(target, brush, tile.rect, color);
                        stroke(
                            target,
                            brush,
                            tile.rect,
                            if selected || hover { p.text } else { p.bg },
                        );
                        if tile.rect.w > 54.0 && tile.rect.h > 28.0 {
                            text(
                                target,
                                brush,
                                &self.font_small,
                                &node.name,
                                TRect {
                                    x: tile.rect.x + 4.0,
                                    y: tile.rect.y + 2.0,
                                    w: tile.rect.w - 8.0,
                                    h: 16.0,
                                },
                                0xf2f4f7,
                                Align::Left,
                            );
                            if tile.rect.h > 42.0 {
                                text(
                                    target,
                                    brush,
                                    &self.font_small,
                                    &self.fmt_size(node.size),
                                    TRect {
                                        x: tile.rect.x + 4.0,
                                        y: tile.rect.y + 16.0,
                                        w: tile.rect.w - 8.0,
                                        h: 16.0,
                                    },
                                    0xd5d8de,
                                    Align::Left,
                                );
                            }
                        }
                    }
                }
            }
        } else if self.tab == Tab::Files && self.settings.show_map {
            fill(target, brush, self.layout.map, p.chrome);
            text(
                target,
                brush,
                &self.font,
                "Los archivos más grandes de esta carpeta",
                TRect {
                    x: self.layout.map.x + 12.0,
                    y: self.layout.map.y + 12.0,
                    w: self.layout.map.w - 24.0,
                    h: 22.0,
                },
                p.muted,
                Align::Left,
            );
        }

        if self.settings.show_types {
            fill(target, brush, self.layout.types, p.chrome);
            if let Some(scan) = &self.scan {
                if let Ok(tree) = scan.tree.lock() {
                    let mut x = 10.0;
                    let total = tree.node(0).size.max(1);
                    for t in tree.types.iter().take(8) {
                        let label = format!(".{}  {}", t.ext, format_pct(t.size, total));
                        let tw = 18.0 + label.len() as f32 * 6.4;
                        if x + tw > w - 10.0 {
                            break;
                        }
                        text(
                            target,
                            brush,
                            &self.font_small,
                            &label,
                            TRect {
                                x,
                                y: self.layout.types.y,
                                w: tw,
                                h: self.layout.types.h,
                            },
                            p.muted,
                            Align::Left,
                        );
                        x += tw + 8.0;
                    }
                }
            }
        }

        if self.show_help {
            self.paint_help(target, brush);
        }

        fill(target, brush, self.layout.status, p.status);
        let status = if !self.notice.is_empty() {
            self.notice.clone()
        } else if self.path_focus {
            "Ruta activa: Enter abre el Explorador · Ctrl+Enter analiza · Esc cancela".into()
        } else {
            self.status_line()
        };
        text(
            target,
            brush,
            &self.font_small,
            &status,
            TRect {
                x: 10.0,
                y: self.layout.status.y,
                w: w - 20.0,
                h: self.layout.status.h,
            },
            p.muted,
            Align::Left,
        );
    }

    fn settings_scroll_max(&self) -> f32 {
        let h = self.client_dip().1;
        let extra = if self.color_pick.is_some() { 30.0 } else { 0.0 };
        (520.0 + extra - h).max(0.0)
    }

    fn paint_settings(&self, target: &ID2D1HwndRenderTarget, brush: &ID2D1SolidColorBrush) {
        let (w, h) = self.client_dip();
        let p = self.pal();
        fill(target, brush, TRect { x: 0.0, y: 0.0, w, h: 48.0 }, p.chrome);
        text(
            target,
            brush,
            &self.font_bold,
            "Ajustes",
            TRect { x: 16.0, y: 12.0, w: 200.0, h: 24.0 },
            p.text,
            Align::Left,
        );
        self.button(
            target,
            brush,
            TRect { x: w - 96.0, y: 12.0, w: 80.0, h: 24.0 },
            "Cerrar",
            matches!(self.hover, Hit::CloseSettings),
        );

        let pages = ["Apariencia", "Colores", "Barra", "Análisis", "Ventana"];
        let mut tx = 16.0;
        for (i, label) in pages.iter().enumerate() {
            self.button(
                target,
                brush,
                TRect { x: tx, y: 54.0, w: 92.0, h: 26.0 },
                label,
                self.settings_page == i as u8 || matches!(self.hover, Hit::SettingsPage(p) if p == i as u8),
            );
            tx += 98.0;
        }

        unsafe {
            target.PushAxisAlignedClip(
                &d2d(TRect { x: 0.0, y: 88.0, w, h: (h - 88.0).max(0.0) }),
                D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
            );
        }
        let mut y = 96.0 - self.settings_scroll;
        match self.settings_page {
            0 => {
                y = self.section(target, brush, y, "TEMA");
                y = self.theme_row(target, brush, y);
                y = self.toggle_row(target, brush, y, "Usar el color de acento de Windows", self.settings.use_windows_accent, Hit::ToggleWinAccent);
                y = self.section(target, brush, y, "ACENTO");
                let mut ax = 200.0;
                for color in ACCENTS {
                    fill_round(target, brush, TRect { x: ax, y, w: 22.0, h: 22.0 }, 6.0, color);
                    if self.settings.palette.accent == color {
                        stroke_round(target, brush, TRect { x: ax, y, w: 22.0, h: 22.0 }, 6.0, p.focus);
                    }
                    ax += 28.0;
                }
                y += 32.0;
                y = self.choice_row(
                    target,
                    brush,
                    y,
                    "Densidad",
                    &[
                        ("Compacta", self.settings.density == Density::Compact),
                        ("Normal", self.settings.density == Density::Normal),
                    ],
                );
                y = self.step_row(target, brush, y, "Tamaño de letra", &format!("{:.0}", self.settings.font_size));
                y = self.toggle_row(target, brush, y, "Ventana compacta", self.settings.compact_window, Hit::ToggleCompact);
                y = self.toggle_row(target, brush, y, "Iconos en la lista", self.settings.show_icons, Hit::ToggleIcons);
            }
            1 => {
                y = self.section(target, brush, y, "COLORES");
                y = self.color_row(target, brush, y, "Fondo", ColorSlot::Bg, p.bg);
                y = self.color_row(target, brush, y, "Barras", ColorSlot::Chrome, p.chrome);
                y = self.color_row(target, brush, y, "Paneles", ColorSlot::Panel, p.panel);
                y = self.color_row(target, brush, y, "Texto", ColorSlot::Text, p.text);
                y = self.color_row(target, brush, y, "Texto suave", ColorSlot::Muted, p.muted);
                y = self.color_row(target, brush, y, "Acento", ColorSlot::Accent, p.accent);
                y = self.color_row(target, brush, y, "Foco", ColorSlot::Focus, p.focus);
                y = self.color_row(target, brush, y, "Selección", ColorSlot::Select, p.select);
                y = self.color_row(target, brush, y, "Al pasar", ColorSlot::Hover, p.hover);
                if let Some(slot) = self.color_pick {
                    y = self.swatch_row(target, brush, y, slot);
                }
            }
            2 => {
                y = self.section(target, brush, y, "BARRA DE HERRAMIENTAS");
                y = self.choice_row(
                    target,
                    brush,
                    y,
                    "Botones",
                    &[
                        ("Iconos", self.settings.toolbar == ToolbarStyle::Icons),
                        ("Texto", self.settings.toolbar == ToolbarStyle::Text),
                        ("Ambos", self.settings.toolbar == ToolbarStyle::Both),
                    ],
                );
                y = self.toggle_row(target, brush, y, "Mostrar mapa de bloques", self.settings.show_map, Hit::ToggleMap);
                y = self.toggle_row(target, brush, y, "Mostrar tipos de archivo", self.settings.show_types, Hit::ToggleTypes);
                y = self.toggle_row(target, brush, y, "Filas alternas", self.settings.alt_rows, Hit::ToggleAlt);
                y = self.toggle_row(target, brush, y, "Mostrar porcentaje", self.settings.show_percent, Hit::TogglePct);
                y = self.toggle_row(target, brush, y, "Mostrar número de elementos", self.settings.show_counts, Hit::ToggleCounts);
            }
            3 => {
                y = self.section(target, brush, y, "ANÁLISIS");
                y = self.choice_row(
                    target,
                    brush,
                    y,
                    "Unidades de tamaño",
                    &[
                        ("1024", self.settings.size_base == SizeBase::Binary),
                        ("1000", self.settings.size_base == SizeBase::Decimal),
                    ],
                );
                y = self.workers_row(target, brush, y);
                y = self.toggle_row(target, brush, y, "Omitir archivos y carpetas ocultos", self.settings.skip_hidden, Hit::ToggleHidden);
                y = self.toggle_row(target, brush, y, "Omitir archivos y carpetas de sistema", self.settings.skip_system, Hit::ToggleSystem);
                y = self.toggle_row(target, brush, y, "Confirmar antes de enviar a la papelera", self.settings.confirm_recycle, Hit::ToggleConfirm);
                y = self.toggle_row(target, brush, y, "Enter en la ruta abre el Explorador", self.settings.path_enter_explorer, Hit::TogglePathEnter);
            }
            _ => {
                y = self.section(target, brush, y, "VENTANA");
                y = self.toggle_row(target, brush, y, "Recordar tamaño y posición", self.settings.remember_window, Hit::ToggleRemember);
                y = self.toggle_row(target, brush, y, "Reabrir el último análisis", self.settings.restore_last, Hit::ToggleRestore);
                self.button(
                    target,
                    brush,
                    TRect { x: 16.0, y: y + 8.0, w: 140.0, h: 26.0 },
                    "Restablecer",
                    matches!(self.hover, Hit::Reset),
                );
            }
        }
        unsafe { target.PopAxisAlignedClip() };
        let _ = h;
    }

    fn section(&self, target: &ID2D1HwndRenderTarget, brush: &ID2D1SolidColorBrush, y: f32, title: &str) -> f32 {
        text(
            target,
            brush,
            &self.font_small,
            title,
            TRect { x: 16.0, y, w: 240.0, h: 18.0 },
            self.pal().muted,
            Align::Left,
        );
        y + 22.0
    }

    fn theme_row(&self, target: &ID2D1HwndRenderTarget, brush: &ID2D1SolidColorBrush, y: f32) -> f32 {
        let themes = [
            (ThemeKind::System, "Sistema"),
            (ThemeKind::Dark, "Oscuro"),
            (ThemeKind::Light, "Claro"),
            (ThemeKind::Oled, "OLED"),
            (ThemeKind::Midnight, "Noche"),
            (ThemeKind::Forest, "Bosque"),
            (ThemeKind::Sand, "Arena"),
        ];
        let mut x = 16.0;
        for (kind, label) in themes {
            self.button(
                target,
                brush,
                TRect { x, y, w: 72.0, h: 26.0 },
                label,
                self.settings.theme == kind || matches!(self.hover, Hit::Theme(k) if k == kind),
            );
            x += 78.0;
        }
        y + 32.0
    }

    fn color_row(
        &self,
        target: &ID2D1HwndRenderTarget,
        brush: &ID2D1SolidColorBrush,
        y: f32,
        label: &str,
        slot: ColorSlot,
        color: u32,
    ) -> f32 {
        text(target, brush, &self.font, label, TRect { x: 16.0, y, w: 160.0, h: 26.0 }, self.pal().text, Align::Left);
        let swatch = TRect { x: 200.0, y: y + 2.0, w: 44.0, h: 22.0 };
        fill_round(target, brush, swatch, 6.0, color);
        stroke_round(target, brush, swatch, 6.0, self.pal().focus);
        let active = matches!(self.color_pick, Some(s) if same_slot(s, slot));
        self.button(
            target,
            brush,
            TRect { x: 254.0, y, w: 118.0, h: 26.0 },
            if active { "Elige un color" } else { "Cambiar" },
            active,
        );
        y + 30.0
    }

    fn swatch_row(&self, target: &ID2D1HwndRenderTarget, brush: &ID2D1SolidColorBrush, y: f32, _slot: ColorSlot) -> f32 {
        for (i, color) in SWATCHES.iter().enumerate() {
            let x = 200.0 + (i as f32) * 28.0;
            fill_round(target, brush, TRect { x, y, w: 22.0, h: 22.0 }, 6.0, *color);
            stroke_round(target, brush, TRect { x, y, w: 22.0, h: 22.0 }, 6.0, self.pal().bar_track);
        }
        y + 30.0
    }

    fn choice_row(
        &self,
        target: &ID2D1HwndRenderTarget,
        brush: &ID2D1SolidColorBrush,
        y: f32,
        label: &str,
        choices: &[(&str, bool)],
    ) -> f32 {
        text(target, brush, &self.font, label, TRect { x: 16.0, y, w: 180.0, h: 26.0 }, self.pal().text, Align::Left);
        let mut x = 200.0;
        for (text_label, active) in choices {
            self.button(target, brush, TRect { x, y, w: 78.0, h: 26.0 }, text_label, *active);
            x += 84.0;
        }
        y + 32.0
    }

    fn step_row(&self, target: &ID2D1HwndRenderTarget, brush: &ID2D1SolidColorBrush, y: f32, label: &str, value: &str) -> f32 {
        text(target, brush, &self.font, label, TRect { x: 16.0, y, w: 180.0, h: 26.0 }, self.pal().text, Align::Left);
        self.button(target, brush, TRect { x: 200.0, y, w: 28.0, h: 26.0 }, "−", matches!(self.hover, Hit::FontDec));
        text(target, brush, &self.font, value, TRect { x: 232.0, y, w: 36.0, h: 26.0 }, self.pal().text, Align::Center);
        self.button(target, brush, TRect { x: 272.0, y, w: 28.0, h: 26.0 }, "+", matches!(self.hover, Hit::FontInc));
        y + 32.0
    }

    fn workers_row(&self, target: &ID2D1HwndRenderTarget, brush: &ID2D1SolidColorBrush, y: f32) -> f32 {
        text(target, brush, &self.font, "Hilos de escaneo", TRect { x: 16.0, y, w: 180.0, h: 26.0 }, self.pal().text, Align::Left);
        let opts = [(0, "Auto"), (2, "2"), (4, "4"), (8, "8"), (12, "12")];
        let mut x = 200.0;
        for (n, label) in opts {
            self.button(
                target,
                brush,
                TRect { x, y, w: 52.0, h: 26.0 },
                label,
                self.settings.workers == n || matches!(self.hover, Hit::Workers(v) if v == n),
            );
            x += 58.0;
        }
        y + 32.0
    }

    fn toggle_row(
        &self,
        target: &ID2D1HwndRenderTarget,
        brush: &ID2D1SolidColorBrush,
        y: f32,
        label: &str,
        on: bool,
        hit: Hit,
    ) -> f32 {
        text(target, brush, &self.font, label, TRect { x: 16.0, y, w: 420.0, h: 26.0 }, self.pal().text, Align::Left);
        self.button(
            target,
            brush,
            TRect { x: 460.0, y, w: 52.0, h: 26.0 },
            if on { "Sí" } else { "No" },
            on || same_hit(self.hover, hit),
        );
        y + 30.0
    }

    fn button(
        &self,
        target: &ID2D1HwndRenderTarget,
        brush: &ID2D1SolidColorBrush,
        rect: TRect,
        label: &str,
        active: bool,
    ) {
        let hot = rect.contains(self.mouse_x, self.mouse_y);
        fill_round(
            target,
            brush,
            rect,
            6.0,
            if active {
                self.pal().select
            } else if hot {
                self.pal().hover
            } else {
                self.pal().button
            },
        );
        stroke_round(
            target,
            brush,
            rect,
            6.0,
            if active { self.pal().focus } else { self.pal().bar_track },
        );
        let pad = if rect.w >= 64.0 { 8.0 } else { 2.0 };
        text(
            target,
            brush,
            &self.font_small,
            label,
            TRect {
                x: rect.x + pad,
                y: rect.y,
                w: (rect.w - pad * 2.0).max(0.0),
                h: rect.h,
            },
            self.pal().text,
            Align::Center,
        );
    }

    fn icon(
        &self,
        target: &ID2D1HwndRenderTarget,
        brush: &ID2D1SolidColorBrush,
        glyph: &str,
        rect: TRect,
        color: u32,
    ) {
        text(target, brush, &self.font_icon, glyph, rect, color, Align::Center);
    }

    fn tool_button(
        &self,
        target: &ID2D1HwndRenderTarget,
        brush: &ID2D1SolidColorBrush,
        rect: TRect,
        icon: &str,
        label: &str,
        active: bool,
    ) {
        let hot = rect.contains(self.mouse_x, self.mouse_y);
        fill_round(
            target,
            brush,
            rect,
            6.0,
            if active {
                self.pal().select
            } else if hot {
                self.pal().hover
            } else {
                self.pal().button
            },
        );
        stroke_round(
            target,
            brush,
            rect,
            6.0,
            if active { self.pal().focus } else { self.pal().bar_track },
        );
        match self.settings.toolbar {
            ToolbarStyle::Icons => self.icon(target, brush, icon, rect, self.pal().text),
            ToolbarStyle::Text => {
                text(target, brush, &self.font_small, label, rect, self.pal().text, Align::Center)
            }
            ToolbarStyle::Both => {
                self.icon(
                    target,
                    brush,
                    icon,
                    TRect {
                        x: rect.x + 6.0,
                        y: rect.y,
                        w: 18.0,
                        h: rect.h,
                    },
                    self.pal().text,
                );
                text(
                    target,
                    brush,
                    &self.font_small,
                    label,
                    TRect {
                        x: rect.x + 24.0,
                        y: rect.y,
                        w: (rect.w - 30.0).max(0.0),
                        h: rect.h,
                    },
                    self.pal().text,
                    Align::Center,
                );
            }
        }
    }

    fn toolbar_buttons(&self) -> Vec<(Hit, TRect, &'static str, &'static str, bool)> {
        let w = self.client_dip().0;
        let y = if self.settings.compact_window { 5.0 } else { 8.0 };
        let h = 24.0;
        let scanning = self
            .scan
            .as_ref()
            .map(|s| !s.progress.done.load(std::sync::atomic::Ordering::Acquire))
            .unwrap_or(false);
        let width = |label: &str| match self.settings.toolbar {
            ToolbarStyle::Icons => 32.0,
            ToolbarStyle::Text => (label.len() as f32 * 7.2 + 16.0).max(56.0),
            ToolbarStyle::Both => (label.len() as f32 * 7.0 + 38.0).max(72.0),
        };
        let mut out = Vec::new();
        let mut x = 8.0;
        let left = [
            (Hit::Home, "\u{E80F}", "Unidades", false),
            (Hit::Back, "\u{E72B}", "Atrás", false),
            if scanning {
                (Hit::Stop, "\u{E71A}", "Detener", false)
            } else {
                (Hit::Rescan, "\u{E72C}", "Reescanear", false)
            },
        ];
        for (hit, icon, label, active) in left {
            let bw = width(label);
            out.push((hit, TRect { x, y, w: bw, h }, icon, label, active));
            x += bw + 6.0;
        }
        let right = [
            (
                Hit::TabFiles,
                "\u{E8CB}",
                "Más grandes",
                self.tab == Tab::Files,
            ),
            (
                Hit::TabFolders,
                "\u{E8B7}",
                "Carpetas",
                self.tab == Tab::Folders,
            ),
            (Hit::Settings, "\u{E713}", "Ajustes", false),
        ];
        let mut rx = w - 8.0;
        for (hit, icon, label, active) in right {
            let bw = width(label);
            rx -= bw;
            out.push((hit, TRect { x: rx, y, w: bw, h }, icon, label, active));
            rx -= 6.0;
        }
        out
    }

    fn status_line(&self) -> String {
        let Some(scan) = &self.scan else {
            return String::new();
        };
        let files = scan.progress.files.load(std::sync::atomic::Ordering::Relaxed);
        let dirs = scan.progress.dirs.load(std::sync::atomic::Ordering::Relaxed);
        let bytes = scan.progress.bytes.load(std::sync::atomic::Ordering::Relaxed);
        let errors = scan.progress.errors.load(std::sync::atomic::Ordering::Relaxed);
        let elapsed = scan.progress.started.elapsed().as_secs_f64();
        let done = scan.progress.done.load(std::sync::atomic::Ordering::Acquire);
        let current = scan
            .progress
            .current
            .lock()
            .map(|s| s.clone())
            .unwrap_or_default();
        if done {
            format!(
                "{} archivos · {} carpetas · {} · {} · {} sin acceso",
                format_count(files),
                format_count(dirs),
                self.fmt_size(bytes),
                format_duration(elapsed),
                format_count(errors)
            )
        } else {
            format!(
                "Escaneando…  {} archivos · {} · {}  ·  {}",
                format_count(files),
                self.fmt_size(bytes),
                format_duration(elapsed),
                current
            )
        }
    }

    fn hit_test(&self, x: f32, y: f32) -> Hit {
        if self.view == View::Settings {
            return self.hit_settings(x, y);
        }
        if self.view == View::Home {
            let w = self.client_dip().0;
            if (TRect { x: w - 108.0, y: 16.0, w: 92.0, h: 24.0 }).contains(x, y) {
                return Hit::Settings;
            }
            let mut row_y = 100.0;
            for i in 0..self.drives.len() {
                let row = TRect {
                    x: 16.0,
                    y: row_y,
                    w: w - 32.0,
                    h: 62.0,
                };
                if row.contains(x, y) {
                    return Hit::Drive(i);
                }
                row_y += 72.0;
            }
            if !self.settings.last_path.is_empty()
                && (TRect {
                    x: 16.0,
                    y: row_y + 8.0,
                    w: w - 32.0,
                    h: 36.0,
                })
                .contains(x, y)
            {
                return Hit::LastPath;
            }
            return Hit::None;
        }

        for (hit, rect, _, _, _) in self.toolbar_buttons() {
            if rect.contains(x, y) {
                return hit;
            }
        }
        if self.layout.crumbs.contains(x, y) {
            if !self.path_focus && !self.filter_focus {
                if let Some(id) = self.crumb_at(x) {
                    return Hit::Crumb(id);
                }
            }
            return Hit::PathBar;
        }
        if self.settings.show_map
            && (x - self.layout.split_x).abs() <= 4.0
            && y >= self.layout.header.y
            && y <= self.layout.list.y + self.layout.list.h
        {
            return Hit::Splitter;
        }
        if self.layout.list.contains(x, y) {
            let idx = ((y - self.layout.list.y + self.scroll) / self.row_h()).floor() as usize;
            if let Some(&id) = self.rows.get(idx) {
                return Hit::Row(id);
            }
        }
        if self.settings.show_map && self.tab == Tab::Folders {
            for tile in self.tiles.iter().rev() {
                if tile.rect.contains(x, y) {
                    return Hit::Tile(tile.id);
                }
            }
        }
        Hit::None
    }

    fn hit_settings(&self, x: f32, y: f32) -> Hit {
        let w = self.client_dip().0;
        if (TRect { x: w - 96.0, y: 12.0, w: 80.0, h: 24.0 }).contains(x, y) {
            return Hit::CloseSettings;
        }
        let mut tx = 16.0;
        for i in 0..5u8 {
            if (TRect { x: tx, y: 54.0, w: 92.0, h: 26.0 }).contains(x, y) {
                return Hit::SettingsPage(i);
            }
            tx += 98.0;
        }
        if y < 88.0 {
            return Hit::None;
        }
        let y = y + self.settings_scroll;
        let mut y0 = 118.0;
        match self.settings_page {
            0 => {
                let themes = [
                    ThemeKind::System,
                    ThemeKind::Dark,
                    ThemeKind::Light,
                    ThemeKind::Oled,
                    ThemeKind::Midnight,
                    ThemeKind::Forest,
                    ThemeKind::Sand,
                ];
                let mut theme_x = 16.0;
                for kind in themes {
                    if (TRect { x: theme_x, y: y0, w: 72.0, h: 26.0 }).contains(x, y) {
                        return Hit::Theme(kind);
                    }
                    theme_x += 78.0;
                }
                y0 += 32.0;
                if (TRect { x: 460.0, y: y0, w: 52.0, h: 26.0 }).contains(x, y) {
                    return Hit::ToggleWinAccent;
                }
                y0 += 30.0 + 22.0;
                let mut ax = 200.0;
                for color in ACCENTS {
                    if (TRect { x: ax, y: y0, w: 22.0, h: 22.0 }).contains(x, y) {
                        return Hit::Accent(color);
                    }
                    ax += 28.0;
                }
                y0 += 32.0;
                if (TRect { x: 200.0, y: y0, w: 78.0, h: 26.0 }).contains(x, y) {
                    return Hit::Density(Density::Compact);
                }
                if (TRect { x: 284.0, y: y0, w: 78.0, h: 26.0 }).contains(x, y) {
                    return Hit::Density(Density::Normal);
                }
                y0 += 32.0;
                if (TRect { x: 200.0, y: y0, w: 28.0, h: 26.0 }).contains(x, y) {
                    return Hit::FontDec;
                }
                if (TRect { x: 272.0, y: y0, w: 28.0, h: 26.0 }).contains(x, y) {
                    return Hit::FontInc;
                }
                y0 += 32.0;
                if (TRect { x: 460.0, y: y0, w: 52.0, h: 26.0 }).contains(x, y) {
                    return Hit::ToggleCompact;
                }
                y0 += 30.0;
                if (TRect { x: 460.0, y: y0, w: 52.0, h: 26.0 }).contains(x, y) {
                    return Hit::ToggleIcons;
                }
            }
            1 => {
                let slots = [
                    ColorSlot::Bg,
                    ColorSlot::Chrome,
                    ColorSlot::Panel,
                    ColorSlot::Text,
                    ColorSlot::Muted,
                    ColorSlot::Accent,
                    ColorSlot::Focus,
                    ColorSlot::Select,
                    ColorSlot::Hover,
                ];
                for slot in slots {
                    if (TRect { x: 196.0, y: y0, w: 180.0, h: 26.0 }).contains(x, y) {
                        return Hit::Color(slot);
                    }
                    y0 += 30.0;
                }
                if self.color_pick.is_some() {
                    for (i, _) in SWATCHES.iter().enumerate() {
                        let sx = 200.0 + (i as f32) * 28.0;
                        if (TRect { x: sx, y: y0, w: 22.0, h: 22.0 }).contains(x, y) {
                            return Hit::Swatch(SWATCHES[i]);
                        }
                    }
                }
            }
            2 => {
                if (TRect { x: 200.0, y: y0, w: 78.0, h: 26.0 }).contains(x, y) {
                    return Hit::Toolbar(ToolbarStyle::Icons);
                }
                if (TRect { x: 284.0, y: y0, w: 78.0, h: 26.0 }).contains(x, y) {
                    return Hit::Toolbar(ToolbarStyle::Text);
                }
                if (TRect { x: 368.0, y: y0, w: 78.0, h: 26.0 }).contains(x, y) {
                    return Hit::Toolbar(ToolbarStyle::Both);
                }
                y0 += 32.0;
                for hit in [Hit::ToggleMap, Hit::ToggleTypes, Hit::ToggleAlt, Hit::TogglePct, Hit::ToggleCounts] {
                    if (TRect { x: 460.0, y: y0, w: 52.0, h: 26.0 }).contains(x, y) {
                        return hit;
                    }
                    y0 += 30.0;
                }
            }
            3 => {
                if (TRect { x: 200.0, y: y0, w: 78.0, h: 26.0 }).contains(x, y) {
                    return Hit::SizeBin;
                }
                if (TRect { x: 284.0, y: y0, w: 78.0, h: 26.0 }).contains(x, y) {
                    return Hit::SizeDec;
                }
                y0 += 32.0;
                let workers = [0, 2, 4, 8, 12];
                let mut wx = 200.0;
                for n in workers {
                    if (TRect { x: wx, y: y0, w: 52.0, h: 26.0 }).contains(x, y) {
                        return Hit::Workers(n);
                    }
                    wx += 58.0;
                }
                y0 += 32.0;
                for hit in [Hit::ToggleHidden, Hit::ToggleSystem, Hit::ToggleConfirm, Hit::TogglePathEnter] {
                    if (TRect { x: 460.0, y: y0, w: 52.0, h: 26.0 }).contains(x, y) {
                        return hit;
                    }
                    y0 += 30.0;
                }
            }
            _ => {
                if (TRect { x: 460.0, y: y0, w: 52.0, h: 26.0 }).contains(x, y) {
                    return Hit::ToggleRemember;
                }
                y0 += 30.0;
                if (TRect { x: 460.0, y: y0, w: 52.0, h: 26.0 }).contains(x, y) {
                    return Hit::ToggleRestore;
                }
                y0 += 30.0;
                if (TRect { x: 16.0, y: y0 + 8.0, w: 140.0, h: 26.0 }).contains(x, y) {
                    return Hit::Reset;
                }
            }
        }
        Hit::None
    }

    fn on_click(&mut self, x: f32, y: f32, double: bool) {
        match self.hit_test(x, y) {
            Hit::Drive(i) => {
                if let Some(drive) = self.drives.get(i) {
                    self.begin_scan(drive.root.clone());
                }
            }
            Hit::LastPath => {
                let path = self.settings.last_path.clone();
                if !path.is_empty() {
                    self.begin_scan(path);
                }
            }
            Hit::Home => self.go_home(),
            Hit::Back => self.go_back(),
            Hit::PathBar => {
                if let Some(path) = self.crumb_outside_path(x) {
                    self.begin_scan(path);
                } else {
                    self.focus_path();
                }
            }
            Hit::Crumb(id) => self.navigate_to(id),
            Hit::Stop => {
                if let Some(scan) = &self.scan {
                    scan.progress
                        .cancel
                        .store(true, std::sync::atomic::Ordering::Relaxed);
                }
            }
            Hit::Rescan => {
                if let Some(scan) = &self.scan {
                    let root = scan.tree.lock().ok().map(|t| t.root_path.clone());
                    if let Some(root) = root {
                        self.begin_scan(root);
                    }
                }
            }
            Hit::Settings => {
                self.prev_view = self.view;
                self.view = View::Settings;
                self.color_pick = None;
                self.settings_scroll = 0.0;
                self.invalidate();
            }
            Hit::CloseSettings => {
                self.view = if self.scan.is_some() && self.prev_view == View::Scan {
                    View::Scan
                } else {
                    View::Home
                };
                self.invalidate();
            }
            Hit::Theme(kind) => {
                self.settings.apply_theme(kind);
                self.apply_titlebar();
                self.invalidate();
            }
            Hit::Color(slot) => {
                self.color_pick = if matches!(self.color_pick, Some(s) if same_slot(s, slot)) {
                    None
                } else {
                    Some(slot)
                };
                self.invalidate();
            }
            Hit::Swatch(color) => {
                if let Some(slot) = self.color_pick {
                    self.settings.set_color(slot, color);
                    self.color_pick = None;
                    self.invalidate();
                }
            }
            Hit::Density(d) => {
                self.settings.density = d;
                self.settings.save();
                self.invalidate();
            }
            Hit::FontDec => {
                self.settings.font_size = (self.settings.font_size - 1.0).max(11.0);
                self.settings.save();
                self.rebuild_fonts();
                self.invalidate();
            }
            Hit::FontInc => {
                self.settings.font_size = (self.settings.font_size + 1.0).min(18.0);
                self.settings.save();
                self.rebuild_fonts();
                self.invalidate();
            }
            Hit::ToggleMap => self.toggle(|s| s.show_map = !s.show_map),
            Hit::ToggleTypes => self.toggle(|s| s.show_types = !s.show_types),
            Hit::ToggleAlt => self.toggle(|s| s.alt_rows = !s.alt_rows),
            Hit::TogglePct => self.toggle(|s| s.show_percent = !s.show_percent),
            Hit::ToggleCounts => self.toggle(|s| s.show_counts = !s.show_counts),
            Hit::SizeBin => {
                self.settings.size_base = SizeBase::Binary;
                self.settings.save();
                self.invalidate();
            }
            Hit::SizeDec => {
                self.settings.size_base = SizeBase::Decimal;
                self.settings.save();
                self.invalidate();
            }
            Hit::Workers(n) => {
                self.settings.workers = n;
                self.settings.save();
                self.invalidate();
            }
            Hit::ToggleHidden => self.toggle(|s| s.skip_hidden = !s.skip_hidden),
            Hit::ToggleSystem => self.toggle(|s| s.skip_system = !s.skip_system),
            Hit::ToggleConfirm => self.toggle(|s| s.confirm_recycle = !s.confirm_recycle),
            Hit::TogglePathEnter => self.toggle(|s| s.path_enter_explorer = !s.path_enter_explorer),
            Hit::ToggleRemember => self.toggle(|s| s.remember_window = !s.remember_window),
            Hit::ToggleRestore => self.toggle(|s| s.restore_last = !s.restore_last),
            Hit::ToggleIcons => self.toggle(|s| s.show_icons = !s.show_icons),
            Hit::ToggleCompact => self.toggle(|s| s.compact_window = !s.compact_window),
            Hit::ToggleWinAccent => {
                self.settings.use_windows_accent = !self.settings.use_windows_accent;
                self.settings.resolve();
                self.settings.save();
                self.invalidate();
            }
            Hit::Toolbar(style) => {
                self.settings.toolbar = style;
                self.settings.save();
                self.invalidate();
            }
            Hit::SettingsPage(page) => {
                self.settings_page = page;
                self.settings_scroll = 0.0;
                self.color_pick = None;
                self.invalidate();
            }
            Hit::Accent(color) => {
                self.settings.use_windows_accent = false;
                self.settings.palette.accent = color;
                self.settings.palette.focus = color;
                self.settings.palette.bar = color;
                self.settings.theme = ThemeKind::Custom;
                self.settings.save();
                self.invalidate();
            }
            Hit::Reset => {
                self.settings.reset();
                self.split = self.settings.split;
                self.rebuild_fonts();
                self.apply_titlebar();
                self.invalidate();
            }
            Hit::TabFolders => {
                self.tab = Tab::Folders;
                self.scroll = 0.0;
                self.invalidate();
            }
            Hit::TabFiles => {
                self.tab = Tab::Files;
                self.scroll = 0.0;
                self.invalidate();
            }
            Hit::Splitter => {
                self.dragging_split = true;
                unsafe {
                    SetCapture(self.hwnd);
                }
            }
            Hit::Row(id) | Hit::Tile(id) => {
                self.selected = Some(id);
                if double {
                    self.open_id(id);
                }
                self.invalidate();
            }
            Hit::None => {
                self.path_focus = false;
                self.filter_focus = false;
                if self.view == View::Settings {
                    self.color_pick = None;
                }
                self.invalidate();
            }
        }
    }

    fn toggle(&mut self, f: impl FnOnce(&mut Settings)) {
        f(&mut self.settings);
        self.settings.save();
        self.invalidate();
    }

    fn on_right_click(&mut self, x: f32, y: f32) {
        if self.view != View::Scan {
            return;
        }
        let id = match self.hit_test(x, y) {
            Hit::Row(id) | Hit::Tile(id) => id,
            _ => return,
        };
        self.selected = Some(id);
        self.invalidate();
        unsafe {
            let menu = CreatePopupMenu().unwrap_or_default();
            let _ = AppendMenuW(menu, MF_STRING, IDM_OPEN, w!("Abrir ubicación"));
            let _ = AppendMenuW(menu, MF_STRING, IDM_COPY, w!("Copiar ruta"));
            let _ = AppendMenuW(menu, MF_STRING, IDM_SCAN, w!("Analizar esta carpeta"));
            let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
            let _ = AppendMenuW(menu, MF_STRING, IDM_RECYCLE, w!("Enviar a la papelera"));
            let mut pt = POINT::default();
            let _ = GetCursorPos(&mut pt);
            let _ = SetForegroundWindow(self.hwnd);
            let cmd = TrackPopupMenu(
                menu,
                TPM_RIGHTBUTTON | TPM_RETURNCMD,
                pt.x,
                pt.y,
                Some(0),
                self.hwnd,
                None,
            );
            let _ = DestroyMenu(menu);
            if cmd.0 != 0 {
                self.on_command(cmd.0 as usize);
            }
        }
    }

    fn on_command(&mut self, id: usize) {
        let Some(sel) = self.selected else { return };
        match id {
            IDM_OPEN => self.reveal(sel),
            IDM_COPY => self.copy_path(sel),
            IDM_SCAN => {
                if let Some(path) = self.path_of(sel) {
                    let is_dir = self
                        .scan
                        .as_ref()
                        .and_then(|s| s.tree.lock().ok().map(|t| t.node(sel).is_dir))
                        .unwrap_or(false);
                    if is_dir {
                        self.begin_scan(path);
                    }
                }
            }
            IDM_RECYCLE => self.recycle(sel),
            _ => {}
        }
    }

    fn on_key(&mut self, key: u32) {
        let ctrl = key_down(VK_CONTROL.0 as i32);
        let alt = key_down(VK_MENU.0 as i32);
        let shift = key_down(VK_SHIFT.0 as i32);

        if key == VK_F1.0 as u32 {
            self.show_help = !self.show_help;
            self.invalidate();
            return;
        }
        if self.show_help && key == VK_ESCAPE.0 as u32 {
            self.show_help = false;
            self.invalidate();
            return;
        }

        if self.path_focus {
            match key {
                k if k == VK_ESCAPE.0 as u32 => {
                    self.path_focus = false;
                    self.path_select_all = false;
                    self.invalidate();
                }
                k if k == VK_BACK.0 as u32 => {
                    if self.path_select_all {
                        self.path_text.clear();
                        self.path_select_all = false;
                    } else {
                        self.path_text.pop();
                    }
                    self.invalidate();
                }
                k if k == VK_RETURN.0 as u32 => self.submit_path(ctrl),
                _ => {}
            }
            return;
        }

        if self.filter_focus {
            match key {
                k if k == VK_ESCAPE.0 as u32 => {
                    self.filter_focus = false;
                    self.filter.clear();
                    self.invalidate();
                }
                k if k == VK_BACK.0 as u32 => {
                    self.filter.pop();
                    self.invalidate();
                }
                k if k == VK_RETURN.0 as u32 => {
                    self.filter_focus = false;
                    self.invalidate();
                }
                _ => {}
            }
            return;
        }

        if ctrl && key == b'L' as u32 || (alt && key == b'D' as u32) {
            if self.view == View::Scan {
                self.focus_path();
            }
            return;
        }
        if ctrl && key == b'F' as u32 {
            if self.view == View::Scan {
                self.filter_focus = true;
                self.path_focus = false;
                self.invalidate();
            }
            return;
        }
        if ctrl && key == b'C' as u32 {
            self.copy_current_or_selected();
            return;
        }
        if ctrl && key == b'E' as u32 {
            if shift {
                if let Some(id) = self.selected {
                    self.reveal(id);
                }
            } else {
                self.open_current_in_explorer();
            }
            return;
        }
        if ctrl && key == VK_OEM_COMMA.0 as u32 {
            self.prev_view = self.view;
            self.view = View::Settings;
            self.invalidate();
            return;
        }
        if ctrl && key == b'1' as u32 {
            self.tab = Tab::Folders;
            self.scroll = 0.0;
            self.invalidate();
            return;
        }
        if ctrl && key == b'2' as u32 {
            self.tab = Tab::Files;
            self.scroll = 0.0;
            self.invalidate();
            return;
        }
        if ctrl && key == b'M' as u32 {
            self.settings.show_map = !self.settings.show_map;
            self.settings.save();
            self.invalidate();
            return;
        }
        if ctrl && (key == b'R' as u32) {
            self.rescan_current();
            return;
        }
        if alt && key == VK_LEFT.0 as u32 {
            self.go_back();
            return;
        }
        if alt && key == VK_RIGHT.0 as u32 {
            self.go_forward();
            return;
        }
        if alt && key == VK_UP.0 as u32 {
            self.go_up();
            return;
        }

        match key {
            k if k == VK_F5.0 as u32 => {
                if self.view == View::Scan {
                    self.rescan_current();
                } else if self.view == View::Home {
                    self.drives = list_drives();
                    self.invalidate();
                }
            }
            k if k == VK_ESCAPE.0 as u32 => {
                if self.view == View::Settings {
                    self.view = if self.scan.is_some() && self.prev_view == View::Scan {
                        View::Scan
                    } else {
                        View::Home
                    };
                    self.invalidate();
                    return;
                }
                if !self.filter.is_empty() {
                    self.filter.clear();
                    self.invalidate();
                    return;
                }
                if let Some(scan) = &self.scan {
                    if !scan.progress.done.load(std::sync::atomic::Ordering::Acquire) {
                        scan.progress
                            .cancel
                            .store(true, std::sync::atomic::Ordering::Relaxed);
                        return;
                    }
                }
                if self.view == View::Scan {
                    self.go_up();
                }
            }
            k if k == VK_BACK.0 as u32 => self.go_up(),
            k if k == VK_RETURN.0 as u32 => {
                if self.view == View::Scan && self.selected.is_none() {
                    self.open_current_in_explorer();
                } else if let Some(id) = self.selected {
                    self.open_id(id);
                }
            }
            k if k == VK_DOWN.0 as u32 => self.move_sel(1),
            k if k == VK_UP.0 as u32 => self.move_sel(-1),
            k if k == VK_RIGHT.0 as u32 => {
                if let Some(id) = self.selected {
                    self.open_id(id);
                }
            }
            k if k == VK_LEFT.0 as u32 => self.go_up(),
            k if k == VK_HOME.0 as u32 => self.select_edge(false),
            k if k == VK_END.0 as u32 => self.select_edge(true),
            k if k == VK_PRIOR.0 as u32 => {
                let page = (self.layout.list.h / self.row_h()).max(1.0) as i32;
                self.move_sel(-page);
            }
            k if k == VK_NEXT.0 as u32 => {
                let page = (self.layout.list.h / self.row_h()).max(1.0) as i32;
                self.move_sel(page);
            }
            k if k == VK_DELETE.0 as u32 => {
                if let Some(id) = self.selected {
                    self.recycle(id);
                }
            }
            k if self.view == View::Home && (b'1'..=b'9').contains(&(k as u8)) => {
                let idx = (k as u8 - b'1') as usize;
                if let Some(drive) = self.drives.get(idx) {
                    self.begin_scan(drive.root.clone());
                }
            }
            _ => {}
        }
    }

    fn on_char(&mut self, ch: u32) {
        if ch < 32 {
            return;
        }
        let Some(c) = char::from_u32(ch) else { return };
        if self.path_focus {
            if self.path_select_all {
                self.path_text.clear();
                self.path_select_all = false;
            }
            self.path_text.push(c);
            self.invalidate();
        } else if self.filter_focus {
            self.filter.push(c);
            self.invalidate();
        }
    }

    fn on_drop(&mut self, drop: HDROP) {
        let mut buf = [0u16; 520];
        let len = unsafe { DragQueryFileW(drop, 0, Some(&mut buf)) } as usize;
        unsafe { DragFinish(drop) };
        if len == 0 {
            return;
        }
        let path = String::from_utf16_lossy(&buf[..len]);
        let meta = std::fs::metadata(&path);
        if meta.as_ref().map(|m| m.is_dir()).unwrap_or(false) {
            self.begin_scan(path);
        } else if let Some(parent) = std::path::Path::new(&path).parent() {
            self.begin_scan(parent.to_string_lossy().into_owned());
        }
    }

    fn move_sel(&mut self, delta: i32) {
        if self.rows.is_empty() {
            return;
        }
        let idx = self
            .selected
            .and_then(|id| self.rows.iter().position(|&r| r == id))
            .unwrap_or(0) as i32;
        let next = (idx + delta).clamp(0, self.rows.len() as i32 - 1) as usize;
        self.selected = Some(self.rows[next]);
        let y = next as f32 * self.row_h();
        if y < self.scroll {
            self.scroll = y;
        } else if y + self.row_h() > self.scroll + self.layout.list.h {
            self.scroll = y + self.row_h() - self.layout.list.h;
        }
        self.invalidate();
    }

    fn open_id(&mut self, id: u32) {
        let is_dir = self
            .scan
            .as_ref()
            .and_then(|s| s.tree.lock().ok().map(|t| t.node(id).is_dir))
            .unwrap_or(false);
        if is_dir {
            self.navigate_to(id);
        } else {
            self.reveal(id);
        }
    }

    fn navigate_to(&mut self, id: u32) {
        if self.view != View::Scan || id == self.current {
            return;
        }
        self.history_back.push(self.current);
        self.history_forward.clear();
        self.current = id;
        self.selected = None;
        self.scroll = 0.0;
        self.tab = Tab::Folders;
        self.filter.clear();
        self.filter_focus = false;
        self.path_focus = false;
        self.invalidate();
    }

    fn go_back(&mut self) {
        if let Some(prev) = self.history_back.pop() {
            self.history_forward.push(self.current);
            self.current = prev;
            self.selected = None;
            self.scroll = 0.0;
            self.invalidate();
        } else {
            self.go_up();
        }
    }

    fn go_forward(&mut self) {
        if let Some(next) = self.history_forward.pop() {
            self.history_back.push(self.current);
            self.current = next;
            self.selected = None;
            self.scroll = 0.0;
            self.invalidate();
        }
    }

    fn go_up(&mut self) {
        if self.view != View::Scan {
            return;
        }
        if self.current == 0 {
            self.go_home();
            return;
        }
        let parent = self
            .scan
            .as_ref()
            .and_then(|s| s.tree.lock().ok().map(|t| t.node(self.current).parent));
        if let Some(parent) = parent {
            self.navigate_to(parent);
        }
    }

    fn go_home(&mut self) {
        if let Some(scan) = &self.scan {
            scan.progress
                .cancel
                .store(true, std::sync::atomic::Ordering::Relaxed);
        }
        unsafe {
            let _ = windows::Win32::UI::WindowsAndMessaging::KillTimer(Some(self.hwnd), TIMER_SCAN);
        }
        self.scan = None;
        self.view = View::Home;
        self.drives = list_drives();
        self.invalidate();
    }

    fn begin_scan(&mut self, root: String) {
        if let Some(scan) = &self.scan {
            scan.progress
                .cancel
                .store(true, std::sync::atomic::Ordering::Relaxed);
        }
        self.settings.last_path = root.clone();
        self.settings.save();
        self.scan = Some(start_scan_with(
            root,
            ScanOptions {
                workers: self.settings.workers,
                skip_hidden: self.settings.skip_hidden,
                skip_system: self.settings.skip_system,
            },
        ));
        self.view = View::Scan;
        self.tab = Tab::Folders;
        self.current = 0;
        self.selected = None;
        self.scroll = 0.0;
        self.history_back.clear();
        self.history_forward.clear();
        self.filter.clear();
        self.filter_focus = false;
        self.path_focus = false;
        self.notice.clear();
        unsafe {
            let _ = SetTimer(Some(self.hwnd), TIMER_SCAN, 120, None);
        }
        self.invalidate();
    }

    fn on_tick(&mut self) {
        let done = self
            .scan
            .as_ref()
            .map(|s| s.progress.done.load(std::sync::atomic::Ordering::Acquire))
            .unwrap_or(true);
        self.invalidate();
        if done {
            unsafe {
                let _ = windows::Win32::UI::WindowsAndMessaging::KillTimer(Some(self.hwnd), TIMER_SCAN);
            }
        }
    }

    fn path_of(&self, id: u32) -> Option<String> {
        self.scan
            .as_ref()
            .and_then(|s| s.tree.lock().ok().map(|t| t.path_of(id)))
    }

    fn reveal(&self, id: u32) {
        if let Some(path) = self.path_of(id) {
            let _ = std::process::Command::new("explorer")
                .arg(format!("/select,{path}"))
                .spawn();
        }
    }

    fn copy_path(&self, id: u32) {
        let Some(path) = self.path_of(id) else { return };
        let mut wide: Vec<u16> = path.encode_utf16().chain(std::iter::once(0)).collect();
        unsafe {
            if OpenClipboard(Some(self.hwnd)).is_err() {
                return;
            }
            let _ = EmptyClipboard();
            let bytes = wide.len() * 2;
            if let Ok(handle) = GlobalAlloc(GMEM_MOVEABLE, bytes) {
                let ptr = GlobalLock(handle) as *mut u16;
                if !ptr.is_null() {
                    std::ptr::copy_nonoverlapping(wide.as_ptr(), ptr, wide.len());
                    let _ = GlobalUnlock(handle);
                    let _ = SetClipboardData(
                        CF_UNICODETEXT.0 as u32,
                        Some(windows::Win32::Foundation::HANDLE(handle.0)),
                    );
                }
            }
            let _ = CloseClipboard();
            let _ = wide.pop();
        }
    }

    fn recycle(&mut self, id: u32) {
        let Some(path) = self.path_of(id) else { return };
        if self.settings.confirm_recycle {
            let msg = format!("¿Enviar a la papelera?\n\n{path}");
            let wide_msg: Vec<u16> = msg.encode_utf16().chain(std::iter::once(0)).collect();
            let answer = unsafe {
                MessageBoxW(
                    Some(self.hwnd),
                    PCWSTR(wide_msg.as_ptr()),
                    w!("Diskora"),
                    MB_OKCANCEL | MB_ICONWARNING,
                )
            };
            if answer.0 != 1 {
                return;
            }
        }
        let from: Vec<u16> = path.encode_utf16().chain([0, 0]).collect();
        let mut op = SHFILEOPSTRUCTW {
            hwnd: self.hwnd,
            wFunc: FO_DELETE,
            pFrom: PCWSTR(from.as_ptr()),
            fFlags: (FOF_ALLOWUNDO.0 | FOF_NOCONFIRMATION.0) as u16,
            ..Default::default()
        };
        let _ = unsafe { SHFileOperationW(&mut op) };
        if let Some(scan) = &self.scan {
            let root = scan.tree.lock().ok().map(|t| t.root_path.clone());
            if let Some(root) = root {
                self.begin_scan(root);
            }
        }
    }

    fn focus_path(&mut self) {
        if self.view != View::Scan {
            return;
        }
        let path = self
            .scan
            .as_ref()
            .and_then(|s| s.tree.lock().ok().map(|t| t.path_of(self.current)))
            .unwrap_or_default();
        self.path_text = path;
        self.path_focus = true;
        self.path_select_all = true;
        self.filter_focus = false;
        self.notice.clear();
        self.invalidate();
    }

    fn submit_path(&mut self, analyze: bool) {
        let path = self.path_text.trim().trim_matches('"').to_string();
        self.path_focus = false;
        self.path_select_all = false;
        if path.is_empty() {
            self.invalidate();
            return;
        }
        let exists = std::path::Path::new(&path).exists();
        if !exists {
            self.notice = format!("No existe: {path}");
            self.invalidate();
            return;
        }
        if analyze || !self.settings.path_enter_explorer {
            if std::path::Path::new(&path).is_dir() {
                if let Some(id) = self
                    .scan
                    .as_ref()
                    .and_then(|s| s.tree.lock().ok().and_then(|t| t.find_path(&path)))
                {
                    self.navigate_to(id);
                } else {
                    self.begin_scan(path);
                }
            } else {
                open_explorer_path(&path);
            }
        } else {
            open_explorer_path(&path);
            self.notice = format!("Abierto en el Explorador: {path}");
        }
        self.invalidate();
    }

    fn open_current_in_explorer(&mut self) {
        if let Some(path) = self
            .scan
            .as_ref()
            .and_then(|s| s.tree.lock().ok().map(|t| t.path_of(self.current)))
        {
            open_explorer_path(&path);
            self.notice = format!("Abierto en el Explorador: {path}");
            self.invalidate();
        }
    }

    fn copy_current_or_selected(&mut self) {
        let path = if let Some(id) = self.selected {
            self.path_of(id)
        } else {
            self.scan
                .as_ref()
                .and_then(|s| s.tree.lock().ok().map(|t| t.path_of(self.current)))
        };
        if let Some(path) = path {
            self.copy_text(&path);
            self.notice = format!("Ruta copiada: {path}");
            self.invalidate();
        }
    }

    fn copy_text(&self, text: &str) {
        let wide: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
        unsafe {
            if OpenClipboard(Some(self.hwnd)).is_err() {
                return;
            }
            let _ = EmptyClipboard();
            let bytes = wide.len() * 2;
            if let Ok(handle) = GlobalAlloc(GMEM_MOVEABLE, bytes) {
                let ptr = GlobalLock(handle) as *mut u16;
                if !ptr.is_null() {
                    std::ptr::copy_nonoverlapping(wide.as_ptr(), ptr, wide.len());
                    let _ = GlobalUnlock(handle);
                    let _ = SetClipboardData(
                        CF_UNICODETEXT.0 as u32,
                        Some(windows::Win32::Foundation::HANDLE(handle.0)),
                    );
                }
            }
            let _ = CloseClipboard();
        }
    }

    fn rescan_current(&mut self) {
        if let Some(scan) = &self.scan {
            let root = scan.tree.lock().ok().map(|t| t.root_path.clone());
            if let Some(root) = root {
                self.begin_scan(root);
            }
        }
    }

    fn select_edge(&mut self, end: bool) {
        if self.rows.is_empty() {
            return;
        }
        let idx = if end { self.rows.len() - 1 } else { 0 };
        self.selected = Some(self.rows[idx]);
        self.scroll = if end {
            (self.rows.len() as f32 * self.row_h() - self.layout.list.h).max(0.0)
        } else {
            0.0
        };
        self.invalidate();
    }

    fn crumb_at(&self, x: f32) -> Option<u32> {
        let scan = self.scan.as_ref()?;
        let tree = scan.tree.lock().ok()?;
        let crumbs = crumb_list(&tree, self.current);
        let mut cx = 12.0;
        for (i, (id, label)) in crumbs.iter().enumerate() {
            if i > 0 {
                cx += 12.0;
            }
            let tw = (label.len() as f32 * 6.6 + 8.0).min(220.0);
            if x >= cx && x < cx + tw {
                return *id;
            }
            cx += tw;
        }
        None
    }

    fn crumb_outside_path(&self, x: f32) -> Option<String> {
        let scan = self.scan.as_ref()?;
        let tree = scan.tree.lock().ok()?;
        let path = tree.path_of(self.current);
        let mut crumbs = Vec::new();
        let mut built = String::new();
        for (i, part) in path.split('\\').filter(|p| !p.is_empty()).enumerate() {
            if i == 0 && part.ends_with(':') {
                built = format!("{part}\\");
            } else if built.is_empty() {
                built = part.to_string();
            } else if built.ends_with('\\') {
                built.push_str(part);
            } else {
                built.push('\\');
                built.push_str(part);
            }
            crumbs.push(built.clone());
        }
        let labels = crumb_list(&tree, self.current);
        let mut cx = 12.0;
        for (i, ((id, label), crumb_path)) in labels.iter().zip(crumbs.iter()).enumerate() {
            if i > 0 {
                cx += 12.0;
            }
            let tw = (label.len() as f32 * 6.6 + 8.0).min(220.0);
            if x >= cx && x < cx + tw && id.is_none() && std::path::Path::new(crumb_path).is_dir() {
                return Some(crumb_path.clone());
            }
            cx += tw;
        }
        None
    }

    fn paint_help(&self, target: &ID2D1HwndRenderTarget, brush: &ID2D1SolidColorBrush) {
        let (w, h) = self.client_dip();
        let p = self.pal();
        let panel = TRect {
            x: (w - 460.0).max(16.0) / 2.0,
            y: 70.0,
            w: 460.0_f32.min(w - 32.0),
            h: (h - 110.0).min(420.0),
        };
        fill_round(target, brush, panel, 10.0, p.panel);
        text(
            target,
            brush,
            &self.font_bold,
            "Atajos",
            TRect {
                x: panel.x + 16.0,
                y: panel.y + 10.0,
                w: panel.w - 32.0,
                h: 24.0,
            },
            p.text,
            Align::Left,
        );
        let lines = [
            "Clic en la ruta, Enter: abrir en el Explorador",
            "Ctrl+Enter en la ruta: analizar esa carpeta",
            "Ctrl+L o Alt+D: editar la ruta",
            "Ctrl+F: filtrar la lista",
            "Ctrl+C: copiar la ruta",
            "Ctrl+E: abrir la carpeta actual en el Explorador",
            "Ctrl+Mayús+E: mostrar el elemento seleccionado",
            "F5 o Ctrl+R: reescanear",
            "Alt+Izquierda / Alt+Derecha: historial",
            "Alt+Arriba o Retroceso: carpeta superior",
            "Ctrl+1 / Ctrl+2: carpetas o archivos grandes",
            "Ctrl+M: mostrar u ocultar el mapa",
            "Ctrl+,: ajustes",
            "Supr: enviar a la papelera",
            "1-9 en inicio: analizar esa unidad",
            "F1: cerrar esta ayuda",
        ];
        let mut y = panel.y + 40.0;
        for line in lines {
            text(
                target,
                brush,
                &self.font_small,
                line,
                TRect {
                    x: panel.x + 16.0,
                    y,
                    w: panel.w - 32.0,
                    h: 20.0,
                },
                p.text2,
                Align::Left,
            );
            y += 20.0;
        }
    }
}

#[derive(Clone, Copy)]
enum Align {
    Left,
    Center,
    Right,
}

fn fill(target: &ID2D1HwndRenderTarget, brush: &ID2D1SolidColorBrush, rect: TRect, color: u32) {
    unsafe {
        brush.SetColor(&rgb(color));
        target.FillRectangle(&d2d(rect), brush);
    }
}

fn fill_round(
    target: &ID2D1HwndRenderTarget,
    brush: &ID2D1SolidColorBrush,
    rect: TRect,
    radius: f32,
    color: u32,
) {
    let rounded = D2D1_ROUNDED_RECT {
        rect: d2d(rect),
        radiusX: radius,
        radiusY: radius,
    };
    unsafe {
        brush.SetColor(&rgb(color));
        target.FillRoundedRectangle(&rounded, brush);
    }
}

fn stroke(target: &ID2D1HwndRenderTarget, brush: &ID2D1SolidColorBrush, rect: TRect, color: u32) {
    unsafe {
        brush.SetColor(&rgb(color));
        target.DrawRectangle(&d2d(rect), brush, 1.0, None);
    }
}

fn stroke_round(
    target: &ID2D1HwndRenderTarget,
    brush: &ID2D1SolidColorBrush,
    rect: TRect,
    radius: f32,
    color: u32,
) {
    let inset = TRect {
        x: rect.x + 0.5,
        y: rect.y + 0.5,
        w: (rect.w - 1.0).max(0.0),
        h: (rect.h - 1.0).max(0.0),
    };
    let rounded = D2D1_ROUNDED_RECT {
        rect: d2d(inset),
        radiusX: radius,
        radiusY: radius,
    };
    unsafe {
        brush.SetColor(&rgb(color));
        target.DrawRoundedRectangle(&rounded, brush, 1.0, None);
    }
}

fn text(
    target: &ID2D1HwndRenderTarget,
    brush: &ID2D1SolidColorBrush,
    font: &IDWriteTextFormat,
    value: &str,
    rect: TRect,
    color: u32,
    align: Align,
) {
    unsafe {
        let _ = font.SetTextAlignment(match align {
            Align::Left => DWRITE_TEXT_ALIGNMENT_LEADING,
            Align::Center => DWRITE_TEXT_ALIGNMENT_CENTER,
            Align::Right => DWRITE_TEXT_ALIGNMENT_TRAILING,
        });
        brush.SetColor(&rgb(color));
        let wide: Vec<u16> = value.encode_utf16().collect();
        target.DrawText(
            &wide,
            font,
            &d2d(rect),
            brush,
            D2D1_DRAW_TEXT_OPTIONS_CLIP,
            DWRITE_MEASURING_MODE_NATURAL,
        );
    }
}

fn d2d(r: TRect) -> D2D_RECT_F {
    D2D_RECT_F {
        left: r.x,
        top: r.y,
        right: r.x + r.w,
        bottom: r.y + r.h,
    }
}

fn rgb(hex: u32) -> D2D1_COLOR_F {
    D2D1_COLOR_F {
        r: ((hex >> 16) & 0xFF) as f32 / 255.0,
        g: ((hex >> 8) & 0xFF) as f32 / 255.0,
        b: (hex & 0xFF) as f32 / 255.0,
        a: 1.0,
    }
}

fn empty_layout() -> Layout {
    let z = TRect {
        x: 0.0,
        y: 0.0,
        w: 0.0,
        h: 0.0,
    };
    Layout {
        toolbar: z,
        crumbs: z,
        header: z,
        list: z,
        map: z,
        types: z,
        status: z,
        split_x: 0.0,
    }
}

fn same_slot(a: ColorSlot, b: ColorSlot) -> bool {
    std::mem::discriminant(&a) == std::mem::discriminant(&b)
}

fn key_down(vk: i32) -> bool {
    unsafe { GetKeyState(vk) < 0 }
}

fn open_explorer_path(path: &str) {
    let target = std::path::Path::new(path);
    if target.is_dir() {
        let _ = std::process::Command::new("explorer").arg(path).spawn();
    } else {
        let _ = std::process::Command::new("explorer")
            .arg(format!("/select,{path}"))
            .spawn();
    }
}

fn crumb_list(tree: &Tree, current: u32) -> Vec<(Option<u32>, String)> {
    let path = tree.path_of(current);
    let mut crumbs = Vec::new();
    let mut built = String::new();
    for (i, part) in path.split('\\').filter(|p| !p.is_empty()).enumerate() {
        if i == 0 && part.ends_with(':') {
            built = format!("{part}\\");
        } else if built.is_empty() {
            built = part.to_string();
        } else if built.ends_with('\\') {
            built.push_str(part);
        } else {
            built.push('\\');
            built.push_str(part);
        }
        crumbs.push((tree.find_path(&built), part.to_string()));
    }
    if crumbs.is_empty() {
        crumbs.push((Some(current), tree.node(current).name.clone()));
    }
    crumbs
}

fn same_hit(a: Hit, b: Hit) -> bool {
    match (a, b) {
        (Hit::None, Hit::None) => true,
        (Hit::Drive(x), Hit::Drive(y)) => x == y,
        (Hit::Home, Hit::Home) => true,
        (Hit::Back, Hit::Back) => true,
        (Hit::Stop, Hit::Stop) => true,
        (Hit::Rescan, Hit::Rescan) => true,
        (Hit::Settings, Hit::Settings) => true,
        (Hit::TabFolders, Hit::TabFolders) => true,
        (Hit::TabFiles, Hit::TabFiles) => true,
        (Hit::Row(x), Hit::Row(y)) => x == y,
        (Hit::Tile(x), Hit::Tile(y)) => x == y,
        (Hit::Splitter, Hit::Splitter) => true,
        (Hit::CloseSettings, Hit::CloseSettings) => true,
        (Hit::Theme(x), Hit::Theme(y)) => x == y,
        (Hit::Color(x), Hit::Color(y)) => same_slot(x, y),
        (Hit::Swatch(x), Hit::Swatch(y)) => x == y,
        (Hit::Density(x), Hit::Density(y)) => x == y,
        (Hit::FontDec, Hit::FontDec) => true,
        (Hit::FontInc, Hit::FontInc) => true,
        (Hit::ToggleMap, Hit::ToggleMap) => true,
        (Hit::ToggleTypes, Hit::ToggleTypes) => true,
        (Hit::ToggleAlt, Hit::ToggleAlt) => true,
        (Hit::TogglePct, Hit::TogglePct) => true,
        (Hit::ToggleCounts, Hit::ToggleCounts) => true,
        (Hit::SizeBin, Hit::SizeBin) => true,
        (Hit::SizeDec, Hit::SizeDec) => true,
        (Hit::Workers(x), Hit::Workers(y)) => x == y,
        (Hit::ToggleHidden, Hit::ToggleHidden) => true,
        (Hit::ToggleSystem, Hit::ToggleSystem) => true,
        (Hit::ToggleConfirm, Hit::ToggleConfirm) => true,
        (Hit::TogglePathEnter, Hit::TogglePathEnter) => true,
        (Hit::ToggleRemember, Hit::ToggleRemember) => true,
        (Hit::PathBar, Hit::PathBar) => true,
        (Hit::Crumb(x), Hit::Crumb(y)) => x == y,
        (Hit::LastPath, Hit::LastPath) => true,
        (Hit::ToggleRestore, Hit::ToggleRestore) => true,
        (Hit::ToggleIcons, Hit::ToggleIcons) => true,
        (Hit::ToggleCompact, Hit::ToggleCompact) => true,
        (Hit::ToggleWinAccent, Hit::ToggleWinAccent) => true,
        (Hit::Toolbar(x), Hit::Toolbar(y)) => x == y,
        (Hit::SettingsPage(x), Hit::SettingsPage(y)) => x == y,
        (Hit::Accent(x), Hit::Accent(y)) => x == y,
        (Hit::Reset, Hit::Reset) => true,
        _ => false,
    }
}

#[allow(dead_code)]
fn _keep( _: (&Tree, ThemeKind)) {
    let _ = palette_for(ThemeKind::Dark);
}
