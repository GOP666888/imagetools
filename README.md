# ImageViewer

一个纯 Windows 原生（Win32 + Direct2D）的图片查看器，使用 Rust 编写。

## 功能

- 查看 PNG / JPEG / BMP / WebP / GIF（首帧）/ ICO / SVG
- 画廊模式：异步加载缩略图、尺寸切换（小/中/大）、滚动懒加载
- 网络文件夹（SMB/UNC）优化：
  - 后台线程加载 + 有界队列 + 超时看门狗
  - 磁盘缩略图缓存（`%LOCALAPPDATA%\imageviewer\thumbs`）
  - 网络路径自动降低并发、优先使用 Explorer 的 Shell 缩略图缓存
- ICO：多帧查看/切换，导出多尺寸 ICO（16/24/32/48/64/96/128/256）
- 缩放/平移、适应窗口、1:1、旋转、亮/暗主题
- 拖放打开图片或文件夹
- 原生文件/文件夹对话框（IFileOpenDialog / IFileSaveDialog）

## 构建与运行

要求：

- Windows 10/11
- Rust 1.82+（`rustc --version` 确认）
- Visual Studio Build Tools（C++ 生成工具 + Windows SDK）

```powershell
cargo build --release
.\target\release\imageviewer.exe
```

也可以直接：

```powershell
cargo run --release -- path\to\image.png
```

## 使用

- 工具栏：打开 / 文件夹 / 画廊 / 另存为 / 主题 / 缩略图尺寸 / 放大 / 缩小 / 适应 / 1:1
- 右键菜单：打开、最近文件、另存为、导出 ICO、主题、工具栏/信息栏开关
- 把图片或文件夹拖进窗口即可打开
- ICO 导出：
  - `导出 ICO（16/32/48/256）...`
  - `导出 ICO（全部尺寸）...`
  - 非正方形图片会等比缩放并居中留透明边，不会被压扁
  - 源图小于目标尺寸时会先弹确认框

## 键盘快捷键

| 快捷键 | 功能 |
|---|---|
| `Ctrl+O` | 打开图片 |
| `Ctrl+S` | 另存为 |
| `+` / `=` | 放大 |
| `-` | 缩小 |
| `0` | 适应窗口 |
| `1` | 实际大小（1:1） |
| `←` / `→` | 上一张 / 下一张 |
| `F5` | 刷新当前目录（画廊）或重新加载当前图片 |

鼠标滚轮：查看模式缩放，画廊模式滚动。

## 数据位置

- 设置：`%APPDATA%\svgtools\imageviewer\config\settings.json`（原子写，损坏时备份为 `.bak`）
- 缩略图缓存：`%LOCALAPPDATA%\imageviewer\thumbs`（PNG，最多约 4096 个文件，超出自动清理）

## 项目结构

```
src/
  main.rs            程序入口
  native_app.rs      Win32 窗口、消息循环、工具栏、画廊、渲染
  native_dialog.rs   原生文件/文件夹对话框
  renderer/          解码、SVG 光栅化、缩略图
  gallery_cache.rs   内存缩略图 LRU
  thumbnail_store.rs 磁盘缩略图缓存
  shell_thumb.rs     Windows Shell 缩略图（网络路径优先）
  ico_export.rs      多尺寸 ICO 写入
  ico_reader.rs      ICO 多帧读取（WIC）
  detector/          文件类型检测
  state/             文件状态、设置、缩略图尺寸
  viewer/            缩放/平移状态
```

## 依赖策略

发布二进制只依赖组织/大型社区维护的库：

- `image`（image-rs）
- `usvg` / `resvg`（Linebender）
- `windows` / `windows-numerics`（Microsoft）
- `serde` / `serde_json`（serde-rs）

构建期使用 Tauri 组织的 `tauri-winres`。不引入个人维护的小库。

## 已知限制

- ICO 导出目前只生成“组合多尺寸文件”，不生成每个尺寸单独的 `.ico`
- SMB 阻塞调用无法从 Rust 侧中断，超时看门狗只保证 UI 不冻结并给出失败提示
- 不支持 SVG 编辑（只读查看）
- 仅支持 Windows

## 许可

MIT，见 [LICENSE](LICENSE)。
