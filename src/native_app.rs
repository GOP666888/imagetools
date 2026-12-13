#[cfg(windows)]
use std::{
    cell::{RefCell, RefMut},
    collections::{HashMap, HashSet},
    ffi::c_void,
    path::{Path, PathBuf},
    sync::{mpsc, Once},
    thread::JoinHandle,
    time::{Duration, Instant},
};

#[cfg(windows)]
use windows::{
    core::{w, HSTRING, Result, PCWSTR},
    Win32::{
        Foundation::{COLORREF, HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM},
        Graphics::{
            Direct2D::{
                Common::{
                    D2D_RECT_F, D2D_SIZE_U, D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_COLOR_F,
                    D2D1_PIXEL_FORMAT,
                },
                D2D1_BITMAP_INTERPOLATION_MODE_LINEAR,
                D2D1_BITMAP_INTERPOLATION_MODE_NEAREST_NEIGHBOR,
                D2D1_BITMAP_PROPERTIES, D2D1_FACTORY_TYPE_SINGLE_THREADED,
                D2D1_FEATURE_LEVEL_DEFAULT, D2D1_HWND_RENDER_TARGET_PROPERTIES,
                D2D1_PRESENT_OPTIONS_IMMEDIATELY, D2D1_ELLIPSE, D2D1_RENDER_TARGET_PROPERTIES,
                D2D1_ROUNDED_RECT, D2D1_RENDER_TARGET_TYPE_DEFAULT, D2D1_RENDER_TARGET_USAGE_NONE,
                D2D1CreateFactory, ID2D1Bitmap, ID2D1Factory, ID2D1HwndRenderTarget,
                ID2D1RenderTarget,
            },
            Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM,
            Gdi::{
                BeginPaint, CreateSolidBrush, DeleteObject, EndPaint, FillRect, FrameRect,
                InvalidateRect, SetBkMode, SetTextColor, TextOutW, HDC, HGDIOBJ, PAINTSTRUCT,
                TRANSPARENT,
            },
        },
        Storage::FileSystem::GetDriveTypeW,
        System::{
            Com::{CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED},
            LibraryLoader::GetModuleHandleW,
        },
        UI::{
            HiDpi::GetDpiForWindow,
            Input::KeyboardAndMouse::{
                GetKeyState, ReleaseCapture, SetCapture, VK_ADD, VK_CONTROL, VK_ESCAPE, VK_F5,
                VK_LEFT, VK_OEM_MINUS, VK_OEM_PLUS, VK_RIGHT, VK_SUBTRACT,
            },
            Shell::{DragAcceptFiles, DragFinish, DragQueryFileW, HDROP},
            WindowsAndMessaging::{
                AppendMenuW, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyMenu,
                DispatchMessageW, GetClientRect, GetCursorPos, GetMessageW,
                GetSystemMetrics, GetWindowLongPtrW, GetWindowPlacement, IDC_ARROW, IDYES,
                IsIconic, KillTimer, LoadCursorW, MB_ICONERROR,
                MB_ICONWARNING, MB_OK, MB_YESNO, MF_GRAYED, MF_SEPARATOR,
                MF_STRING, MF_POPUP, MSG, MessageBoxW, PostMessageW, PostQuitMessage, RegisterClassW,
                SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN, SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN,
                SW_SHOWMAXIMIZED, SetTimer, SetWindowLongPtrW, ShowWindow,
                SetWindowPos, SetWindowTextW, SWP_NOACTIVATE, SWP_NOZORDER,
                TPM_RETURNCMD, TPM_RIGHTBUTTON, TrackPopupMenu,
                TranslateMessage, WINDOW_EX_STYLE, WM_ACTIVATE, WM_COMMAND, WM_CREATE, WM_DESTROY,
                WM_DPICHANGED, WM_DISPLAYCHANGE, WM_DROPFILES, WM_ERASEBKGND, WM_EXITSIZEMOVE, WM_KEYDOWN,
                WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE,
                WM_MOUSEWHEEL, WM_NCCREATE, WM_NCDESTROY, WM_PAINT, WM_RBUTTONUP, WM_SIZE,
                WM_TIMER, WNDCLASSW, WINDOWPLACEMENT,
                WS_CLIPCHILDREN, WS_CLIPSIBLINGS, WS_OVERLAPPEDWINDOW, WS_VISIBLE,
            },
        },
    },
};

#[cfg(windows)]
use windows_numerics::Vector2 as POINT_F;

#[cfg(windows)]
use crate::{
    gallery_cache::{CachedThumbnail, ThumbnailCache, ThumbnailKey},
    ico_export,
    native_dialog::{self, DialogFilter},
    renderer::{
        dynamic_image_to_premultiplied_bgra, load_file_state, render_surface_for_view,
        render_thumbnail, rgba_to_premultiplied_bgra, scan_image_dir_with_stamps,
        RenderSurface,
    },
    state::{AppSettings, BitmapFormat, FileCache, FileKind, FileState, ThemeChoice, ThumbnailSize},
    thumbnail_store,
    viewer::{ViewBackground, ViewTransform},
};

#[cfg(windows)]
const CLASS_NAME: PCWSTR = w!("ImageViewerNativeMainWindow");
#[cfg(windows)]
const WINDOW_TITLE: PCWSTR = w!("ImageViewer");
#[cfg(windows)]
const TOOLBAR_WIDTH: i32 = 100;
#[cfg(windows)]
const STATUS_HEIGHT: i32 = 28;
#[cfg(windows)]
const BUTTON_W: i32 = 84;
#[cfg(windows)]
const BUTTON_H: i32 = 24;
#[cfg(windows)]
const BUTTON_GAP: i32 = 4;

#[cfg(windows)]
const ID_OPEN: u16 = 1001;
#[cfg(windows)]
const ID_OPEN_DIR: u16 = 1002;
#[cfg(windows)]
const ID_GALLERY: u16 = 1003;
#[cfg(windows)]
const ID_SAVE_AS: u16 = 1004;
#[cfg(windows)]
const ID_THEME: u16 = 1005;
#[cfg(windows)]
const ID_THUMB_SIZE: u16 = 1006;
#[cfg(windows)]
const ID_ZOOM_IN: u16 = 1007;
#[cfg(windows)]
const ID_ZOOM_OUT: u16 = 1008;
#[cfg(windows)]
const ID_FIT: u16 = 1009;
#[cfg(windows)]
const ID_ACTUAL: u16 = 1010;
#[cfg(windows)]
const ID_ROTATE_LEFT: u16 = 1011;
#[cfg(windows)]
const ID_ROTATE_RIGHT: u16 = 1012;
#[cfg(windows)]
const ID_TOGGLE_TOOLBAR: u16 = 1013;
#[cfg(windows)]
const ID_TOGGLE_STATUS_BAR: u16 = 1014;
#[cfg(windows)]
const ID_EXPORT_ICO: u16 = 1015;
#[cfg(windows)]
const ID_EXPORT_ICO_ALL: u16 = 1016;
#[cfg(windows)]
const ID_PREV_FRAME: u16 = 1017;
#[cfg(windows)]
const ID_NEXT_FRAME: u16 = 1018;
/// 最近文件菜单项起始 ID（最多 20 个）
#[cfg(windows)]
const ID_RECENT_BASE: u16 = 2000;

/// 后台缩略图线程 → UI 线程的完成通知（WM_APP + 1）。
#[cfg(windows)]
const WM_APP_THUMB_READY: u32 = 0x8000 + 1;

/// 缩略图超时看门狗定时器（1 秒检查一次）。
#[cfg(windows)]
const TIMER_THUMB_WATCHDOG: usize = 1;
/// SVG 缩放/窗口变化后的重光栅防抖定时器
#[cfg(windows)]
const TIMER_SVG_RASTER: usize = 2;
#[cfg(windows)]
const SVG_RASTER_DELAY_MS: u32 = 180;

/// 缩略图加载请求（UI → 后台线程）
#[cfg(windows)]
struct ThumbRequest {
    /// 请求 id：用于超时/过期结果的去重
    id: u64,
    path: PathBuf,
    size: u32,
    /// 目录/尺寸代际：过期请求的结果会被 UI 线程丢弃
    epoch: u64,
    /// mtime ^ size，用于磁盘缓存失效
    stamp: u64,
    /// 网络路径：优先尝试 Shell 缩略图缓存
    use_shell: bool,
}

/// 缩略图加载结果（后台线程 → UI）
#[cfg(windows)]
enum ThumbOutcome {
    Ready {
        id: u64,
        path: PathBuf,
        size: u32,
        epoch: u64,
        width: u32,
        height: u32,
        rgba: Vec<u8>,
    },
    Failed {
        id: u64,
        path: PathBuf,
        size: u32,
        epoch: u64,
    },
}

/// 后台缩略图加载器：有界请求队列 + 固定数量 worker。
///
/// 关键点：所有文件 I/O / 解码都在 worker 线程完成，UI 线程只做内存查询；
/// 结果通过 `PostMessageW(WM_APP_THUMB_READY)` 通知，绘制路径绝不阻塞。
#[cfg(windows)]
struct ThumbnailWorker {
    tx: mpsc::SyncSender<ThumbRequest>,
    rx: mpsc::Receiver<ThumbOutcome>,
    _threads: Vec<JoinHandle<()>>,
}

#[cfg(windows)]
impl ThumbnailWorker {
    fn new(hwnd: HWND, worker_count: usize, cache_dir: PathBuf) -> Self {
        let (request_tx, request_rx) = mpsc::sync_channel::<ThumbRequest>(128);
        let (result_tx, result_rx) = mpsc::channel::<ThumbOutcome>();
        let hwnd_raw = hwnd.0 as isize;
        let worker_count = worker_count.max(1);

        let mut threads = Vec::new();
        let mut worker_txs = Vec::with_capacity(worker_count);

        for _ in 0..worker_count {
            // 每个 worker 拥有自己的 Receiver，避免多个线程在同一个 Mutex 上排队
            // 等待 recv（旧实现实际退化为单线程解码）。worker 队列无界，由外层
            // 128 容量的请求队列控制总量，避免一个慢 worker 阻塞分发。
            let (worker_tx, worker_rx) = mpsc::channel::<ThumbRequest>();
            worker_txs.push(worker_tx);

            let result_tx = result_tx.clone();
            let cache_dir = cache_dir.clone();
            threads.push(std::thread::spawn(move || {
                // worker 线程需要自己的 COM 初始化（Shell 缩略图 / WIC 用）
                unsafe {
                    let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
                }

                while let Ok(request) = worker_rx.recv() {
                    // 1) 磁盘缓存（网络文件夹第二次访问零传输）
                    let disk = thumbnail_store::load(
                        &cache_dir,
                        &request.path,
                        request.size,
                        request.stamp,
                    );
                    let from_disk = disk.is_some();

                    // 2) 网络路径优先用 Explorer 的 Shell 缩略图缓存（命中则零网络）
                    let shell = if disk.is_none() && request.use_shell {
                        crate::shell_thumb::thumbnail(&request.path, request.size, true)
                    } else {
                        None
                    };

                    // 3) 都未命中才真正解码；坏图 panic 不应杀死 worker
                    let decoded = match disk.or(shell) {
                        Some(surface) => Ok(surface),
                        None => std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                            render_thumbnail(&request.path, request.size)
                        }))
                        .unwrap_or_else(|_| Err("缩略图解码发生 panic".to_string())),
                    };

                    let outcome = match decoded {
                        Ok(thumb) => {
                            if !from_disk {
                                thumbnail_store::store(
                                    &cache_dir,
                                    &request.path,
                                    request.size,
                                    request.stamp,
                                    &thumb,
                                );
                            }
                            ThumbOutcome::Ready {
                                id: request.id,
                                path: request.path,
                                size: request.size,
                                epoch: request.epoch,
                                width: thumb.width,
                                height: thumb.height,
                                rgba: thumb.rgba,
                            }
                        }
                        Err(_) => ThumbOutcome::Failed {
                            id: request.id,
                            path: request.path,
                            size: request.size,
                            epoch: request.epoch,
                        },
                    };

                    if result_tx.send(outcome).is_err() {
                        break;
                    }
                    unsafe {
                        let _ = PostMessageW(
                            Some(HWND(hwnd_raw as *mut c_void)),
                            WM_APP_THUMB_READY,
                            WPARAM(0),
                            LPARAM(0),
                        );
                    }
                }

                unsafe {
                    CoUninitialize();
                }
            }));
        }

        // 分发线程：从统一入口按轮询把请求投递给空闲 worker。
        // worker 自己的 channel 有界，某个 worker 忙时自然形成背压。
        threads.push(std::thread::spawn(move || {
            let mut index = 0usize;
            while let Ok(request) = request_rx.recv() {
                let Some(tx) = worker_txs.get(index % worker_txs.len()) else {
                    break;
                };
                if tx.send(request).is_err() {
                    break;
                }
                index = index.wrapping_add(1);
            }
            // 退出时 drop(worker_txs)，worker 读完队列后自然结束
        }));

        Self {
            tx: request_tx,
            rx: result_rx,
            _threads: threads,
        }
    }
}

#[cfg(windows)]
#[derive(Clone, Copy, PartialEq, Eq)]
enum ToolbarAction {
    Open,
    OpenDir,
    ToggleGallery,
    SaveAs,
    ToggleTheme,
    CycleThumb,
    ZoomIn,
    ZoomOut,
    Fit,
    Actual,
}

#[cfg(windows)]
struct ToolbarItem {
    action: ToolbarAction,
    label: String,
    enabled: bool,
    separator_after: bool,
}

#[cfg(windows)]
#[derive(Clone, Copy)]
struct GalleryMetrics {
    origin_x: f32,
    origin_y: f32,
    tile_w: f32,
    tile_h: f32,
    thumb_box: f32,
    columns: usize,
    count: usize,
}

#[cfg(windows)]
struct NativeAppState {
    factory: ID2D1Factory,
    render_target: Option<ID2D1HwndRenderTarget>,
    bitmap: Option<ID2D1Bitmap>,
    bgra: Vec<u8>,
    image_width: u32,
    image_height: u32,
    content_width: u32,
    content_height: u32,
    file_state: Option<FileState>,
    /// 当前图像是否被就地修改（旋转等），用于标题栏 `*` 提示
    modified: bool,
    view_transform: ViewTransform,
    background: ViewBackground,
    settings: AppSettings,
    toolbar_visible: bool,
    status_bar_visible: bool,
    status_text: String,
    panning: bool,
    mouse_hover_prev: bool,
    mouse_hover_next: bool,
    last_cursor: POINT,
    selected_ico_frame: usize,
    gallery_mode: bool,
    gallery_dir: Option<PathBuf>,
    gallery_entries: Vec<PathBuf>,
    gallery_scroll_y: f32,
    thumbnail_size: ThumbnailSize,
    thumbnail_cache: ThumbnailCache,
    /// 后台缩略图加载器（在 WM_CREATE 时创建，需要 HWND 用于 PostMessage）
    thumbnail_worker: Option<ThumbnailWorker>,
    /// 已在队列/线程中的 (path, size)，避免重复请求
    thumb_in_flight: HashSet<(PathBuf, u32)>,
    /// 解码失败的 (path, size)，避免反复重试造成网络风暴
    thumb_failed: HashSet<(PathBuf, u32)>,
    /// 在途请求：id → 元数据，用于超时看门狗
    thumb_pending: HashMap<u64, PendingThumb>,
    /// 请求 id 自增
    thumb_next_id: u64,
    /// 代际：目录/尺寸变化时 +1，过期结果直接丢弃
    thumb_epoch: u64,
    /// 目录扫描时取得的失效戳（mtime ^ size），供磁盘缓存 key 使用
    gallery_stamps: HashMap<PathBuf, u64>,
    /// 当前目录是否网络路径（UNC / 映射网络驱动器）
    gallery_is_network: bool,
    /// 上次目录枚举时间，用于短 TTL 复用扫描结果
    gallery_scanned_at: Option<Instant>,
    /// 已上传 GPU 的缩略图缓存（target 重建/缩略图清空时整体清空）
    gpu_thumbs: HashMap<(PathBuf, u32), GpuThumbnail>,
}

#[cfg(windows)]
struct PendingThumb {
    path: PathBuf,
    size: u32,
    epoch: u64,
    started: Instant,
}

/// 已上传到 GPU 的缩略图位图，避免每次 WM_PAINT 重建。
#[cfg(windows)]
struct GpuThumbnail {
    bitmap: ID2D1Bitmap,
}

#[cfg(windows)]
pub fn run() -> Result<()> {
    register_window_class()?;

    // 文件对话框（IFileOpenDialog/IFileSaveDialog）与后续 WIC/Shell 缩略图
    // 都依赖 COM；全进程初始化一次即可。RPC_E_CHANGED_MODE 表示已初始化，忽略。
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
    }

    let settings = AppSettings::load();
    let restore_maximized = settings.window_maximized;
    let width = settings.window_width.max(320.0).round() as i32;
    let height = settings.window_height.max(240.0).round() as i32;

    // 恢复上次的外框位置；若位置已不在当前虚拟屏幕内则回到系统默认位置
    let (mut x, mut y) = (i32::MIN, i32::MIN);
    if let (Some(px), Some(py)) = (settings.window_x, settings.window_y) {
        if is_window_position_visible(px, py, width, height) {
            x = px;
            y = py;
        }
    }

    // 用 RefCell 包裹状态：消息处理期间独占借用；嵌套消息（模态对话框、
    // TrackPopupMenu 等）若重入，try_borrow_mut 会返回 None，改为交给
    // DefWindowProc，避免产生别名 &mut（原实现返回 &'static mut 的 UB 风险）。
    let state = Box::new(RefCell::new(NativeAppState::new(settings)?));
    let state_ptr = Box::into_raw(state);

    let hwnd = unsafe {
        CreateWindowExW(
            WINDOW_EX_STYLE(0),
            CLASS_NAME,
            WINDOW_TITLE,
            WS_OVERLAPPEDWINDOW | WS_VISIBLE | WS_CLIPCHILDREN | WS_CLIPSIBLINGS,
            x,
            y,
            width,
            height,
            None,
            None,
            Some(HINSTANCE(GetModuleHandleW(None)?.0)),
            Some(state_ptr as *const c_void),
        )
    }?;

    if restore_maximized {
        unsafe {
            let _ = ShowWindow(hwnd, SW_SHOWMAXIMIZED);
        }
    }

    if let Some(arg) = std::env::args().nth(1) {
        if let Some(mut state) = unsafe { app_state(hwnd) } {
            state.open_path(hwnd, PathBuf::from(arg));
        }
    }

    unsafe {
        let mut message = MSG::default();
        while GetMessageW(&mut message, None, 0, 0).into() {
            let _ = TranslateMessage(&message);
            DispatchMessageW(&message);
        }
        CoUninitialize();
    }

    Ok(())
}

#[cfg(not(windows))]
pub fn run() -> Result<(), String> {
    Err("原生版本仅支持 Windows".to_string())
}

#[cfg(windows)]
impl NativeAppState {
    fn new(settings: AppSettings) -> Result<Self> {
        let factory: ID2D1Factory = unsafe { D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)? };
        Ok(Self {
            factory,
            render_target: None,
            bitmap: None,
            bgra: Vec::new(),
            image_width: 0,
            image_height: 0,
            content_width: 0,
            content_height: 0,
            file_state: None,
            modified: false,
            view_transform: ViewTransform::default(),
            background: ViewBackground::Default,
            toolbar_visible: settings.toolbar_visible,
            status_bar_visible: settings.status_bar_visible,
            status_text: "打开图片或文件夹".to_string(),
            panning: false,
            mouse_hover_prev: false,
            mouse_hover_next: false,
            last_cursor: POINT::default(),
            selected_ico_frame: 0,
            gallery_mode: false,
            gallery_dir: settings.last_dir.clone(),
            gallery_entries: Vec::new(),
            gallery_scroll_y: 0.0,
            thumbnail_size: ThumbnailSize::Medium,
            thumbnail_cache: ThumbnailCache::new(512),
            thumbnail_worker: None,
            thumb_in_flight: HashSet::new(),
            thumb_failed: HashSet::new(),
            thumb_pending: HashMap::new(),
            thumb_next_id: 0,
            thumb_epoch: 0,
            gallery_stamps: HashMap::new(),
            gallery_is_network: false,
            gallery_scanned_at: None,
            gpu_thumbs: HashMap::new(),
            settings,
        })
    }

    /// 记录窗口外框位置/大小与最大化状态（使用 rcNormalPosition，最大化时也能拿到还原尺寸）。
    fn save_window_placement(&mut self, hwnd: HWND) {
        let mut placement = WINDOWPLACEMENT {
            length: std::mem::size_of::<WINDOWPLACEMENT>() as u32,
            ..Default::default()
        };
        if unsafe { GetWindowPlacement(hwnd, &mut placement) }.is_err() {
            return;
        }

        let rect = placement.rcNormalPosition;
        let width = rect.right - rect.left;
        let height = rect.bottom - rect.top;
        if width < 320 || height < 240 {
            return;
        }

        self.settings.window_x = Some(rect.left);
        self.settings.window_y = Some(rect.top);
        self.settings.window_width = width as f32;
        self.settings.window_height = height as f32;
        self.settings.window_maximized = placement.showCmd == SW_SHOWMAXIMIZED.0 as u32;
    }

    /// 丢弃 D2D target/bitmap 以及依赖它的 GPU 缩略图缓存，下一帧重建。
    fn reset_render_target(&mut self) {
        self.render_target = None;
        self.bitmap = None;
        self.gpu_thumbs.clear();
    }

    fn create_controls(&mut self, hwnd: HWND) -> Result<()> {
        unsafe {
            DragAcceptFiles(hwnd, true);
        }
        if self.thumbnail_worker.is_none() {
            // 4 个 worker；网络路径在 request_thumbnails 中把并发压到 2
            self.thumbnail_worker = Some(ThumbnailWorker::new(
                hwnd,
                4,
                thumbnail_store::cache_dir(),
            ));
            // 1 秒一次的超时看门狗（SMB 阻塞调用无法从 Rust 侧中断）
            unsafe {
                let _ = SetTimer(Some(hwnd), TIMER_THUMB_WATCHDOG, 1000, None);
            }
        }
        self.layout_controls(hwnd);
        self.sync_status(hwnd);
        Ok(())
    }

    fn layout_controls(&mut self, hwnd: HWND) {
        // 最小化时 client 为 0，不能把 render target 缩成 1×1；
        // 恢复时 WM_SIZE 会按实际尺寸重新 Resize。
        if unsafe { IsIconic(hwnd) }.as_bool() {
            return;
        }
        if let Some(target) = &self.render_target {
            let rect = self.render_rect(hwnd);
            unsafe {
                let _ = target.Resize(&D2D_SIZE_U {
                    width: (rect.right - rect.left).max(1) as u32,
                    height: (rect.bottom - rect.top).max(1) as u32,
                });
            }
        }
    }

    fn render_rect(&self, hwnd: HWND) -> RECT {
        let mut client = RECT::default();
        unsafe {
            let _ = GetClientRect(hwnd, &mut client);
        }
        let dpi = self.dpi(hwnd);
        let scale = dpi / 96.0;
        let toolbar_w = if self.toolbar_visible { (TOOLBAR_WIDTH as f32 * scale).round() as i32 } else { 0 };
        let status_h = if self.status_bar_visible { (STATUS_HEIGHT as f32 * scale).round() as i32 } else { 0 };

        RECT {
            left: 0,
            top: 0,
            right: (client.right - toolbar_w).max(1),
            bottom: (client.bottom - status_h).max(1),
        }
    }

    fn dpi(&self, hwnd: HWND) -> f32 {
        let dpi = unsafe { GetDpiForWindow(hwnd) };
        if dpi == 0 { 96.0 } else { dpi as f32 }
    }

    fn ensure_render_target(&mut self, hwnd: HWND) -> Result<()> {
        if self.render_target.is_some() {
            return Ok(());
        }
        let rect = self.render_rect(hwnd);
        let props = D2D1_RENDER_TARGET_PROPERTIES {
            r#type: D2D1_RENDER_TARGET_TYPE_DEFAULT,
            pixelFormat: D2D1_PIXEL_FORMAT {
                format: DXGI_FORMAT_B8G8R8A8_UNORM,
                alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
            },
            dpiX: 96.0, // Force 96 DPI for inner logical coordinates
            dpiY: 96.0,
            usage: D2D1_RENDER_TARGET_USAGE_NONE,
            minLevel: D2D1_FEATURE_LEVEL_DEFAULT,
        };
        let hwnd_props = D2D1_HWND_RENDER_TARGET_PROPERTIES {
            hwnd,
            pixelSize: D2D_SIZE_U {
                width: (rect.right - rect.left).max(1) as u32,
                height: (rect.bottom - rect.top).max(1) as u32,
            },
            presentOptions: D2D1_PRESENT_OPTIONS_IMMEDIATELY,
        };
        let target = unsafe { self.factory.CreateHwndRenderTarget(&props, &hwnd_props)? };
        self.render_target = Some(target);
        Ok(())
    }

    fn recreate_bitmap(&mut self, hwnd: HWND) -> Result<()> {
        let is_bitmap = self
            .file_state
            .as_ref()
            .map(|state| matches!(state.cache, FileCache::Bitmap(_)))
            .unwrap_or(false);

        // 位图源不长期保留 BGRA 副本：target 重建时按需从 DynamicImage 重新生成
        if self.bgra.is_empty() && is_bitmap {
            if let Some(FileState {
                cache: FileCache::Bitmap(image),
                ..
            }) = self.file_state.as_ref()
            {
                self.bgra = dynamic_image_to_premultiplied_bgra(image);
            }
        }

        if self.bgra.is_empty() || self.image_width == 0 || self.image_height == 0 {
            self.bitmap = None;
            return Ok(());
        }
        self.ensure_render_target(hwnd)?;
        let Some(target) = &self.render_target else {
            return Ok(());
        };
        let props = D2D1_BITMAP_PROPERTIES {
            pixelFormat: D2D1_PIXEL_FORMAT {
                format: DXGI_FORMAT_B8G8R8A8_UNORM,
                alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
            },
            dpiX: 96.0,
            dpiY: 96.0,
        };
        let bitmap = unsafe {
            target.CreateBitmap(
                D2D_SIZE_U {
                    width: self.image_width,
                    height: self.image_height,
                },
                Some(self.bgra.as_ptr() as *const c_void),
                self.image_width * 4,
                &props,
            )?
        };
        self.bitmap = Some(bitmap);
        // 位图源已有 FileCache::Bitmap 作为唯一完整副本；D2D bitmap 创建后即可释放 BGRA
        if is_bitmap {
            self.bgra.clear();
        }
        Ok(())
    }

    fn open_path(&mut self, hwnd: HWND, path: PathBuf) {
        match load_file_state(&path) {
            Ok(file_state) => {
                self.settings.add_recent_file(path.clone());
                self.settings.last_dir = path.parent().map(|parent| parent.to_path_buf());
                self.settings.save();
                self.view_transform.reset();
                self.file_state = Some(file_state);
                self.modified = false;
                self.selected_ico_frame = 0;
                self.gallery_mode = false;
                // 只有目录变化（或还没有扫描结果）时才重新枚举目录；
                // 方向键/点击切换同一目录内的图片不再触发 O(N) 网络 stat。
                if let Some(parent) = path.parent() {
                    let parent = parent.to_path_buf();
                    let needs_scan = self.gallery_dir.as_deref() != Some(parent.as_path())
                        || self.gallery_entries.is_empty();
                    self.gallery_dir = Some(parent.clone());
                    if needs_scan {
                        let scanned = scan_image_dir_with_stamps(&parent);
                        self.gallery_entries = scanned.paths;
                        self.gallery_stamps = scanned.stamps;
                        self.gallery_is_network = is_network_path(&parent);
                        self.gallery_scanned_at = Some(Instant::now());
                        self.clear_thumbnail_caches();
                    }
                }
                // 离开画廊：取消仍在队列/线程中的缩略图请求
                self.bump_thumbnail_epoch();
                if let Err(error) = self.sync_surface_from_state(hwnd, true) {
                    self.status_text = error;
                }
            }
            Err(error) => {
                self.file_state = None;
                self.bitmap = None;
                self.bgra.clear();
                self.status_text = error;
            }
        }
        self.sync_window_title(hwnd);
                        self.sync_status(hwnd);
        self.invalidate_all(hwnd);
    }

    fn sync_surface_from_state(&mut self, hwnd: HWND, fit_to_window: bool) -> std::result::Result<(), String> {
        let Some(file_state) = &self.file_state else {
            self.bitmap = None;
            self.bgra.clear();
            self.content_width = 0;
            self.content_height = 0;
            return Ok(());
        };

        let rect = self.render_rect(hwnd);
        let surface = render_surface_for_view(
            file_state,
            self.selected_ico_frame,
            (rect.right - rect.left).max(1) as u32,
            (rect.bottom - rect.top).max(1) as u32,
            self.view_transform.zoom,
        )?;
        self.apply_render_surface(hwnd, surface, fit_to_window);
        Ok(())
    }

    fn apply_render_surface(&mut self, hwnd: HWND, surface: RenderSurface, fit_to_window: bool) {
        // 显示尺寸与位图尺寸的对应关系：
        // * SVG：位图是按 zoom 光栅化的，显示尺寸仍用逻辑尺寸（base），避免二次缩放；
        // * 位图/ICO：位图就是当前帧，显示尺寸必须等于 surface，否则小帧会被拉伸模糊。
        let is_svg = self
            .file_state
            .as_ref()
            .map(|state| matches!(state.cache, FileCache::SvgBytes(_)))
            .unwrap_or(false);
        if is_svg {
            let (base_w, base_h) = self
                .file_state
                .as_ref()
                .and_then(|state| state.dimensions)
                .unwrap_or((surface.width, surface.height));
            self.content_width = base_w;
            self.content_height = base_h;
        } else {
            self.content_width = surface.width;
            self.content_height = surface.height;
        }
        self.image_width = surface.width;
        self.image_height = surface.height;
        self.bgra = surface
            .bgra
            .unwrap_or_else(|| rgba_to_premultiplied_bgra(&surface.rgba));
        self.bitmap = None;
        let _ = self.recreate_bitmap(hwnd);

        let render = self.render_rect(hwnd);
        if fit_to_window {
            self.view_transform.fit_to(
                self.content_width,
                self.content_height,
                (render.right - render.left).max(1) as f32,
                (render.bottom - render.top).max(1) as f32,
            );
        } else {
            self.view_transform.clamp_offset(
                self.content_width as f32,
                self.content_height as f32,
                (render.right - render.left).max(1) as f32,
                (render.bottom - render.top).max(1) as f32,
            );
        }

        self.status_text = self.build_file_status(surface.frame_count, surface.selected_frame);
                self.sync_status(hwnd);
        self.invalidate_render(hwnd);
        self.invalidate_status(hwnd);
    }

    fn build_file_status(&self, frame_count: usize, selected_frame: usize) -> String {
        let Some(file_state) = &self.file_state else {
            return "打开图片或文件夹".to_string();
        };
        let mut status = format!("{} | {}%", file_state.info_string(), self.view_transform.zoom_percent());
        if matches!(file_state.kind, FileKind::Bitmap(BitmapFormat::Gif)) {
            // 当前只解码首帧，明确告知用户不是动画播放
            status.push_str(" | 仅首帧");
        }
        if frame_count > 1 {
            status.push_str(&format!(" | 帧 {}/{}", selected_frame + 1, frame_count));
        }
        if file_state.skipped_frames > 0 {
            status.push_str(&format!(
                " | {} 帧解码失败",
                file_state.skipped_frames
            ));
        }
        status
    }

    fn toolbar_items(&self) -> Vec<ToolbarItem> {
        let has_file = self.file_state.is_some();
        let has_gallery = !self.gallery_entries.is_empty() || self.gallery_dir.is_some();

        vec![
            ToolbarItem { action: ToolbarAction::Open, label: "打开".to_string(), enabled: true, separator_after: false },
            ToolbarItem { action: ToolbarAction::OpenDir, label: "文件夹".to_string(), enabled: true, separator_after: false },
            ToolbarItem {
                action: ToolbarAction::ToggleGallery,
                label: if self.gallery_mode {
                    "查看"
                } else if has_gallery {
                    "返回"
                } else {
                    "画廊"
                }
                .to_string(),
                enabled: has_gallery,
                separator_after: true,
            },
            ToolbarItem { action: ToolbarAction::SaveAs, label: "另存为".to_string(), enabled: has_file, separator_after: false },
            ToolbarItem {
                action: ToolbarAction::ToggleTheme,
                label: match self.settings.theme {
                    ThemeChoice::Dark => "亮色",
                    ThemeChoice::Light => "暗色",
                }
                .to_string(),
                enabled: true,
                separator_after: false,
            },
            ToolbarItem {
                action: ToolbarAction::CycleThumb,
                label: format!("缩略图 {}", self.thumbnail_size.label()),
                enabled: self.gallery_mode || has_gallery,
                separator_after: true,
            },
            ToolbarItem { action: ToolbarAction::ZoomIn, label: "放大".to_string(), enabled: has_file && !self.gallery_mode, separator_after: false },
            ToolbarItem { action: ToolbarAction::ZoomOut, label: "缩小".to_string(), enabled: has_file && !self.gallery_mode, separator_after: false },
            ToolbarItem { action: ToolbarAction::Fit, label: "适应".to_string(), enabled: has_file && !self.gallery_mode, separator_after: false },
            ToolbarItem { action: ToolbarAction::Actual, label: "1:1".to_string(), enabled: has_file && !self.gallery_mode, separator_after: false },
        ]
    }

    fn toolbar_rect(&self, hwnd: HWND) -> RECT {
        let mut client = RECT::default();
        unsafe {
            let _ = GetClientRect(hwnd, &mut client);
        }
        let dpi = self.dpi(hwnd);
        let scale = dpi / 96.0;
        let toolbar_w = (TOOLBAR_WIDTH as f32 * scale).round() as i32;
        let status_h = if self.status_bar_visible { (STATUS_HEIGHT as f32 * scale).round() as i32 } else { 0 };

        RECT {
            left: (client.right - toolbar_w).max(0),
            top: 0,
            right: client.right,
            bottom: (client.bottom - status_h).max(0),
        }
    }

    fn status_rect(&self, hwnd: HWND) -> RECT {
        let mut client = RECT::default();
        unsafe {
            let _ = GetClientRect(hwnd, &mut client);
        }
        let dpi = self.dpi(hwnd);
        let scale = dpi / 96.0;
        let status_h = (STATUS_HEIGHT as f32 * scale).round() as i32;
        let top = (client.bottom - status_h).max(0);
        RECT {
            left: 0,
            top,
            right: client.right,
            bottom: client.bottom,
        }
    }

    fn is_point_in_rect(rect: &RECT, x: i32, y: i32) -> bool {
        x >= rect.left && x < rect.right && y >= rect.top && y < rect.bottom
    }

    fn toolbar_item_rects(&self, hwnd: HWND) -> Vec<(ToolbarItem, RECT)> {
        if !self.toolbar_visible {
            return Vec::new();
        }

        let dpi = self.dpi(hwnd);
        let scale = dpi / 96.0;
        let toolbar_w = (TOOLBAR_WIDTH as f32 * scale).round() as i32;
        let button_w = (BUTTON_W as f32 * scale).round() as i32;

        let items = self.toolbar_items();
        let panel = self.toolbar_rect(hwnd);
        let top_margin = (12.0 * scale).round() as i32;
        let separator_extra = (6.0 * scale).round() as i32;
        let separators = items
            .iter()
            .filter(|item| item.separator_after)
            .count() as i32;
        let count = items.len() as i32;

        let mut button_h = (BUTTON_H as f32 * scale).round() as i32;
        let mut button_gap = (BUTTON_GAP as f32 * scale).round() as i32;
        let available = (panel.bottom - panel.top - top_margin).max(1);
        let total = count * button_h
            + (count - 1).max(0) * button_gap
            + separators * separator_extra;
        if total > available {
            // 窗口较矮/高 DPI 时按比例压缩按钮高度与间距，保证全部按钮可见
            let factor = available as f32 / total as f32;
            button_h = ((button_h as f32 * factor).round() as i32).max(16);
            button_gap = ((button_gap as f32 * factor).round() as i32).max(2);
        }

        let mut top = panel.top + top_margin;
        let mut rects = Vec::new();
        for item in items {
            let left = panel.left + ((toolbar_w - button_w) / 2).max(0);
            let rect = RECT {
                left,
                top,
                right: left + button_w,
                bottom: top + button_h,
            };
            rects.push((item, rect));
            top += button_h + button_gap;
            if rects.last().map(|(item, _)| item.separator_after).unwrap_or(false) {
                top += separator_extra;
            }
        }
        rects
    }

    fn handle_toolbar_click(&mut self, hwnd: HWND, x: i32, y: i32) -> bool {
        for (item, rect) in self.toolbar_item_rects(hwnd) {
            if x >= rect.left && x < rect.right && y >= rect.top && y < rect.bottom {
                if item.enabled {
                    self.handle_toolbar_action(hwnd, item.action);
                }
                return true;
            }
        }
        false
    }

    fn handle_toolbar_action(&mut self, hwnd: HWND, action: ToolbarAction) {
        match action {
            ToolbarAction::Open => self.open_dialog(hwnd),
            ToolbarAction::OpenDir => self.open_directory_dialog(hwnd),
            ToolbarAction::ToggleGallery => self.show_gallery_for_current_context(hwnd),
            ToolbarAction::SaveAs => self.save_as_dialog(hwnd),
            ToolbarAction::ToggleTheme => self.toggle_theme(hwnd),
            ToolbarAction::CycleThumb => self.cycle_thumbnail_size(hwnd),
            ToolbarAction::ZoomIn => self.zoom_in(hwnd),
            ToolbarAction::ZoomOut => self.zoom_out(hwnd),
            ToolbarAction::Fit => self.fit_window(hwnd),
            ToolbarAction::Actual => self.actual_size(hwnd),
        }
    }

    fn rerasterize_vector_if_needed(&mut self, hwnd: HWND) {
        if self.gallery_mode {
            return;
        }
        if self
            .file_state
            .as_ref()
            .map(|state| matches!(state.cache, FileCache::SvgBytes(_)))
            .unwrap_or(false)
        {
            let _ = self.sync_surface_from_state(hwnd, false);
        }
    }

    /// 延迟重光栅 SVG：缩放/拖动窗口时先用旧光栅图按新缩放显示，
    /// 停止操作 180ms 后再按最终尺寸重新光栅化，避免每帧重光栅造成卡顿。
    fn schedule_svg_rerasterize(&self, hwnd: HWND) {
        let is_svg = self
            .file_state
            .as_ref()
            .map(|state| matches!(state.cache, FileCache::SvgBytes(_)))
            .unwrap_or(false);
        if !is_svg || self.gallery_mode {
            return;
        }
        unsafe {
            let _ = SetTimer(Some(hwnd), TIMER_SVG_RASTER, SVG_RASTER_DELAY_MS, None);
        }
    }

    fn prev_ico_frame(&mut self, hwnd: HWND) {
        let Some(FileState { cache: FileCache::Ico(frames), .. }) = self.file_state.as_ref() else {
            return;
        };
        if frames.is_empty() {
            return;
        }
        self.selected_ico_frame = if self.selected_ico_frame == 0 {
            frames.len() - 1
        } else {
            self.selected_ico_frame - 1
        };
        let _ = self.sync_surface_from_state(hwnd, false);
    }

    fn next_ico_frame(&mut self, hwnd: HWND) {
        let Some(FileState { cache: FileCache::Ico(frames), .. }) = self.file_state.as_ref() else {
            return;
        };
        if frames.is_empty() {
            return;
        }
        self.selected_ico_frame = (self.selected_ico_frame + 1) % frames.len();
        let _ = self.sync_surface_from_state(hwnd, false);
    }

    fn paint_chrome(&self, hdc: HDC, hwnd: HWND) {
        let dpi = self.dpi(hwnd);
        let scale = dpi / 96.0;

        if self.toolbar_visible {
            let panel = self.toolbar_rect(hwnd);
            fill_rect(hdc, &panel, if matches!(self.settings.theme, ThemeChoice::Dark) {
                rgb(18, 22, 28)
            } else {
                rgb(244, 246, 249)
            });

            for (item, rect) in self.toolbar_item_rects(hwnd) {
                let fill = if item.enabled {
                    if matches!(self.settings.theme, ThemeChoice::Dark) {
                        rgb(34, 40, 49)
                    } else {
                        rgb(255, 255, 255)
                    }
                } else if matches!(self.settings.theme, ThemeChoice::Dark) {
                    rgb(22, 26, 32)
                } else {
                    rgb(235, 238, 242)
                };
                let border = if matches!(self.settings.theme, ThemeChoice::Dark) {
                    rgb(56, 63, 72)
                } else {
                    rgb(206, 212, 220)
                };
                fill_rect(hdc, &rect, fill);
                frame_rect(hdc, &rect, border);
                let text_y = rect.top
                    + ((rect.bottom - rect.top) - (14.0 * scale).round() as i32).max(0) / 2;
                draw_text_line(
                    hdc,
                    rect.left + (10.0 * scale).round() as i32,
                    text_y,
                    &item.label,
                    if item.enabled {
                        if matches!(self.settings.theme, ThemeChoice::Dark) {
                            rgb(236, 240, 244)
                        } else {
                            rgb(42, 48, 58)
                        }
                    } else if matches!(self.settings.theme, ThemeChoice::Dark) {
                        rgb(122, 128, 138)
                    } else {
                        rgb(140, 146, 156)
                    },
                );
            }
        }

        if self.status_bar_visible {
            let status = self.status_rect(hwnd);
            fill_rect(hdc, &status, if matches!(self.settings.theme, ThemeChoice::Dark) {
                rgb(16, 19, 24)
            } else {
                rgb(248, 249, 251)
            });
            draw_text_line(
                hdc,
                status.left + (12.0 * scale).round() as i32,
                status.top + (7.0 * scale).round() as i32,
                &self.status_text,
                if matches!(self.settings.theme, ThemeChoice::Dark) {
                    rgb(220, 225, 232)
                } else {
                    rgb(48, 54, 64)
                },
            );
        }
    }

    fn open_dialog(&mut self, hwnd: HWND) {
        let filters = [DialogFilter {
            name: "图片",
            extensions: &["png", "jpg", "jpeg", "bmp", "webp", "gif", "svg", "ico"],
        }];
        if let Some(path) = native_dialog::pick_file(
            hwnd,
            "打开图片",
            &filters,
            self.settings.last_dir.as_deref(),
        ) {
            self.open_path(hwnd, path);
        }
    }

    fn open_directory_dialog(&mut self, hwnd: HWND) {
        if let Some(dir) =
            native_dialog::pick_folder(hwnd, "打开文件夹", self.settings.last_dir.as_deref())
        {
            self.open_gallery(hwnd, dir);
        }
    }

    fn open_gallery(&mut self, hwnd: HWND, dir: PathBuf) {
        let same_dir = self.gallery_dir.as_deref() == Some(dir.as_path());
        let cache_fresh = self
            .gallery_scanned_at
            .map(|scanned| scanned.elapsed() < Duration::from_secs(30))
            .unwrap_or(false);
        let reuse = same_dir && cache_fresh && !self.gallery_entries.is_empty();

        if !reuse {
            let scanned = scan_image_dir_with_stamps(&dir);
            self.gallery_entries = scanned.paths;
            self.gallery_stamps = scanned.stamps;
            self.gallery_is_network = is_network_path(&dir);
            self.gallery_scanned_at = Some(Instant::now());
            self.clear_thumbnail_caches();
        }

        self.gallery_dir = Some(dir.clone());
        self.gallery_mode = true;
        self.gallery_scroll_y = 0.0;
        self.bump_thumbnail_epoch();
        self.settings.last_dir = Some(dir);
        self.settings.save();
        self.status_text = self.gallery_status_text();
        self.sync_window_title(hwnd);
                        self.sync_status(hwnd);
        self.invalidate_all(hwnd);
    }

    fn refresh_gallery(&mut self, hwnd: HWND) {
        if self.gallery_mode {
            if let Some(dir) = self.gallery_dir.clone() {
                let scanned = scan_image_dir_with_stamps(&dir);
                self.gallery_entries = scanned.paths;
                self.gallery_stamps = scanned.stamps;
                self.gallery_is_network = is_network_path(&dir);
                self.gallery_scanned_at = Some(Instant::now());
                self.clear_thumbnail_caches();
                self.bump_thumbnail_epoch();
                self.gallery_scroll_y = 0.0;
                self.status_text = self.gallery_status_text();
                self.sync_status(hwnd);
                self.invalidate_all(hwnd);
            }
        } else if let Some(path) = self.file_state.as_ref().map(|state| state.path.clone()) {
            self.open_path(hwnd, path);
        }
    }

    fn clear_thumbnail_caches(&mut self) {
        self.thumbnail_cache.clear();
        self.gpu_thumbs.clear();
    }

    /// 递增缩略图代际：丢弃旧目录/旧尺寸的在途结果，并允许失败项重试。
    fn bump_thumbnail_epoch(&mut self) {        self.thumb_epoch = self.thumb_epoch.wrapping_add(1);
        self.thumb_in_flight.clear();
        self.thumb_failed.clear();
        self.thumb_pending.clear();
    }

    /// 从查看模式返回画廊：保留原来的滚动位置与目录扫描结果，
    /// 不触发重新枚举（网络目录尤其重要），也不把用户带回第一行。
    fn return_to_gallery(&mut self, hwnd: HWND) -> bool {
        if self.gallery_mode || self.gallery_dir.is_none() {
            return false;
        }
        self.gallery_mode = true;
        self.gallery_scroll_y = self
            .gallery_scroll_y
            .clamp(0.0, self.max_gallery_scroll(hwnd));
        self.bump_thumbnail_epoch();
        self.status_text = self.gallery_status_text();
        self.sync_window_title(hwnd);
        self.sync_status(hwnd);
        self.invalidate_all(hwnd);
        true
    }

    fn show_gallery_for_current_context(&mut self, hwnd: HWND) {
        if self.gallery_mode {
            self.gallery_mode = false;
            self.bump_thumbnail_epoch();
            let _ = self.sync_surface_from_state(hwnd, false);
            self.sync_window_title(hwnd);
        } else {
            // 没有画廊上下文时按钮/菜单本来就是禁用的，这里静默忽略。
            self.return_to_gallery(hwnd);
        }
    }

    fn cycle_thumbnail_size(&mut self, hwnd: HWND) {
        self.thumbnail_size = match self.thumbnail_size {
            ThumbnailSize::Small => ThumbnailSize::Medium,
            ThumbnailSize::Medium => ThumbnailSize::Large,
            ThumbnailSize::Large => ThumbnailSize::Small,
        };
        self.clear_thumbnail_caches();
        self.bump_thumbnail_epoch();
        self.status_text = if self.gallery_mode {
            self.gallery_status_text()
        } else {
            self.status_text.clone()
        };
                self.sync_status(hwnd);
        self.invalidate_render(hwnd);
        self.invalidate_status(hwnd);
    }

    fn save_as_dialog(&mut self, hwnd: HWND) {
        let Some(file_state) = self.file_state.as_ref() else {
            return;
        };

        let filename = file_state
            .path
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("image")
            .to_string();
        let stem = file_state
            .path
            .file_stem()
            .and_then(|name| name.to_str())
            .unwrap_or("image")
            .to_string();

        let (default_name, default_extension, filters): (String, &str, Vec<DialogFilter>) =
            match &file_state.cache {
                FileCache::Ico(_) => {
                    // ICO 源只能导出“当前帧”的 PNG，默认文件名明确标注，避免
                    // 存成 xxx.ico 却实际是 PNG 的误导。
                    (
                        format!("{stem}_frame.png"),
                        "png",
                        vec![DialogFilter {
                            name: "PNG（单帧）",
                            extensions: &["png"],
                        }],
                    )
                }
                FileCache::Bitmap(_) => {
                    // 与可写出的编码格式对齐：WebP/GIF 不能写出，默认另存为 PNG，
                    // 避免出现 .webp/.gif 文件里实际是 PNG 数据的情况。
                    let source_ext = file_state
                        .path
                        .extension()
                        .and_then(|ext| ext.to_str())
                        .unwrap_or("")
                        .to_ascii_lowercase();
                    let default_ext = match source_ext.as_str() {
                        "jpg" | "jpeg" => "jpg",
                        "bmp" => "bmp",
                        _ => "png",
                    };
                    (
                        format!("{stem}.{default_ext}"),
                        default_ext,
                        vec![
                            DialogFilter {
                                name: "PNG",
                                extensions: &["png"],
                            },
                            DialogFilter {
                                name: "JPEG",
                                extensions: &["jpg", "jpeg"],
                            },
                            DialogFilter {
                                name: "BMP",
                                extensions: &["bmp"],
                            },
                        ],
                    )
                }
                FileCache::SvgBytes(_) => (
                    filename.clone(),
                    "svg",
                    vec![DialogFilter {
                        name: "SVG",
                        extensions: &["svg"],
                    }],
                ),
            };

        if let Some(mut path) = native_dialog::save_file(
            hwnd,
            "另存为",
            &filters,
            &default_name,
            default_extension,
            self.settings.last_dir.as_deref(),
        ) {
            // 统一按“实际写入的内容”修正扩展名：对话框过滤/默认扩展名都只是建议，
            // 用户手输的后缀不能覆盖真实编码格式，否则会生成内容与后缀不符的坏文件。
            match &file_state.cache {
                FileCache::Ico(_) => {
                    let _ = path.set_extension("png");
                }
                FileCache::SvgBytes(_) => {
                    let _ = path.set_extension("svg");
                }
                // 位图分支在下面按扩展名选择编码器，未知后缀会改写为 png
                FileCache::Bitmap(_) => {}
            }
            let result = match &file_state.cache {
                FileCache::Bitmap(image) => {
                    let extension = path
                        .extension()
                        .and_then(|ext| ext.to_str())
                        .unwrap_or("png")
                        .to_ascii_lowercase();
                    let format = match extension.as_str() {
                        "jpg" | "jpeg" => image::ImageFormat::Jpeg,
                        "bmp" => image::ImageFormat::Bmp,
                        "png" => image::ImageFormat::Png,
                        _ => {
                            // 用户手输的扩展名无法编码时，落盘为 PNG 并修正文件名
                            path.set_extension("png");
                            image::ImageFormat::Png
                        }
                    };
                    image.save_with_format(&path, format).map_err(|error| error.to_string())
                }
                FileCache::SvgBytes(bytes) => std::fs::write(&path, bytes).map_err(|error| error.to_string()),
                FileCache::Ico(_) => {
                    let surface = render_surface_for_view(
                        file_state,
                        self.selected_ico_frame,
                        self.content_width.max(1),
                        self.content_height.max(1),
                        self.view_transform.zoom,
                    );
                    match surface {
                        Ok(surface) => {
                            let image = image::RgbaImage::from_raw(surface.width, surface.height, surface.rgba)
                                .ok_or_else(|| "图标帧缓冲区无效".to_string())
                                .map(image::DynamicImage::ImageRgba8);
                            image.and_then(|image| {
                                image
                                    .save_with_format(&path, image::ImageFormat::Png)
                                    .map_err(|error| error.to_string())
                            })
                        }
                        Err(error) => Err(error),
                    }
                }
            };

            let saved = result.is_ok();
            self.status_text = match result {
                Ok(_) => format!("已保存：{}", path.display()),
                Err(error) => format!("保存失败：{error}"),
            };
            if saved {
                self.modified = false;
                self.sync_window_title(hwnd);
            }
            self.sync_status(hwnd);
            self.invalidate_status(hwnd);
        }
    }

    fn export_ico_dialog(&mut self, hwnd: HWND, all_sizes: bool) {
        let Some(file_state) = self.file_state.as_ref() else {
            return;
        };

        let stem = file_state
            .path
            .file_stem()
            .and_then(|name| name.to_str())
            .unwrap_or("image")
            .to_string();

        // 源图：位图直接克隆；SVG/ICO 取当前渲染帧
        let source: image::DynamicImage = match &file_state.cache {
            FileCache::Bitmap(image) => image.clone(),
            FileCache::SvgBytes(_) | FileCache::Ico(_) => {
                let surface = match render_surface_for_view(
                    file_state,
                    self.selected_ico_frame,
                    self.content_width.max(1),
                    self.content_height.max(1),
                    1.0,
                ) {
                    Ok(surface) => surface,
                    Err(error) => {
                        self.status_text = format!("导出 ICO 失败：{error}");
                        self.sync_status(hwnd);
                        self.invalidate_status(hwnd);
                        return;
                    }
                };
                let Some(image) =
                    image::RgbaImage::from_raw(surface.width, surface.height, surface.rgba)
                else {
                    self.status_text = "导出 ICO 失败：帧缓冲区无效".to_string();
                    self.sync_status(hwnd);
                    self.invalidate_status(hwnd);
                    return;
                };
                image::DynamicImage::ImageRgba8(image)
            }
        };

        let sizes: &[u32] = if all_sizes {
            ico_export::ICO_SIZES
        } else {
            ico_export::DEFAULT_ICO_SIZES
        };
        let max_size = sizes.iter().copied().max().unwrap_or(256);
        if ico_export::would_upscale(&source, max_size) {
            let text = format!(
                "源图最长边小于 {max_size}px，导出会放大并可能降低清晰度。继续？"
            );
            let answer = unsafe {
                MessageBoxW(
                    Some(hwnd),
                    &HSTRING::from(text),
                    &HSTRING::from("导出 ICO"),
                    MB_ICONWARNING | MB_YESNO,
                )
            };
            if answer != IDYES {
                return;
            }
        }

        let filters = [DialogFilter {
            name: "ICO",
            extensions: &["ico"],
        }];
        let default_name = format!("{stem}.ico");
        let Some(mut path) = native_dialog::save_file(
            hwnd,
            "导出 ICO",
            &filters,
            &default_name,
            "ico",
            self.settings.last_dir.as_deref(),
        ) else {
            return;
        };
        if path.extension().is_none() {
            path.set_extension("ico");
        }

        match ico_export::write_multi_size_ico(&path, &source, sizes) {
            Ok(()) => {
                self.status_text = format!("已导出 ICO：{}", path.display());
            }
            Err(error) => {
                let message = format!("导出 ICO 失败：{error}");
                self.status_text = message.clone();
                unsafe {
                    let _ = MessageBoxW(
                        Some(hwnd),
                        &HSTRING::from(message),
                        &HSTRING::from("导出 ICO"),
                        MB_ICONERROR | MB_OK,
                    );
                }
            }
        }
        self.sync_status(hwnd);
        self.invalidate_status(hwnd);
    }

    fn toggle_theme(&mut self, hwnd: HWND) {
        self.settings.theme = self.settings.theme.toggle();
        self.settings.save();
                self.sync_status(hwnd);
        self.invalidate_all(hwnd);
    }

    fn toggle_toolbar(&mut self, hwnd: HWND) {
        self.toolbar_visible = !self.toolbar_visible;
        self.settings.toolbar_visible = self.toolbar_visible;
        self.settings.save();
        self.layout_controls(hwnd);
        self.invalidate_all(hwnd);
    }

    fn toggle_status_bar(&mut self, hwnd: HWND) {
        self.status_bar_visible = !self.status_bar_visible;
        self.settings.status_bar_visible = self.status_bar_visible;
        self.settings.save();
        self.layout_controls(hwnd);
        if !self.gallery_mode && self.file_state.is_some() {
            self.clamp_view_offset(hwnd);
        }
        self.invalidate_all(hwnd);
    }

    fn zoom_in(&mut self, hwnd: HWND) {
        self.zoom_about_render_center(true);
        self.clamp_view_offset(hwnd);
        self.schedule_svg_rerasterize(hwnd);
        self.update_status_from_file(hwnd);
    }

    fn zoom_out(&mut self, hwnd: HWND) {
        self.zoom_about_render_center(false);
        self.clamp_view_offset(hwnd);
        self.schedule_svg_rerasterize(hwnd);
        self.update_status_from_file(hwnd);
    }

    fn fit_window(&mut self, hwnd: HWND) {
        if self.image_width == 0 || self.image_height == 0 {
            return;
        }
        let rect = self.render_rect(hwnd);
        self.view_transform.fit_to(
            self.content_width,
            self.content_height,
            (rect.right - rect.left).max(1) as f32,
            (rect.bottom - rect.top).max(1) as f32,
        );
        self.schedule_svg_rerasterize(hwnd);
        self.update_status_from_file(hwnd);
    }

    fn actual_size(&mut self, hwnd: HWND) {
        self.view_transform.reset();
        self.clamp_view_offset(hwnd);
        self.schedule_svg_rerasterize(hwnd);
        self.update_status_from_file(hwnd);
    }

    fn rotate_cw(&mut self, hwnd: HWND) {
        let mut rotated = false;
        if let Some(file_state) = &mut self.file_state {
            if let FileCache::Bitmap(image) = &mut file_state.cache {
                *image = image.rotate90();
                file_state.dimensions = Some((image.width(), image.height()));
                let _ = self.sync_surface_from_state(hwnd, true);
                rotated = true;
            }
        }
        if rotated {
            self.modified = true;
            self.sync_window_title(hwnd);
        }
    }

    fn rotate_ccw(&mut self, hwnd: HWND) {
        let mut rotated = false;
        if let Some(file_state) = &mut self.file_state {
            if let FileCache::Bitmap(image) = &mut file_state.cache {
                *image = image.rotate270();
                file_state.dimensions = Some((image.width(), image.height()));
                let _ = self.sync_surface_from_state(hwnd, true);
                rotated = true;
            }
        }
        if rotated {
            self.modified = true;
            self.sync_window_title(hwnd);
        }
    }

    fn gallery_status_text(&self) -> String {
        let mut text = format!(
            "画廊 | {} 个文件 | 缩略图 {}",
            self.gallery_entries.len(),
            self.thumbnail_size.label()
        );
        if !self.thumb_failed.is_empty() {
            text.push_str(&format!(" | {} 张失败", self.thumb_failed.len()));
        }
        text
    }

    fn update_status_from_file(&mut self, hwnd: HWND) {
        if self.gallery_mode {
            self.status_text = self.gallery_status_text();
        } else if let Some(file_state) = &self.file_state {
            let frame_count = match &file_state.cache {
                FileCache::Ico(frames) => frames.len(),
                _ => 1,
            };
            self.status_text = self.build_file_status(frame_count, self.selected_ico_frame.min(frame_count.saturating_sub(1)));
        }
        self.sync_status(hwnd);
        self.invalidate_render(hwnd);
        self.invalidate_status(hwnd);
    }

    fn sync_status(&self, _hwnd: HWND) {
        let _ = HSTRING::from(&self.status_text);
    }

    fn sync_window_title(&self, hwnd: HWND) {
        let title = if self.gallery_mode {
            if let Some(dir) = &self.gallery_dir {
                format!("ImageViewer - {}", dir.display())
            } else {
                "ImageViewer".to_string()
            }
        } else if let Some(file_state) = &self.file_state {
            let name = file_state
                .path
                .file_name()
                .and_then(|value| value.to_str())
                .unwrap_or("ImageViewer");
            let marker = if self.modified { " *" } else { "" };
            format!("ImageViewer - {}{}", name, marker)
        } else {
            "ImageViewer".to_string()
        };
        let wide = HSTRING::from(title);
        unsafe {
            let _ = SetWindowTextW(hwnd, &wide);
        }
    }

    fn invalidate_all(&self, hwnd: HWND) {
        unsafe {
            let _ = InvalidateRect(Some(hwnd), None, false);
        }
    }

    fn invalidate_render(&self, hwnd: HWND) {
        let rect = self.render_rect(hwnd);
        unsafe {
            let _ = InvalidateRect(Some(hwnd), Some(&rect), false);
        }
    }

    fn invalidate_status(&self, hwnd: HWND) {
        if !self.status_bar_visible {
            return;
        }
        let rect = self.status_rect(hwnd);
        unsafe {
            let _ = InvalidateRect(Some(hwnd), Some(&rect), false);
        }
    }

    fn clamp_view_offset(&mut self, hwnd: HWND) {
        let rect = self.render_rect(hwnd);
        self.view_transform.clamp_offset(
            self.content_width as f32,
            self.content_height as f32,
            (rect.right - rect.left).max(1) as f32,
            (rect.bottom - rect.top).max(1) as f32,
        );
    }

    fn zoom_about_render_center(&mut self, is_zoom_in: bool) {
        let old_zoom = self.view_transform.zoom;
        if is_zoom_in {
            self.view_transform.zoom_in();
        } else {
            self.view_transform.zoom_out();
        }
        let new_zoom = self.view_transform.zoom;

        if old_zoom > 0.0 {
            let ratio = new_zoom / old_zoom;
            // 保持相对于中心的偏移比例，这样缩放看起来是向中心收缩或扩展的
            self.view_transform.offset_x *= ratio;
            self.view_transform.offset_y *= ratio;
        }
    }

    fn can_pan(&self, hwnd: HWND) -> bool {
        if self.file_state.is_none() || self.gallery_mode {
            return false;
        }
        let scaled_w = self.content_width as f32 * self.view_transform.zoom;
        let scaled_h = self.content_height as f32 * self.view_transform.zoom;
        let rect = self.render_rect(hwnd);
        let render_w = (rect.right - rect.left).max(1) as f32;
        let render_h = (rect.bottom - rect.top).max(1) as f32;
        scaled_w > render_w || scaled_h > render_h
    }

    fn gallery_metrics(&self, hwnd: HWND) -> GalleryMetrics {
        let rect = self.render_rect(hwnd);
        let thumb_box = self.thumbnail_size.pixels() as f32;
        let tile_w = thumb_box + 28.0;
        let tile_h = thumb_box + 28.0;
        let available_w = (rect.right - rect.left).max(1) as f32 - 24.0;
        let columns = ((available_w / tile_w).floor() as usize).max(1);
        GalleryMetrics {
            origin_x: rect.left as f32 + 12.0,
            origin_y: rect.top as f32 + 12.0,
            tile_w,
            tile_h,
            thumb_box,
            columns,
            count: self.gallery_entries.len(),
        }
    }

    fn max_gallery_scroll(&self, hwnd: HWND) -> f32 {
        let rect = self.render_rect(hwnd);
        let metrics = self.gallery_metrics(hwnd);
        let rows = ((metrics.count + metrics.columns - 1) / metrics.columns) as f32;
        let total_h = rows * metrics.tile_h + 24.0;
        (total_h - (rect.bottom - rect.top) as f32).max(0.0)
    }

    fn gallery_visible_range(&self, hwnd: HWND) -> (usize, usize) {
        let metrics = self.gallery_metrics(hwnd);
        let first_row = (self.gallery_scroll_y / metrics.tile_h).floor() as usize;
        let rect = self.render_rect(hwnd);
        let view_h = (rect.bottom - rect.top).max(1) as f32;
        let visible_rows = (view_h / metrics.tile_h).ceil() as usize + 2;
        let start = first_row.saturating_mul(metrics.columns);
        let end = ((first_row + visible_rows) * metrics.columns).min(self.gallery_entries.len());
        (start, end)
    }

    /// 为可见范围投递异步缩略图请求；已在缓存/队列/失败集合中的条目会跳过。
    /// 该函数只做内存操作，不触碰文件系统。
    fn request_thumbnails(&mut self, start: usize, end: usize) {
        if !self.gallery_mode {
            return;
        }
        let Some(worker) = &self.thumbnail_worker else {
            return;
        };
        let size = self.thumbnail_size.pixels();
        let epoch = self.thumb_epoch;
        // 网络路径限制并发，避免 4 个 worker 同时被 SMB 延迟拖住
        let max_in_flight = if self.gallery_is_network { 2 } else { 4 };
        let mut requests = Vec::new();

        for index in start..end {
            if self.thumb_in_flight.len() >= max_in_flight {
                break;
            }
            let Some(path) = self.gallery_entries.get(index) else {
                continue;
            };
            if self.thumbnail_cache.contains(path, size) {
                continue;
            }
            let key = (path.clone(), size);
            if self.thumb_failed.contains(&key) {
                continue;
            }
            if !self.thumb_in_flight.insert(key) {
                continue;
            }

            self.thumb_next_id = self.thumb_next_id.wrapping_add(1);
            let id = self.thumb_next_id;
            self.thumb_pending.insert(
                id,
                PendingThumb {
                    path: path.clone(),
                    size,
                    epoch,
                    started: Instant::now(),
                },
            );

            requests.push(ThumbRequest {
                id,
                path: path.clone(),
                size,
                epoch,
                stamp: self.gallery_stamps.get(path).copied().unwrap_or(0),
                use_shell: self.gallery_is_network,
            });
        }

        for request in requests {
            if let Err(error) = worker.tx.try_send(request) {
                match error {
                    mpsc::TrySendError::Full(request)
                    | mpsc::TrySendError::Disconnected(request) => {
                        // 队列满/线程退出：撤销 in-flight/pending 标记，下一帧可重试
                        self.thumb_in_flight.remove(&(request.path, request.size));
                        self.thumb_pending.remove(&request.id);
                    }
                }
                break;
            }
        }
    }

    /// 消费后台线程结果：写入缓存/失败集合，并请求重绘。
    fn drain_thumbnail_results(&mut self, hwnd: HWND) {
        let mut outcomes = Vec::new();
        if let Some(worker) = &mut self.thumbnail_worker {
            while let Ok(outcome) = worker.rx.try_recv() {
                outcomes.push(outcome);
            }
        }
        if outcomes.is_empty() {
            return;
        }

        let current_size = self.thumbnail_size.pixels();
        let mut changed = false;
        for outcome in outcomes {
            match outcome {
                ThumbOutcome::Ready {
                    id,
                    path,
                    size,
                    epoch,
                    width,
                    height,
                    rgba,
                } => {
                    // 仅在请求仍在 pending 时清理在途标记。代际变化/看门狗超时会先
                    // 清空 pending 与 in_flight；此时旧结果若直接 remove，会误删
                    // 以相同 (path,size) 重新入队的新请求的标记，造成重复请求。
                    let still_pending = self.thumb_pending.remove(&id).is_some();
                    if still_pending {
                        self.thumb_in_flight.remove(&(path.clone(), size));
                    }
                    if still_pending && epoch == self.thumb_epoch && size == current_size {
                        self.thumbnail_cache.insert(CachedThumbnail {
                            key: ThumbnailKey { path, size },
                            width,
                            height,
                            rgba,
                        });
                        changed = true;
                    }
                }
                ThumbOutcome::Failed { id, path, size, epoch } => {
                    let still_pending = self.thumb_pending.remove(&id).is_some();
                    if still_pending {
                        self.thumb_in_flight.remove(&(path.clone(), size));
                    }
                    if still_pending && epoch == self.thumb_epoch && size == current_size {
                        self.thumb_failed.insert((path, size));
                        changed = true;
                    }
                }
            }
        }

        if changed {
            self.update_status_from_file(hwnd);
        }
    }

    /// 1 秒定时器回调：把超过阈值的在途请求标记为失败。
    /// SMB 阻塞调用无法从 Rust 侧中断，因此这里只保证 UI 有明确反馈，
    /// 不让占位块永远停留在“加载中”。
    fn check_thumbnail_timeouts(&mut self, hwnd: HWND) {
        let timeout = if self.gallery_is_network {
            Duration::from_secs(20)
        } else {
            Duration::from_secs(10)
        };

        let expired: Vec<u64> = self
            .thumb_pending
            .iter()
            .filter(|(_, pending)| pending.started.elapsed() >= timeout)
            .map(|(id, _)| *id)
            .collect();
        if expired.is_empty() {
            return;
        }

        let mut changed = false;
        for id in expired {
            let Some(pending) = self.thumb_pending.remove(&id) else {
                continue;
            };
            self.thumb_in_flight
                .remove(&(pending.path.clone(), pending.size));
            if pending.epoch == self.thumb_epoch && pending.size == self.thumbnail_size.pixels() {
                self.thumb_failed.insert((pending.path, pending.size));
                changed = true;
            }
        }

        if changed {
            self.update_status_from_file(hwnd);
        }
    }

    fn scroll_gallery(&mut self, hwnd: HWND, wheel_delta: i16) {
        if !self.gallery_mode {
            return;
        }
        let step = if wheel_delta > 0 { -96.0 } else { 96.0 };
        self.gallery_scroll_y =
            (self.gallery_scroll_y + step).clamp(0.0, self.max_gallery_scroll(hwnd));
        // 不在滚动事件里做任何 I/O；下一次 WM_PAINT 会为新的可见范围投递异步请求。
        self.update_status_from_file(hwnd);
    }

    fn gallery_index_at_point(&self, hwnd: HWND, x: i32, y: i32) -> Option<usize> {
        if !self.gallery_mode {
            return None;
        }
        let rect = self.render_rect(hwnd);
        if x < rect.left || x >= rect.right || y < rect.top || y >= rect.bottom {
            return None;
        }

        let metrics = self.gallery_metrics(hwnd);
        let rel_x = x as f32 - metrics.origin_x;
        let rel_y = y as f32 + self.gallery_scroll_y - metrics.origin_y;
        if rel_x < 0.0 || rel_y < 0.0 {
            return None;
        }
        let col = (rel_x / metrics.tile_w).floor() as usize;
        let row = (rel_y / metrics.tile_h).floor() as usize;
        if col >= metrics.columns {
            return None;
        }
        let index = row * metrics.columns + col;
        (index < self.gallery_entries.len()).then_some(index)
    }

    fn click_gallery(&mut self, hwnd: HWND, x: i32, y: i32) {
        if let Some(index) = self.gallery_index_at_point(hwnd, x, y) {
            if let Some(path) = self.gallery_entries.get(index).cloned() {
                self.open_path(hwnd, path);
            }
        }
    }

    fn nav_prev(&mut self, hwnd: HWND) {
        if self.gallery_entries.is_empty() {
            return;
        }
        let current_path = if let Some(state) = &self.file_state {
            &state.path
        } else {
            return;
        };
        if let Some(pos) = self.gallery_entries.iter().position(|p| p == current_path) {
            let prev_pos = if pos == 0 {
                self.gallery_entries.len() - 1
            } else {
                pos - 1
            };
            if let Some(prev_path) = self.gallery_entries.get(prev_pos).cloned() {
                self.open_path(hwnd, prev_path);
            }
        }
    }

    fn nav_next(&mut self, hwnd: HWND) {
        if self.gallery_entries.is_empty() {
            return;
        }
        let current_path = if let Some(state) = &self.file_state {
            &state.path
        } else {
            return;
        };
        if let Some(pos) = self.gallery_entries.iter().position(|p| p == current_path) {
            let next_pos = (pos + 1) % self.gallery_entries.len();
            if let Some(next_path) = self.gallery_entries.get(next_pos).cloned() {
                self.open_path(hwnd, next_path);
            }
        }
    }

    fn update_nav_hover(&mut self, hwnd: HWND, x: i32, y: i32) {
        if self.gallery_mode || self.gallery_entries.is_empty() {
            if self.mouse_hover_prev || self.mouse_hover_next {
                self.mouse_hover_prev = false;
                self.mouse_hover_next = false;
                self.invalidate_all(hwnd);
            }
            return;
        }

        let rect = self.render_rect(hwnd);
        let h = (rect.bottom - rect.top).max(1) as f32;
        let middle_y = rect.top as f32 + h * 0.5;

        // 指定区域：左右各 80x120 约 50-100 宽 60-100 高比较顺手
        // 用户提到 100x20，但 60px 更像箭头的点击区域
        let zone_w = 80;
        let zone_h = 100;

        let prev_hover = x >= rect.left && x < rect.left + zone_w 
                         && y as f32 >= middle_y - (zone_h as f32 * 0.5) 
                         && y as f32 <= middle_y + (zone_h as f32 * 0.5);

        let next_hover = x >= rect.right - zone_w && x < rect.right 
                         && y as f32 >= middle_y - (zone_h as f32 * 0.5) 
                         && y as f32 <= middle_y + (zone_h as f32 * 0.5);

        if self.mouse_hover_prev != prev_hover || self.mouse_hover_next != next_hover {
            self.mouse_hover_prev = prev_hover;
            self.mouse_hover_next = next_hover;
            self.invalidate_all(hwnd);
        }
    }

    fn render(&mut self, hwnd: HWND) -> Result<()> {
        self.ensure_render_target(hwnd)?;
        // target 重建后主图 bitmap 需要重新创建；位图源会在此按需重建 BGRA
        if !self.gallery_mode && self.bitmap.is_none() {
            self.recreate_bitmap(hwnd)?;
        }
        let Some(target) = self.render_target.clone() else {
            return Ok(());
        };
        let rect = self.render_rect(hwnd);
        let render_w = (rect.right - rect.left).max(1) as f32;
        let render_h = (rect.bottom - rect.top).max(1) as f32;
        let theme_dark = matches!(self.settings.theme, ThemeChoice::Dark);

        unsafe {
            target.BeginDraw();
            target.Clear(Some(&background_color(self.background, theme_dark)));
        }

        // 无论绘制是否出错，都必须执行 EndDraw；否则目标会停留在绘制状态，
        // 后续所有帧都会失败，窗口会停留在 DWM 的低精度缓存画面上。
        let draw_result = self.render_content(hwnd, &target, render_w, render_h);
        let end_result = unsafe { target.EndDraw(None, None) };

        if draw_result.is_err() || end_result.is_err() {
            // 设备丢失/绘制失败：丢弃目标与位图，下一帧重建
            self.reset_render_target();
            unsafe {
                let _ = InvalidateRect(Some(hwnd), None, false);
            }
        }
        Ok(())
    }

    fn render_content(
        &mut self,
        hwnd: HWND,
        target: &ID2D1HwndRenderTarget,
        render_w: f32,
        render_h: f32,
    ) -> Result<()> {
        if self.gallery_mode {
            self.render_gallery(hwnd)?;
        } else if let Some(bitmap) = &self.bitmap {
            let img_w = self.content_width as f32;
            let img_h = self.content_height as f32;
            let zoom = self.view_transform.zoom;

            let scaled_w = img_w * zoom;
            let scaled_h = img_h * zoom;

            let x = ((render_w - scaled_w) * 0.5) + self.view_transform.offset_x;
            let y = ((render_h - scaled_h) * 0.5) + self.view_transform.offset_y;

            let dest = D2D_RECT_F {
                left: x,
                top: y,
                right: x + scaled_w,
                bottom: y + scaled_h,
            };
            let interpolation = if self.view_transform.zoom >= 1.0 {
                D2D1_BITMAP_INTERPOLATION_MODE_NEAREST_NEIGHBOR
            } else {
                D2D1_BITMAP_INTERPOLATION_MODE_LINEAR
            };
            unsafe {
                target.DrawBitmap(bitmap, Some(&dest), 1.0, interpolation, None);
            }
        }

        self.render_arrows(hwnd)?;
        self.render_ico_frame_indicator(target, render_w, render_h)?;
        Ok(())
    }

    fn render_arrows(&self, hwnd: HWND) -> Result<()> {
        if self.gallery_mode || self.gallery_entries.len() <= 1 {
            return Ok(());
        }
        // 没有悬停箭头时不要创建画刷：既省一次 COM 分配，也避免设备丢失时
        // 在 EndDraw 之前提前返回（现在 render 会兜底，但这里仍应保持最小路径）。
        if !self.mouse_hover_prev && !self.mouse_hover_next {
            return Ok(());
        }
        
        let Some(target) = self.render_target.as_ref() else {
            return Ok(());
        };
        let rect = self.render_rect(hwnd);
        let h = (rect.bottom - rect.top).max(1) as f32;
        let middle_y = rect.top as f32 + h * 0.5;
        let dark = matches!(self.settings.theme, ThemeChoice::Dark);
        
        let color = if dark {
            D2D1_COLOR_F { r: 1.0, g: 1.0, b: 1.0, a: 0.6 }
        } else {
            D2D1_COLOR_F { r: 0.0, g: 0.0, b: 0.0, a: 0.5 }
        };
        let brush = unsafe { target.CreateSolidColorBrush(&color, None)? };

        if self.mouse_hover_prev {
            let lx = rect.left as f32 + 20.0;
            // 绘制左箭头
            unsafe {
                target.DrawLine(
                    POINT_F { X: lx + 20.0, Y: middle_y - 20.0 },
                    POINT_F { X: lx, Y: middle_y },
                    &brush,
                    4.0,
                    None,
                );
                target.DrawLine(
                    POINT_F { X: lx, Y: middle_y },
                    POINT_F { X: lx + 20.0, Y: middle_y + 20.0 },
                    &brush,
                    4.0,
                    None,
                );
            }
        }

        if self.mouse_hover_next {
            let rx = rect.right as f32 - 20.0;
            // 绘制右箭头
            unsafe {
                target.DrawLine(
                    POINT_F { X: rx - 20.0, Y: middle_y - 20.0 },
                    POINT_F { X: rx, Y: middle_y },
                    &brush,
                    4.0,
                    None,
                );
                target.DrawLine(
                    POINT_F { X: rx, Y: middle_y },
                    POINT_F { X: rx - 20.0, Y: middle_y + 20.0 },
                    &brush,
                    4.0,
                    None,
                );
            }
        }
        Ok(())
    }

    /// ICO 多帧的图形化帧指示：底部居中的圆点胶囊，当前帧高亮。
    ///
    /// 仅作指示，不参与点击命中；切换帧仍走菜单/快捷键。
    fn render_ico_frame_indicator(
        &self,
        target: &ID2D1RenderTarget,
        render_w: f32,
        render_h: f32,
    ) -> Result<()> {
        if self.gallery_mode {
            return Ok(());
        }
        let Some(FileState {
            cache: FileCache::Ico(frames),
            ..
        }) = self.file_state.as_ref()
        else {
            return Ok(());
        };
        let count = frames.len();
        let Some(layout) = ico_frame_indicator_layout(render_w, render_h, count) else {
            return Ok(());
        };
        let selected = self.selected_ico_frame.min(count - 1);
        draw_ico_frame_indicator(target, &layout, count, selected)
    }

    fn render_gallery(&mut self, hwnd: HWND) -> Result<()> {
        let metrics = self.gallery_metrics(hwnd);
        let (start, end) = self.gallery_visible_range(hwnd);
        // 只投递请求，不等待结果；绘制阶段绝不触发 I/O/解码。
        self.request_thumbnails(start, end);

        // 克隆 COM 指针（AddRef），避免后续 &mut self 借用冲突
        let Some(target) = self.render_target.clone() else {
            return Ok(());
        };
        let size = self.thumbnail_size.pixels();

        for index in start..end {
            let Some(path) = self.gallery_entries.get(index) else {
                continue;
            };
            match self.thumbnail_cache.get(path, size) {
                Some(thumb) => {
                    self.draw_thumbnail_tile(&target, &metrics, index, &thumb, hwnd)?;
                }
                None => {
                    self.draw_thumbnail_placeholder(&target, &metrics, index)?;
                }
            }
        }

        Ok(())
    }

    fn tile_rect(&self, metrics: &GalleryMetrics, index: usize) -> (f32, f32, D2D_RECT_F) {
        let row = index / metrics.columns;
        let col = index % metrics.columns;
        let left = metrics.origin_x + col as f32 * metrics.tile_w;
        let top = metrics.origin_y + row as f32 * metrics.tile_h - self.gallery_scroll_y;
        let tile = D2D_RECT_F {
            left,
            top,
            right: left + metrics.tile_w - 10.0,
            bottom: top + metrics.tile_h - 10.0,
        };
        (left, top, tile)
    }

    /// 缩略图尚未加载完成时的占位块（不阻塞、不发起 I/O）。
    fn draw_thumbnail_placeholder(
        &self,
        target: &ID2D1HwndRenderTarget,
        metrics: &GalleryMetrics,
        index: usize,
    ) -> Result<()> {
        let (left, top, tile) = self.tile_rect(metrics, index);
        let dark = matches!(self.settings.theme, ThemeChoice::Dark);
        let tile_color = if dark {
            D2D1_COLOR_F { r: 0.17, g: 0.18, b: 0.20, a: 1.0 }
        } else {
            D2D1_COLOR_F { r: 0.93, g: 0.94, b: 0.96, a: 1.0 }
        };
        let inner_color = if dark {
            D2D1_COLOR_F { r: 0.22, g: 0.23, b: 0.25, a: 1.0 }
        } else {
            D2D1_COLOR_F { r: 0.88, g: 0.89, b: 0.91, a: 1.0 }
        };

        let pad = 16.0;
        let inner = D2D_RECT_F {
            left: left + pad,
            top: top + pad,
            right: (left + metrics.tile_w - 10.0 - pad).max(left + pad + 1.0),
            bottom: (top + metrics.tile_h - 10.0 - pad).max(top + pad + 1.0),
        };

        unsafe {
            let tile_brush = target.CreateSolidColorBrush(&tile_color, None)?;
            target.FillRectangle(&tile, &tile_brush);
            let inner_brush = target.CreateSolidColorBrush(&inner_color, None)?;
            target.FillRectangle(&inner, &inner_brush);
        }
        Ok(())
    }

    fn draw_thumbnail_tile(
        &mut self,
        target: &ID2D1HwndRenderTarget,
        metrics: &GalleryMetrics,
        index: usize,
        thumb: &CachedThumbnail,
        _hwnd: HWND,
    ) -> Result<()> {
        let (left, top, tile) = self.tile_rect(metrics, index);
        let tile_color = if matches!(self.settings.theme, ThemeChoice::Dark) {
            D2D1_COLOR_F { r: 0.17, g: 0.18, b: 0.20, a: 1.0 }
        } else {
            D2D1_COLOR_F { r: 0.93, g: 0.94, b: 0.96, a: 1.0 }
        };
        unsafe {
            let brush = target.CreateSolidColorBrush(&tile_color, None)?;
            target.FillRectangle(&tile, &brush);
        }

        let bitmap = self.thumbnail_bitmap(target, thumb)?;

        let scale = (metrics.thumb_box / thumb.width.max(1) as f32)
            .min(metrics.thumb_box / thumb.height.max(1) as f32)
            .min(1.0);
        let draw_w = thumb.width as f32 * scale;
        let draw_h = thumb.height as f32 * scale;
        let inner_w = metrics.tile_w - 10.0;
        let inner_h = metrics.tile_h - 10.0;
        let dest = D2D_RECT_F {
            left: left + (inner_w - draw_w) * 0.5,
            top: top + (inner_h - draw_h) * 0.5,
            right: left + (inner_w - draw_w) * 0.5 + draw_w,
            bottom: top + (inner_h - draw_h) * 0.5 + draw_h,
        };
        unsafe {
            target.DrawBitmap(&bitmap, Some(&dest), 1.0, D2D1_BITMAP_INTERPOLATION_MODE_LINEAR, None);
        }
        Ok(())
    }

    /// 取得或创建缩略图的 D2D 位图；同一 target 生命周期内复用，避免每帧重建。
    fn thumbnail_bitmap(
        &mut self,
        target: &ID2D1HwndRenderTarget,
        thumb: &CachedThumbnail,
    ) -> Result<ID2D1Bitmap> {
        let key = (thumb.key.path.clone(), thumb.key.size);
        if let Some(gpu) = self.gpu_thumbs.get(&key) {
            return Ok(gpu.bitmap.clone());
        }

        let props = D2D1_BITMAP_PROPERTIES {
            pixelFormat: D2D1_PIXEL_FORMAT {
                format: DXGI_FORMAT_B8G8R8A8_UNORM,
                alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
            },
            dpiX: 96.0,
            dpiY: 96.0,
        };
        let bgra = rgba_to_premultiplied_bgra(&thumb.rgba);
        let bitmap = unsafe {
            target.CreateBitmap(
                D2D_SIZE_U {
                    width: thumb.width,
                    height: thumb.height,
                },
                Some(bgra.as_ptr() as *const c_void),
                thumb.width * 4,
                &props,
            )?
        };

        // 简单容量上限：超出后整体丢弃，下一帧按需重建，避免 GPU 内存无界增长
        if self.gpu_thumbs.len() >= 512 {
            self.gpu_thumbs.clear();
        }
        self.gpu_thumbs.insert(
            key,
            GpuThumbnail {
                bitmap: bitmap.clone(),
            },
        );
        Ok(bitmap)
    }

    fn handle_command(&mut self, hwnd: HWND, command: u16) {
        match command {
            ID_OPEN => self.open_dialog(hwnd),
            ID_OPEN_DIR => self.open_directory_dialog(hwnd),
            ID_GALLERY => self.show_gallery_for_current_context(hwnd),
            ID_SAVE_AS => self.save_as_dialog(hwnd),
            ID_EXPORT_ICO => self.export_ico_dialog(hwnd, false),
            ID_EXPORT_ICO_ALL => self.export_ico_dialog(hwnd, true),
            ID_PREV_FRAME => self.prev_ico_frame(hwnd),
            ID_NEXT_FRAME => self.next_ico_frame(hwnd),
            cmd if (ID_RECENT_BASE..ID_RECENT_BASE + 20).contains(&cmd) => {
                let index = (cmd - ID_RECENT_BASE) as usize;
                if let Some(path) = self.settings.recent_files.get(index).cloned() {
                    self.open_path(hwnd, path);
                }
            }
            ID_THEME => self.toggle_theme(hwnd),
            ID_THUMB_SIZE => self.cycle_thumbnail_size(hwnd),
            ID_ZOOM_IN => self.zoom_in(hwnd),
            ID_ZOOM_OUT => self.zoom_out(hwnd),
            ID_FIT => self.fit_window(hwnd),
            ID_ACTUAL => self.actual_size(hwnd),
            ID_ROTATE_LEFT => self.rotate_ccw(hwnd),
            ID_ROTATE_RIGHT => self.rotate_cw(hwnd),
            ID_TOGGLE_TOOLBAR => self.toggle_toolbar(hwnd),
            ID_TOGGLE_STATUS_BAR => self.toggle_status_bar(hwnd),
            _ => {}
        }
    }

    fn show_context_menu(&mut self, hwnd: HWND) {
        unsafe {
            let Ok(menu) = CreatePopupMenu() else {
                return;
            };
            let _ = AppendMenuW(menu, MF_STRING, ID_OPEN as usize, w!("打开..."));
            let _ = AppendMenuW(menu, MF_STRING, ID_OPEN_DIR as usize, w!("打开文件夹..."));
            let recent = self.settings.recent_files.clone();
            if !recent.is_empty() {
                if let Ok(recent_menu) = CreatePopupMenu() {
                    for (index, path) in recent.iter().take(10).enumerate() {
                        let label = path
                            .file_name()
                            .and_then(|name| name.to_str())
                            .unwrap_or("?");
                        let wide: Vec<u16> =
                            label.encode_utf16().chain(std::iter::once(0)).collect();
                        let _ = AppendMenuW(
                            recent_menu,
                            MF_STRING,
                            (ID_RECENT_BASE + index as u16) as usize,
                            PCWSTR(wide.as_ptr()),
                        );
                    }
                    let _ = AppendMenuW(
                        menu,
                        MF_POPUP,
                        recent_menu.0 as usize,
                        w!("最近文件"),
                    );
                }
            }
            let _ = AppendMenuW(
                menu,
                if self.gallery_dir.is_some() || !self.gallery_entries.is_empty() {
                    MF_STRING
                } else {
                    MF_STRING | MF_GRAYED
                },
                ID_GALLERY as usize,
                if self.gallery_mode {
                    w!("查看图片")
                } else {
                    w!("返回画廊")
                },
            );
            let _ = AppendMenuW(
                menu,
                if self.file_state.is_some() { MF_STRING } else { MF_STRING | MF_GRAYED },
                ID_SAVE_AS as usize,
                w!("另存为..."),
            );
            let _ = AppendMenuW(
                menu,
                if self.file_state.is_some() { MF_STRING } else { MF_STRING | MF_GRAYED },
                ID_EXPORT_ICO as usize,
                w!("导出 ICO（16/32/48/256）..."),
            );
            let _ = AppendMenuW(
                menu,
                if self.file_state.is_some() { MF_STRING } else { MF_STRING | MF_GRAYED },
                ID_EXPORT_ICO_ALL as usize,
                w!("导出 ICO（全部尺寸）..."),
            );
            let is_ico = self
                .file_state
                .as_ref()
                .map(|state| matches!(state.cache, FileCache::Ico(_)))
                .unwrap_or(false);
            let _ = AppendMenuW(
                menu,
                if is_ico { MF_STRING } else { MF_STRING | MF_GRAYED },
                ID_PREV_FRAME as usize,
                w!("上一帧"),
            );
            let _ = AppendMenuW(
                menu,
                if is_ico { MF_STRING } else { MF_STRING | MF_GRAYED },
                ID_NEXT_FRAME as usize,
                w!("下一帧"),
            );
            let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
            let _ = AppendMenuW(menu, MF_STRING, ID_THUMB_SIZE as usize, w!("切换缩略图尺寸"));
            let _ = AppendMenuW(menu, MF_STRING, ID_ZOOM_IN as usize, w!("放大"));
            let _ = AppendMenuW(menu, MF_STRING, ID_ZOOM_OUT as usize, w!("缩小"));
            let _ = AppendMenuW(menu, MF_STRING, ID_FIT as usize, w!("适应窗口"));
            let _ = AppendMenuW(menu, MF_STRING, ID_ACTUAL as usize, w!("实际大小"));
            let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
            // rotate_cw/rotate_ccw 只处理 FileCache::Bitmap，其它格式点了也不会生效
            let can_rotate = self
                .file_state
                .as_ref()
                .map(|state| matches!(state.cache, FileCache::Bitmap(_)))
                .unwrap_or(false);
            let rotate_flag = if can_rotate { MF_STRING } else { MF_STRING | MF_GRAYED };
            let _ = AppendMenuW(menu, rotate_flag, ID_ROTATE_LEFT as usize, w!("向左旋转"));
            let _ = AppendMenuW(menu, rotate_flag, ID_ROTATE_RIGHT as usize, w!("向右旋转"));
            let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
            let _ = AppendMenuW(menu, MF_STRING, ID_THEME as usize, w!("切换主题"));
            let _ = AppendMenuW(menu, MF_STRING, ID_TOGGLE_TOOLBAR as usize, w!("显示/隐藏工具栏"));
            if !self.status_bar_visible {
                let _ = AppendMenuW(menu, MF_STRING, ID_TOGGLE_STATUS_BAR as usize, w!("显示信息栏"));
            }

            let mut pt = POINT::default();
            let _ = GetCursorPos(&mut pt);
            // TPM_RETURNCMD：命令直接由返回值处理，不再走嵌套 WM_COMMAND，
            // 避免在持有 &mut state 期间重入窗口过程。
            let command = TrackPopupMenu(
                menu,
                TPM_RIGHTBUTTON | TPM_RETURNCMD,
                pt.x,
                pt.y,
                None,
                hwnd,
                None,
            );
            let _ = DestroyMenu(menu);
            if command.0 != 0 {
                self.handle_command(hwnd, command.0 as u16);
            }
        }
    }

    fn show_status_context_menu(&mut self, hwnd: HWND) {
        unsafe {
            let Ok(menu) = CreatePopupMenu() else {
                return;
            };
            let _ = AppendMenuW(
                menu,
                MF_STRING,
                ID_TOGGLE_STATUS_BAR as usize,
                if self.status_bar_visible {
                    w!("隐藏信息栏")
                } else {
                    w!("显示信息栏")
                },
            );

            let mut pt = POINT::default();
            let _ = GetCursorPos(&mut pt);
            let command = TrackPopupMenu(
                menu,
                TPM_RIGHTBUTTON | TPM_RETURNCMD,
                pt.x,
                pt.y,
                None,
                hwnd,
                None,
            );
            let _ = DestroyMenu(menu);
            if command.0 != 0 {
                self.handle_command(hwnd, command.0 as u16);
            }
        }
    }
}

#[cfg(windows)]
fn is_window_position_visible(x: i32, y: i32, width: i32, height: i32) -> bool {
    let vx = unsafe { GetSystemMetrics(SM_XVIRTUALSCREEN) };
    let vy = unsafe { GetSystemMetrics(SM_YVIRTUALSCREEN) };
    let vw = unsafe { GetSystemMetrics(SM_CXVIRTUALSCREEN) };
    let vh = unsafe { GetSystemMetrics(SM_CYVIRTUALSCREEN) };
    // 配置值可能损坏为极端 i32，直接用 + 会溢出（debug panic / release 回绕）
    x.saturating_add(width) > vx
        && x < vx.saturating_add(vw)
        && y.saturating_add(height) > vy
        && y < vy.saturating_add(vh)
}

#[cfg(windows)]
fn is_network_path(path: &Path) -> bool {
    // UNC: \\server\share
    let text = path.as_os_str().to_string_lossy();
    if text.starts_with("\\\\") {
        return true;
    }

    // 映射网络驱动器：GetDriveTypeW(root) == DRIVE_REMOTE
    use std::path::Component;
    let Some(Component::Prefix(prefix)) = path.components().next() else {
        return false;
    };
    let mut root = prefix.as_os_str().to_string_lossy().into_owned();
    if !root.ends_with('\\') {
        root.push('\\');
    }
    let root = HSTRING::from(root);
    // DRIVE_REMOTE = 4（Win32::System::WindowsProgramming，避免为此再开一个 feature）
    unsafe { GetDriveTypeW(&root) == 4 }
}

#[cfg(windows)]
fn background_color(background: ViewBackground, dark_mode: bool) -> D2D1_COLOR_F {
    match background {
        ViewBackground::Default => {
            if dark_mode {
                D2D1_COLOR_F { r: 0.11, g: 0.12, b: 0.14, a: 1.0 }
            } else {
                D2D1_COLOR_F { r: 0.98, g: 0.98, b: 0.99, a: 1.0 }
            }
        }
        ViewBackground::White => D2D1_COLOR_F { r: 1.0, g: 1.0, b: 1.0, a: 1.0 },
        ViewBackground::Black => D2D1_COLOR_F { r: 0.0, g: 0.0, b: 0.0, a: 1.0 },
        ViewBackground::Checkerboard => D2D1_COLOR_F { r: 0.72, g: 0.72, b: 0.72, a: 1.0 },
    }
}

/// ICO 帧指示器的几何布局（底部居中的圆点胶囊）。
#[cfg(windows)]
#[derive(Debug, Clone, Copy, PartialEq)]
struct IcoFrameIndicatorLayout {
    left: f32,
    top: f32,
    width: f32,
    height: f32,
    step: f32,
    radius: f32,
    pad_x: f32,
}

/// 计算帧指示器布局；帧数 <= 1 或极端多帧放不下时返回 `None`。
///
/// 圆点间距在 6..=14 之间自适应窗口宽度，保证不会溢出可视区域。
#[cfg(windows)]
fn ico_frame_indicator_layout(
    render_w: f32,
    render_h: f32,
    count: usize,
) -> Option<IcoFrameIndicatorLayout> {
    if count <= 1 {
        return None;
    }
    let radius = 3.5_f32;
    let pad_x = 14.0_f32;
    let height = 24.0_f32;
    let max_width = (render_w - 32.0).max(60.0);
    let step = ((max_width - pad_x * 2.0 - radius * 2.0) / (count - 1) as f32).clamp(6.0, 14.0);
    let width = radius * 2.0 + step * (count - 1) as f32 + pad_x * 2.0;
    if width > max_width {
        return None;
    }
    Some(IcoFrameIndicatorLayout {
        left: (render_w - width) * 0.5,
        top: (render_h - height - 16.0).max(8.0),
        width,
        height,
        step,
        radius,
        pad_x,
    })
}

#[cfg(windows)]
fn draw_ico_frame_indicator(
    target: &ID2D1RenderTarget,
    layout: &IcoFrameIndicatorLayout,
    count: usize,
    selected: usize,
) -> Result<()> {
    let capsule = D2D1_ROUNDED_RECT {
        rect: D2D_RECT_F {
            left: layout.left,
            top: layout.top,
            right: layout.left + layout.width,
            bottom: layout.top + layout.height,
        },
        radiusX: layout.height * 0.5,
        radiusY: layout.height * 0.5,
    };
    let center_y = layout.top + layout.height * 0.5;
    let first_x = layout.left + layout.pad_x + layout.radius;

    let background = D2D1_COLOR_F { r: 0.0, g: 0.0, b: 0.0, a: 0.55 };
    let inactive = D2D1_COLOR_F { r: 1.0, g: 1.0, b: 1.0, a: 0.35 };
    let active = D2D1_COLOR_F { r: 1.0, g: 1.0, b: 1.0, a: 1.0 };

    unsafe {
        let capsule_brush = target.CreateSolidColorBrush(&background, None)?;
        target.FillRoundedRectangle(&capsule, &capsule_brush);

        let dot_brush = target.CreateSolidColorBrush(&inactive, None)?;
        for index in 0..count {
            dot_brush.SetColor(if index == selected { &active } else { &inactive });
            let ellipse = D2D1_ELLIPSE {
                point: POINT_F {
                    X: first_x + layout.step * index as f32,
                    Y: center_y,
                },
                radiusX: layout.radius,
                radiusY: layout.radius,
            };
            target.FillEllipse(&ellipse, &dot_brush);
        }
    }
    Ok(())
}

#[cfg(windows)]
fn register_window_class() -> Result<()> {
    static ONCE: Once = Once::new();
    let mut outcome: Result<()> = Ok(());
    ONCE.call_once(|| unsafe {
        let instance = match GetModuleHandleW(None) {
            Ok(instance) => instance,
            Err(error) => {
                outcome = Err(error);
                return;
            }
        };
        let class = WNDCLASSW {
            hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
            hInstance: instance.into(),
            lpszClassName: CLASS_NAME,
            lpfnWndProc: Some(window_proc),
            ..Default::default()
        };
        if RegisterClassW(&class) == 0 {
            outcome = Err(windows::core::Error::from_thread());
        }
    });
    outcome
}

#[cfg(windows)]
unsafe extern "system" fn window_proc(hwnd: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    // 绝不让 panic 穿过 extern "system" 边界（否则会直接 abort 进程）。
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        window_proc_inner(hwnd, message, wparam, lparam)
    })) {
        Ok(result) => result,
        Err(_) => DefWindowProcW(hwnd, message, wparam, lparam),
    }
}

#[cfg(windows)]
unsafe fn window_proc_inner(hwnd: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match message {
        WM_NCCREATE => {
            let create = &*(lparam.0 as *const windows::Win32::UI::WindowsAndMessaging::CREATESTRUCTW);
            let ptr = create.lpCreateParams as *mut RefCell<NativeAppState>;
            SetWindowLongPtrW(hwnd, windows::Win32::UI::WindowsAndMessaging::GWLP_USERDATA, ptr as isize);
            LRESULT(1)
        }
        WM_CREATE => {
            if let Some(mut state) = app_state(hwnd) {
                let _ = state.create_controls(hwnd);
                state.sync_window_title(hwnd);
            }
            LRESULT(0)
        }
        WM_SIZE => {
            let Some(mut state) = app_state(hwnd) else {
                return DefWindowProcW(hwnd, message, wparam, lparam);
            };
            state.layout_controls(hwnd);
            if !state.gallery_mode && state.file_state.is_some() {
                state.clamp_view_offset(hwnd);
                state.schedule_svg_rerasterize(hwnd);
            }
            state.invalidate_all(hwnd);
            LRESULT(0)
        }
        WM_EXITSIZEMOVE => {
            // 拖动/缩放结束：记录外框位置/大小与最大化状态。
            if let Some(mut state) = app_state(hwnd) {
                state.save_window_placement(hwnd);
                state.settings.save();
            }
            LRESULT(0)
        }
        WM_DISPLAYCHANGE => {
            // 分辨率/显示器变化：丢弃 D2D 目标，下一帧按新尺寸重建
            if let Some(mut state) = app_state(hwnd) {
                state.reset_render_target();
                state.rerasterize_vector_if_needed(hwnd);
                state.invalidate_all(hwnd);
            }
            LRESULT(0)
        }
        WM_DPICHANGED => {
            // lparam 指向系统建议的新窗口 RECT（已按新 DPI 缩放），必须应用，
            // 否则 PerMonitorV2 下窗口不会跟随 DPI 变化调整大小。
            let suggested = lparam.0 as *const RECT;
            if !suggested.is_null() {
                let rect = unsafe { *suggested };
                let width = (rect.right - rect.left).max(1);
                let height = (rect.bottom - rect.top).max(1);
                // 忽略明显异常的 DPI 建议，避免把窗口缩成不可用尺寸
                if width >= 320 && height >= 240 {
                    let _ = unsafe {
                        SetWindowPos(
                            hwnd,
                            None,
                            rect.left,
                            rect.top,
                            width,
                            height,
                            SWP_NOZORDER | SWP_NOACTIVATE,
                        )
                    };
                }
            }

            let Some(mut state) = app_state(hwnd) else {
                return DefWindowProcW(hwnd, message, wparam, lparam);
            };
            state.reset_render_target();
            state.layout_controls(hwnd);
            state.clamp_view_offset(hwnd);
            state.rerasterize_vector_if_needed(hwnd);
            state.invalidate_all(hwnd);
            LRESULT(0)
        }
        WM_COMMAND => {
            let Some(mut state) = app_state(hwnd) else {
                return DefWindowProcW(hwnd, message, wparam, lparam);
            };
            let command = (wparam.0 & 0xFFFF) as u16;
            state.handle_command(hwnd, command);
            LRESULT(0)
        }
        WM_MOUSEWHEEL => {
            let Some(mut state) = app_state(hwnd) else {
                return DefWindowProcW(hwnd, message, wparam, lparam);
            };
            let delta = ((wparam.0 >> 16) & 0xFFFF) as i16;
            if state.gallery_mode {
                state.scroll_gallery(hwnd, delta);
            } else if delta > 0 {
                state.zoom_in(hwnd);
            } else if delta < 0 {
                state.zoom_out(hwnd);
            }
            LRESULT(0)
        }
        WM_ERASEBKGND => LRESULT(1),
        WM_LBUTTONDOWN => {
            let Some(mut state) = app_state(hwnd) else {
                return DefWindowProcW(hwnd, message, wparam, lparam);
            };
            let x = (lparam.0 as i16) as i32;
            let y = ((lparam.0 >> 16) as i16) as i32;
            if state.handle_toolbar_click(hwnd, x, y) {
                return LRESULT(0);
            }
            if state.gallery_mode {
                state.click_gallery(hwnd, x, y);
            } else if state.mouse_hover_prev {
                state.nav_prev(hwnd);
            } else if state.mouse_hover_next {
                state.nav_next(hwnd);
            } else if state.can_pan(hwnd) {
                state.panning = true;
                state.last_cursor = POINT { x, y };
                let _ = SetCapture(hwnd);
            }
            LRESULT(0)
        }
        WM_MOUSEMOVE => {
            let Some(mut state) = app_state(hwnd) else {
                return DefWindowProcW(hwnd, message, wparam, lparam);
            };
            let x = (lparam.0 as i16) as i32;
            let y = ((lparam.0 >> 16) as i16) as i32;
            state.update_nav_hover(hwnd, x, y);

            if state.panning {
                let pt = POINT { x, y };
                let dx = pt.x - state.last_cursor.x;
                let dy = pt.y - state.last_cursor.y;
                state.view_transform.offset_x += dx as f32;
                state.view_transform.offset_y += dy as f32;
                state.clamp_view_offset(hwnd);
                state.last_cursor = pt;
                state.update_status_from_file(hwnd);
            }
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            let Some(mut state) = app_state(hwnd) else {
                return DefWindowProcW(hwnd, message, wparam, lparam);
            };
            if state.panning {
                state.panning = false;
                let _ = ReleaseCapture();
            }
            LRESULT(0)
        }
        WM_RBUTTONUP => {
            let Some(mut state) = app_state(hwnd) else {
                return DefWindowProcW(hwnd, message, wparam, lparam);
            };
            let x = (lparam.0 as i16) as i32;
            let y = ((lparam.0 >> 16) as i16) as i32;
            if state.status_bar_visible && NativeAppState::is_point_in_rect(&state.status_rect(hwnd), x, y) {
                state.show_status_context_menu(hwnd);
            } else {
                state.show_context_menu(hwnd);
            }
            LRESULT(0)
        }
        WM_APP_THUMB_READY => {
            if let Some(mut state) = app_state(hwnd) {
                state.drain_thumbnail_results(hwnd);
            }
            LRESULT(0)
        }
        WM_TIMER => {
            if wparam.0 == TIMER_THUMB_WATCHDOG {
                if let Some(mut state) = app_state(hwnd) {
                    state.check_thumbnail_timeouts(hwnd);
                }
            } else if wparam.0 == TIMER_SVG_RASTER {
                unsafe {
                    let _ = KillTimer(Some(hwnd), TIMER_SVG_RASTER);
                }
                if let Some(mut state) = app_state(hwnd) {
                    state.rerasterize_vector_if_needed(hwnd);
                }
            }
            LRESULT(0)
        }
        WM_DROPFILES => {
            let hdrop = HDROP(wparam.0 as *mut c_void);
            let count = unsafe { DragQueryFileW(hdrop, u32::MAX, None) };
            if count > 0 {
                let mut buffer = vec![0u16; 32768];
                let len = unsafe { DragQueryFileW(hdrop, 0, Some(&mut buffer)) } as usize;
                if len > 0 {
                    let path = PathBuf::from(String::from_utf16_lossy(&buffer[..len]));
                    if let Some(mut state) = app_state(hwnd) {
                        if path.is_dir() {
                            state.open_gallery(hwnd, path);
                        } else {
                            state.open_path(hwnd, path);
                        }
                    }
                }
            }
            unsafe {
                DragFinish(hdrop);
            }
            LRESULT(0)
        }
        WM_KEYDOWN => {
            let key = wparam.0 as u16;
            let ctrl = unsafe { GetKeyState(VK_CONTROL.0 as i32) } < 0;
            let Some(mut state) = app_state(hwnd) else {
                return DefWindowProcW(hwnd, message, wparam, lparam);
            };

            match key {
                0x4F if ctrl => state.open_dialog(hwnd),
                0x53 if ctrl => state.save_as_dialog(hwnd),
                k if k == VK_OEM_PLUS.0 || k == VK_ADD.0 => {
                    if !state.gallery_mode {
                        state.zoom_in(hwnd);
                    }
                }
                k if k == VK_OEM_MINUS.0 || k == VK_SUBTRACT.0 => {
                    if !state.gallery_mode {
                        state.zoom_out(hwnd);
                    }
                }
                0x30 => {
                    if !state.gallery_mode {
                        state.fit_window(hwnd);
                    }
                }
                0x31 => {
                    if !state.gallery_mode {
                        state.actual_size(hwnd);
                    }
                }
                k if k == VK_LEFT.0 => state.nav_prev(hwnd),
                k if k == VK_RIGHT.0 => state.nav_next(hwnd),
                // Esc：从画廊点开的图片返回画廊（保留滚动位置）
                k if k == VK_ESCAPE.0 => {
                    if !state.return_to_gallery(hwnd) {
                        return DefWindowProcW(hwnd, message, wparam, lparam);
                    }
                }
                k if k == VK_F5.0 => state.refresh_gallery(hwnd),
                _ => return DefWindowProcW(hwnd, message, wparam, lparam),
            }
            LRESULT(0)
        }
        WM_ACTIVATE => {
            // 前台激活时强制重绘：DWM 可能在后台丢弃/降采样窗口表面，
            // 不主动失效的话切回前台会一直显示低精度快照。
            let active = (wparam.0 & 0xFFFF) != 0;
            if active {
                if let Some(mut state) = app_state(hwnd) {
                    state.drain_thumbnail_results(hwnd);
                    state.invalidate_all(hwnd);
                }
            }
            LRESULT(0)
        }
        WM_PAINT => {
            let mut paint = PAINTSTRUCT::default();
            BeginPaint(hwnd, &mut paint);
            if let Some(mut state) = app_state(hwnd) {
                // 模态对话框/菜单重入时 WM_APP_THUMB_READY 会因借用失败被丢弃，
                // 且 worker 只投递一次。这里和 WM_ACTIVATE 做兜底 drain，
                // 避免已完成的结果滞留在 worker.rx 中、占位块永不刷新。
                state.drain_thumbnail_results(hwnd);
                if state.render(hwnd).is_err() {
                    // 目标创建/绘制失败：丢弃并请求下一帧重建
                    state.reset_render_target();
                    unsafe {
                        let _ = InvalidateRect(Some(hwnd), None, false);
                    }
                }
                state.paint_chrome(paint.hdc, hwnd);
            }
            let _ = EndPaint(hwnd, &paint);
            LRESULT(0)
        }
        WM_DESTROY => {
            // 退出前落盘（覆盖最大化/程序化 resize 等不产生 WM_EXITSIZEMOVE 的情况）。
            unsafe {
                let _ = KillTimer(Some(hwnd), TIMER_THUMB_WATCHDOG);
                let _ = KillTimer(Some(hwnd), TIMER_SVG_RASTER);
            }
            if let Some(mut state) = app_state(hwnd) {
                state.save_window_placement(hwnd);
                state.settings.save();
            }
            PostQuitMessage(0);
            LRESULT(0)
        }
        WM_NCDESTROY => {
            let ptr = GetWindowLongPtrW(hwnd, windows::Win32::UI::WindowsAndMessaging::GWLP_USERDATA);
            if ptr != 0 {
                let _ = Box::from_raw(ptr as *mut RefCell<NativeAppState>);
                SetWindowLongPtrW(hwnd, windows::Win32::UI::WindowsAndMessaging::GWLP_USERDATA, 0);
            }
            DefWindowProcW(hwnd, message, wparam, lparam)
        }
        _ => DefWindowProcW(hwnd, message, wparam, lparam),
    }
}

#[cfg(windows)]
unsafe fn app_state(hwnd: HWND) -> Option<RefMut<'static, NativeAppState>> {
    let ptr = GetWindowLongPtrW(hwnd, windows::Win32::UI::WindowsAndMessaging::GWLP_USERDATA);
    if ptr == 0 {
        return None;
    }
    // GWLP_USERDATA 指向 run() 中 Box::into_raw 出来的 RefCell，生命周期到 WM_NCDESTROY。
    // try_borrow_mut 让重入消息（模态对话框内嵌消息循环等）安全地退化为 None。
    let cell: &'static RefCell<NativeAppState> = &*(ptr as *const RefCell<NativeAppState>);
    cell.try_borrow_mut().ok()
}

#[cfg(windows)]
fn rgb(red: u8, green: u8, blue: u8) -> COLORREF {
    COLORREF(red as u32 | ((green as u32) << 8) | ((blue as u32) << 16))
}

#[cfg(windows)]
fn fill_rect(hdc: HDC, rect: &RECT, color: COLORREF) {
    unsafe {
        let brush = CreateSolidBrush(color);
        let _ = FillRect(hdc, rect, brush);
        let _ = DeleteObject(HGDIOBJ(brush.0));
    }
}

#[cfg(windows)]
fn frame_rect(hdc: HDC, rect: &RECT, color: COLORREF) {
    unsafe {
        let brush = CreateSolidBrush(color);
        let _ = FrameRect(hdc, rect, brush);
        let _ = DeleteObject(HGDIOBJ(brush.0));
    }
}

#[cfg(windows)]
fn draw_text_line(hdc: HDC, x: i32, y: i32, text: &str, color: COLORREF) {
    let utf16: Vec<u16> = text.encode_utf16().collect();
    unsafe {
        let _ = SetBkMode(hdc, TRANSPARENT);
        let _ = SetTextColor(hdc, color);
        let _ = TextOutW(hdc, x, y, &utf16);
    }
}

#[cfg(all(windows, test))]
mod network_path_tests {
    use super::is_network_path;
    use std::path::Path;

    #[test]
    fn unc_path_is_network() {
        assert!(is_network_path(Path::new(r"\\server\share")));
        assert!(is_network_path(Path::new(r"\\server\share\folder")));
    }

    #[test]
    fn local_drive_is_not_network() {
        assert!(!is_network_path(Path::new(r"C:\")));
        assert!(!is_network_path(Path::new(r"C:\images")));
    }
}

#[cfg(all(windows, test))]
mod ico_frame_indicator_tests {
    use super::*;

    #[test]
    fn layout_is_centered_and_skips_single_frame() {
        assert!(ico_frame_indicator_layout(800.0, 600.0, 0).is_none());
        assert!(ico_frame_indicator_layout(800.0, 600.0, 1).is_none());

        let layout = ico_frame_indicator_layout(800.0, 600.0, 4).expect("layout");
        assert!(layout.left > 0.0);
        // 胶囊在水平方向居中
        assert!(((layout.left + layout.width * 0.5) - 400.0).abs() < 0.01);
        // 位于底部，且不超出窗口
        assert!(layout.top + layout.height <= 600.0);
        assert!(layout.left + layout.width <= 800.0);
    }

    #[test]
    fn layout_shrinks_for_many_frames_and_skips_extreme_counts() {
        let few = ico_frame_indicator_layout(800.0, 600.0, 8).expect("layout");
        let many = ico_frame_indicator_layout(800.0, 600.0, 60).expect("layout");
        assert!(many.step < few.step, "帧数多时圆点间距应更小");
        assert!(many.width <= 768.0);

        // 极端帧数放不下时跳过，避免圆点溢出窗口
        assert!(ico_frame_indicator_layout(800.0, 600.0, 5000).is_none());
    }

    #[test]
    fn indicator_draws_pixels_on_offscreen_target() {
        use windows::Win32::Graphics::Direct2D::Common::{
            D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_PIXEL_FORMAT,
        };
        use windows::Win32::Graphics::Imaging::{
            CLSID_WICImagingFactory2, GUID_WICPixelFormat32bppPBGRA, IWICImagingFactory,
            WICBitmapCacheOnLoad,
        };
        use windows::Win32::System::Com::{
            CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_INPROC_SERVER,
            COINIT_APARTMENTTHREADED,
        };

        let initialized = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_ok() };
        let result = (|| -> Result<()> {
            unsafe {
                let wic: IWICImagingFactory =
                    CoCreateInstance(&CLSID_WICImagingFactory2, None, CLSCTX_INPROC_SERVER)?;
                let bitmap = wic.CreateBitmap(
                    200,
                    120,
                    &GUID_WICPixelFormat32bppPBGRA,
                    WICBitmapCacheOnLoad,
                )?;
                let factory: ID2D1Factory = D2D1CreateFactory(
                    D2D1_FACTORY_TYPE_SINGLE_THREADED,
                    None,
                )?;
                let props = D2D1_RENDER_TARGET_PROPERTIES {
                    r#type: D2D1_RENDER_TARGET_TYPE_DEFAULT,
                    pixelFormat: D2D1_PIXEL_FORMAT {
                        format: DXGI_FORMAT_B8G8R8A8_UNORM,
                        alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                    },
                    dpiX: 96.0,
                    dpiY: 96.0,
                    usage: D2D1_RENDER_TARGET_USAGE_NONE,
                    minLevel: D2D1_FEATURE_LEVEL_DEFAULT,
                };
                let target = factory.CreateWicBitmapRenderTarget(&bitmap, &props)?;
                target.BeginDraw();
                let layout = ico_frame_indicator_layout(200.0, 120.0, 4).expect("layout");
                draw_ico_frame_indicator(&target, &layout, 4, 2)?;
                target.EndDraw(None, None)?;

                // 指示器绘制后应出现非透明像素；完全不画时缓冲区全 0
                let mut pixels = vec![0u8; 200 * 120 * 4];
                bitmap.CopyPixels(std::ptr::null(), 200 * 4, &mut pixels)?;
                let opaque = pixels.iter().skip(3).step_by(4).any(|&alpha| alpha != 0);
                assert!(opaque, "帧指示器应写入像素");
                Ok(())
            }
        })();

        if initialized {
            unsafe {
                CoUninitialize();
            }
        }
        result.expect("offscreen frame indicator");
    }
}
