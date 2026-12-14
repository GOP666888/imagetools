# ImageViewer 代码全面检查报告

- 检查日期：2026-12-14
- 检查对象：本仓库当前工作区代码（`Cargo.toml`、`build.rs`、`src/**`、`.github/workflows/ci.yml`）
- 检查方式：逐文件静态审查 + 本地构建/测试验证 + 针对可疑点的最小复现
- 约束：本次仅分析，未修改仓库中的任何代码或配置；所有结论只以当前实际代码为依据，不引用历史文档或 README 中的描述。

---

## 0. 验证基线

| 项目 | 结果 |
| --- | --- |
| `cargo check --all-targets` | 通过，无编译错误、无警告 |
| `cargo test --lib` | 55 个测试全部通过 |
| 可疑点复现 | SVG 尺寸解析存在可稳定复现的 panic（见 P1-1）；在临时目录中用外部探针调用本 crate 的公开 API 验证，未改动仓库代码 |

说明：现有测试覆盖了格式检测、ICO 导出、缓存、设置持久化、WIC/Shell 缩略图等，但**没有覆盖 Unicode 边界、模态对话框消息重入、高倍缩放内存行为**等本报告涉及的路径。

---

## 1. 问题汇总

| ID | 严重度 | 位置 | 问题摘要 |
| --- | --- | --- | --- |
| P1-1 | 高 | `src/renderer/unified.rs:396-401`、`428-455` | SVG 尺寸兜底解析用小写化副本的字节偏移切原字符串，含非 ASCII 字符时可越界 panic |
| P2-1 | 中 | `src/native_app.rs:3025-3033`、`1154/1165/1337/1477`、`:2892-2897` | 模态对话框/弹出菜单期间 `try_borrow_mut` 失败会丢弃缩略图完成通知，结果可能滞留队列 |
| P2-2 | 中 | `src/renderer/unified.rs:635-642`、`src/native_app.rs:812-820`、`:718-721` | SVG 高倍缩放最高按 8192px 光栅化且长期保留 CPU BGRA 副本，内存可达数百 MB；5x 缩放实际只按 4x 光栅化 |
| P2-3 | 中 | `src/native_app.rs:1327-1390` | 另存为时 SVG/ICO 分支不强制扩展名，可把 SVG 内容写入 `.png`、把 PNG 内容写入 `.svg` 等 |
| P3-1 | 低 | `src/native_app.rs:1855/1869` | 过期缩略图结果无条件移除 `thumb_in_flight`，可能误删新请求的在途标记，导致重复请求 |
| P3-2 | 低 | `src/viewer/mod.rs:65-86`、`src/native_app.rs:1633-1635`、`:522`、`:2583-2595` | 死代码/未启用功能：`zoom_default_or_fit` 仅测试使用、`sync_status` 是空实现、`ViewBackground` 的三个变体无 UI 入口 |
| P3-3 | 低 | `src/detector/mod.rs:52-84`、`86-100` | magic 检测 `BM` 前缀与 SVG 文本启发式存在误判可能 |
| P3-4 | 低 | `src/native_app.rs:2463-2488`、`2592`、`:401` | 旋转菜单对 SVG/ICO 仍可点但静默无效；最近文件菜单只列 10 项而 ID 支持 20 项 |
| P3-5 | 低 | `src/thumbnail_store.rs:70-76`、`111-128`；`src/state/settings.rs:149-163` | 缓存键用 `to_string_lossy`、固定临时文件名，理论上存在键碰撞/并发写竞争 |
| P3-6 | 低 | `src/native_app.rs:2552-2558`、`2579`；`src/shell_thumb.rs:80`；`src/wic_thumb.rs:60` | 少量边界健壮性问题：坐标加法溢出、硬编码 `DRIVE_REMOTE`、位图尺寸 u32 溢出理论风险 |

---

## 2. 详细发现

### P1-1（高）SVG 尺寸兜底解析在非 ASCII 输入上 panic

**位置**

- `src/renderer/unified.rs:377-393` `try_parse_svg_dims`
- `src/renderer/unified.rs:396-424` `parse_svg_dims_fallback`，关键行 `:397-400`
- `src/renderer/unified.rs:428-455` `extract_attribute`，关键行 `:429`、`:441`

**问题**

兜底解析器先在 `text.to_lowercase()` 的副本上查找 `<svg`、`>` 和属性名，再把得到的**字节偏移**直接用于切片原始 `text`。`String::to_lowercase()` 会改变 UTF-8 字节长度（例如 `İ`(U+0130, 2 字节) → `i` + U+0307(共 3 字节)；`Å`(U+212B, 3 字节) → `å`(2 字节)）。偏移一旦落在原字符串的字符中间，`&text[start..=tag_end]` 或 `tag[position + name.len()..]` 就会 panic。

`extract_attribute` 还有同一根因的第二种表现：即使不 panic，属性名位置错位也会导致 `width`/`height`/`viewBox` 解析失败（本报告中已复现“本应解析出 320×200 却返回 `None`”的情形）。

**复现与证据**

在未修改仓库的前提下，用临时外部 crate 调用本项目的公开 API：

```rust
let svg = "<svg data-foo=\"İ\" width=\"0\" height=\"0\">İ</svg>";
imageviewer::renderer::try_parse_svg_dims(svg.as_bytes());
```

实际输出：

```
thread 'main' panicked at D:\code\imagetools\src\renderer\unified.rs:400:20:
end byte index 41 is not a char boundary; it is inside 'İ' (bytes 40..42 of string)
```

（触发兜底分支需要 `usvg::Tree::from_data` 失败或解析出的尺寸为 0；上例用 `width="0" height="0"` 使 usvg 得到的尺寸无效后进入兜底。含非 ASCII 文本但尺寸正常的 SVG 会由 usvg 提前返回，因此问题更隐蔽。）

**影响**

- `load_file_state`（`unified.rs:97`）和 `render_thumbnail`（`unified.rs:183`）都会调用该函数。
- 主线程打开此类 SVG 时 panic 会被 `window_proc` 的 `catch_unwind`（`native_app.rs:2717-2722`）吞掉，表现为“打开图片没有任何反应”，无错误提示。
- 缩略图 worker 中的 panic 被 `catch_unwind`（`native_app.rs:251-255`）转成“缩略图解码发生 panic”，该文件被永久标记为失败（`thumb_failed`）直到代际变化。
- 任何包含非 ASCII 字符的根标签属性/文本且尺寸为 0 或 usvg 解析失败的 SVG 都可能触发。

**建议方向（仅分析）**：不要在小写化副本上计算用于原始 `str` 的字节偏移；改为先取原始标签子串再在其上做不区分大小写的匹配，或保证所有切片仅在同一个字符串/同一套偏移上进行，并对 `get(..)` 返回值做防御式处理。

---

### P2-1（中）模态交互期间完成通知被丢弃，缩略图可能长期停留在占位状态

**位置**

- `src/native_app.rs:3025-3033` `app_state()` 使用 `try_borrow_mut()`，重入时返回 `None`
- 模态入口：`native_app.rs:1154`（`pick_file`）、`:1165`（`pick_folder`）、`:1337`（`save_file`）、`:1477`（导出 ICO 的 `save_file`）、`:2400-2512`（`TrackPopupMenu` 上下文菜单）
- 被丢弃的通知：`native_app.rs:2892-2897` `WM_APP_THUMB_READY` → `drain_thumbnail_results`
- worker 只在完成时投递一次：`native_app.rs:286-296`

**问题**

`WM_COMMAND` 等处理器持有 `RefMut<NativeAppState>` 并调用模态对话框/菜单。Windows 模态循环仍会把其它消息派发到本线程的窗口过程；此时 `app_state()` 因 `try_borrow_mut` 失败返回 `None`，消息被静默丢弃。缩略图 worker 的 `WM_APP_THUMB_READY` 每完成一次请求只发一次，错过后不会补发，且 `open_dialog` / `save_as_dialog` 等返回后没有主动 `drain_thumbnail_results`。

**影响**

- 在文件对话框/菜单打开期间完成的缩略图结果会滞留在 `worker.rx` 中，界面继续显示占位块或“加载中”。
- 只有当后续**另有**缩略图完成并投递新的 `WM_APP_THUMB_READY` 时，积压结果才会被一并 drain；若可见范围内没有新的请求，界面可一直不刷新。
- 同时 `WM_TIMER` 看门狗与 `WM_PAINT` 在重入期间也会被丢弃，超时反馈与重绘被推迟（影响较小）。

**建议方向（仅分析）**：模态调用返回后主动 drain 一次结果并触发重绘；或把结果通知改为可合并/可重放的事件（例如在 `WM_ACTIVATE`/`WM_PAINT` 中也 drain），避免依赖一次性投递。

---

### P2-2（中）SVG 高倍缩放的内存与清晰度问题

**位置**

- `src/renderer/unified.rs:622-655` `render_surface_for_view`：`:635` 把 `zoom` 钳在 `1.0..=4.0`，`:636-641` 目标尺寸钳到 8192
- `src/renderer/unified.rs:468-483` `rasterize_svg`：`Pixmap::new(width,height)` → `pixmap.take()`
- `src/native_app.rs:812-820` `apply_render_surface`：`bgra = rgba_to_premultiplied_bgra(&surface.rgba)`
- `src/native_app.rs:672-723` `recreate_bitmap`：仅位图源在创建 D2D 位图后清空 `bgra`（`:719-721`）

**问题**

1. `ViewTransform::ZOOM_MAX = 5.0`（`src/viewer/mod.rs:21`），但 SVG 光栅化的缩放上限是 4.0。500% 时位图只按 4 倍生成，再被 D2D 拉伸到 5 倍显示，清晰度下降且与实际缩放比例不一致。
2. 目标尺寸钳制到 8192，`rasterize_svg` 会按等比生成最高约 8192×8192 的 RGBA，即约 256 MB；`apply_render_surface` 再转换成同量级的预乘 BGRA（`self.bgra`），D2D 位图还要再拷贝一份。对于 SVG，`self.bgra` **不会被释放**（只有 `FileCache::Bitmap` 分支会 `clear()`），因此 CPU 侧的大副本长期驻留。
3. 小尺寸 SVG 在大窗口下也会被强制按视口尺寸光栅化（`target_w.max(viewport_w)`、`.max(viewport_h)`），造成不必要的分配。

**影响**：高分辨率 SVG 放大/拖动窗口时可能出现数百 MB 级内存占用、卡顿，甚至分配失败；500% 下图像模糊。

**建议方向（仅分析）**：统一缩放上限与 `ViewTransform::ZOOM_MAX`；按视口自适应而不是把两维都放大到视口尺寸；为 SVG/ICO 也提供 BGRA 副本的释放/按需重建策略，或降低单帧像素上限。

---

### P2-3（中）另存为时扩展名与内容格式可能不一致

**位置**：`src/native_app.rs:1327-1367`（SVG 分支 `:1367`；ICO 分支 `:1345-1347`、`:1368-1388`）

**问题**

- 位图分支对未知扩展名会改写路径为 `.png`（`:1359-1363`），但 SVG 分支直接 `std::fs::write(&path, bytes)`；用户在保存对话框手输 `foo.png` 时，会把 SVG 文本写入 PNG 文件。
- ICO 分支只在 `path.extension().is_none()` 时补 `.png`（`:1345-1347`）；若手输 `foo.svg`，则 `:1383` 会把 PNG 编码数据写入 `.svg` 文件，而代码注释中恰恰强调要避免这种误导。
- 对话框过滤器只限制建议后缀，`SetDefaultExtension` 不会覆盖用户显式输入的后缀。

**影响**：生成“扩展名与内容不符”的文件，之后本程序自身或其它软件按扩展名解码会失败；SVG 分支还会产生看似图片实为文本的“坏图”。

**建议方向（仅分析）**：对所有分支统一做“扩展名→实际编码格式”的规范化，无法匹配时改写扩展名并提示用户，而不是只校验 `extension().is_none()`。

---

### P3-1（低）过期结果误删新请求的在途标记，可能产生重复请求

**位置**：`src/native_app.rs:1855`、`:1869`（`drain_thumbnail_results`）

```rust
self.thumb_in_flight.remove(&(path.clone(), size)); // 对任何 outcome 都执行
```

**问题**

`bump_thumbnail_epoch()`（`:1227-1231`）会清空 `thumb_in_flight`，但旧请求仍在 worker 队列中。若新请求以相同的 `(path, size)` 重新入队，旧结果返回时会把新请求的在途标记删除，导致同一条目被重复投递，并可能覆盖缓存写入。

**影响**：循环缩略图尺寸、切换目录/画廊等场景下出现重复解码和重复磁盘缓存写；通常只是效率与缓存抖动问题，不影响正确性。

---

### P3-2（低）死代码与未启用功能

| 位置 | 说明 |
| --- | --- |
| `src/viewer/mod.rs:65-86` | `zoom_default_or_fit` 仅被自身测试调用，生产代码从未使用；且它不像 `fit_to` 那样钳制 `ZOOM_MIN`，超大图可得到低于 10% 的缩放，一旦启用会与缩放步进逻辑不一致。 |
| `src/native_app.rs:1633-1635` | `sync_status(&self, _hwnd)` 只构造一个 `HSTRING` 后丢弃，是空操作；被 10 余处调用，实际状态文字由 `WM_PAINT` 中的 `paint_chrome` 绘制。属于误导性死代码。 |
| `src/native_app.rs:522`、`:2583-2595` | `ViewBackground` 的 `White` / `Black` / `Checkerboard` 变体有绘制实现，但 `background` 从未被修改，无任何 UI/菜单入口。 |

---

### P3-3（低）文件类型启发式存在误判空间

**位置**：`src/detector/mod.rs:52-84`（`detect_by_magic`）、`:86-100`（`is_svg_bytes`）

- `BM` 只要两个字节就判定为 BMP，优先于后缀兜底。以 `BM` 开头但实际是其它格式/损坏的文件会被当作 BMP 并在解码阶段失败，即使其扩展名是正确的 `.png`。
- `is_svg_bytes` 在前 512 字节任意位置查找 `<svg`；未知二进制文件内容中若恰好包含 `<svg ` 会被判为 SVG（magic 已匹配常见格式时不会走到这里，影响面有限）。
- `parse_length`（`unified.rs:460-466`）只提取数字、`.` 和 `-`，科学计数法（如 `1e3`）会被解析为 `1`。

---

### P3-4（低）UI 可用性与状态反馈不一致

- `src/native_app.rs:2487-2488`：旋转菜单项无条件 `MF_STRING`，对 SVG/ICO 也处于可点状态，但 `rotate_cw`/`rotate_ccw`（`:1574-1604`）只处理 `FileCache::Bitmap`，点击后无任何反馈。
- `src/native_app.rs:2413`：最近文件只追加前 10 项，而 `ID_RECENT_BASE` 空间与 `recent_files` 上限都是 20（`:143-144`、`settings.rs:170`）；后 10 项只能通过配置文件/其它路径间接访问。
- `src/native_app.rs:2019-2028`：导航箭头热区使用固定 80×100 像素，而工具栏/按钮均按 DPI 缩放，高 DPI 下热区与视觉比例不一致。

---

### P3-5（低）缓存与持久化的边界健壮性

- `src/thumbnail_store.rs:70-76`：缓存键由 `source.to_string_lossy()` 生成，含不可 UTF-8 表示字符的不同路径可能映射到相同哈希，从而命中错误缩略图。
- `src/thumbnail_store.rs:111-128` 与 `src/state/settings.rs:149-163`：临时文件名固定（`<key>.png.tmp` / `settings.json.tmp`），多实例或并发写同一路径时存在竞争；设置保存失败回退到非原子 `fs::write`。
- `src/state/settings.rs:130-133`、`native_app.rs:730/1194/…`：`settings.save()` 在 UI 线程同步执行并 `sync_all`，APPDATA 位于慢速/网络位置时可能造成可感知卡顿。

---

### P3-6（低）其它边界问题

- `src/native_app.rs:2552-2558`：`is_window_position_visible` 中 `x + width`、`y + height`、虚拟屏幕加法都可能 `i32` 溢出（损坏的配置值可触发 debug panic / release 回绕）。
- `src/native_app.rs:2579`：硬编码 `DRIVE_REMOTE = 4`，虽然取值正确，但缺少具名常量，可读性差。
- `src/shell_thumb.rs:80`：`biSizeImage = width * height * 4` 使用 `u32` 计算，极端尺寸下理论上溢出；实际受 Shell 缩略图尺寸限制，风险很低。
- `src/wic_thumb.rs:60`：缓冲区使用 `saturating_mul` 分配后直接 `CopyPixels`，若发生饱和但实际需要更大缓冲会有越界风险；同样受 WIC 返回的尺寸限制。
- `src/renderer/unified.rs:319`：Windows 目录枚举使用 `String::from_utf16_lossy`，含孤立代理项的文件名会被改写，导致后续按该路径解码失败。
- `src/native_app.rs:483-487`：命令行只取第 1 个参数且按空格拆分，包含空格且未加引号的路径会被截断（窗口拖放和对话框路径正常）。

---

## 3. 未发现明显问题的部分（抽查结论）

以下模块经审查逻辑自洽，且与现有测试一致，未列出缺陷：

- `renderer/unified.rs` 中 `rgba_to_premultiplied_bgra` / `dynamic_image_to_premultiplied_bgra` 的通道顺序、预乘与容量计算。
- `ico_export.rs` 的 letterbox 缩放、尺寸过滤/去重、256 尺寸目录项处理；`ico_reader.rs` 的 WIC 逐帧解码与帧回退。
- `gallery_cache.rs` 的 LRU 淘汰与 `Arc` 共享；`thumbnail_store.rs` 的失效戳与 PNG 编解码往返。
- `state/settings.rs` 的损坏文件备份、缺省字段兼容（含 `Option` 字段缺省）、原子写主流程。
- D2D 绘制流程中 `BeginDraw`/`EndDraw` 的配对与设备丢失后的目标重建（`native_app.rs:2051-2068`）。
- `window_proc` 的 panic 兜底与 `RefCell` 借用策略本身（问题在于消息被丢弃的后果，见 P2-1）。
- 构建配置：`build.rs` 的 PerMonitorV2 manifest 与图标嵌入；`Cargo.toml` 特性与代码实际使用的 Windows API 对齐（`windows-numerics` 与 `Foundation_Numerics` 重复属于冗余而非错误）。

---

## 4. 建议的后续验证方向（本次未实施）

1. 增加针对 Unicode SVG（`İ`、`Å`、组合字符）的 `try_parse_svg_dims` 单元测试，覆盖返回 `None` 与 panic 两类边界。
2. 在人工交互测试中验证：打开文件对话框期间画廊缩略图是否完成加载（P2-1）。
3. 对大尺寸 SVG 执行 100%→500% 缩放，记录进程内存曲线与帧耗时（P2-2）。
4. 另存为时手输错误扩展名（`.png`/`.svg`/无后缀）检查生成文件的实际格式（P2-3）。

---

## 5. 附：检查覆盖范围

| 文件 | 行数 | 状态 |
| --- | --- | --- |
| `src/native_app.rs` | 3178 | 全文审查 |
| `src/renderer/unified.rs` | 655 | 全文审查 |
| `src/state/settings.rs` | 300 | 全文审查 |
| `src/detector/mod.rs` | 217 | 全文审查 |
| `src/native_dialog.rs` | 192 | 全文审查 |
| `src/viewer/mod.rs` | 183 | 全文审查 |
| `src/wic_thumb.rs` | 167 | 全文审查 |
| `src/ico_reader.rs` | 165 | 全文审查 |
| `src/thumbnail_store.rs` | 163 | 全文审查 |
| `src/ico_export.rs` | 148 | 全文审查 |
| `src/shell_thumb.rs` | 143 | 全文审查 |
| `src/gallery_cache.rs` | 150 | 全文审查 |
| `src/state/file.rs` | 164 | 全文审查 |
| `src/state/thumbnail_size.rs` | 40 | 全文审查 |
| `src/lib.rs` / `src/main.rs` / `src/renderer/mod.rs` / `src/state/mod.rs` | 16 / 30 / 16 / 7 | 全文审查 |
| `Cargo.toml` / `build.rs` / `.github/workflows/ci.yml` / `Cargo.lock` | — | 配置审查 |

---

## 6. 复核与修复记录（第二轮）

对第 1~5 节的每条发现逐项重新校验，结果如下。

### 6.1 确认为真实问题并已修复

| ID | 复核结论 | 已实施的处理 | 代码位置 |
| --- | --- | --- | --- |
| P1-1 | **真实**：用仓库实际代码再次复现，旧实现在 `unified.rs:400` panic；非 ASCII 字符在任何位置都可能触发 | 把 `to_lowercase()` 改为 `to_ascii_lowercase()`（保留 UTF-8 字节偏移一一对应），并把切片改为 `text.get(..)?` / `tag.get(..)?` 防御式访问；新增 Unicode 回归测试 | `src/renderer/unified.rs:401-440`、`548-566` |
| P2-1 | **真实**：`try_borrow_mut` 在模态循环期间必然失败，而完成通知只投递一次 | 在 `WM_PAINT` 与 `WM_ACTIVATE` 中兜底调用 `drain_thumbnail_results`，即使原通知被丢弃，积压结果也会在下一次绘制/激活时被消费 | `src/native_app.rs:2920`、`:3004`、`:3017` |
| P2-2 | **真实**：4.0 与 `ZOOM_MAX=5.0` 不一致；8192px 光栅化内存过大；按视口放大属于无效分配 | 光栅缩放不再钳在 4.0（与 5x 对齐），去掉按视口强行放大的逻辑，单帧边长上限降为 4096；新增 5x 缩放分辨率断言 | `src/renderer/unified.rs:243`、`:687-693`、`605-616` |
| P2-3 | **真实**：过滤器/默认后缀不能约束用户手输后缀 | 保存后按实际写入内容强制修正扩展名：ICO 帧一律 `.png`、SVG 一律 `.svg`；位图分支原有未知后缀改写逻辑保留 | `src/native_app.rs:1346-1355` |
| P3-1 | **真实**：过期结果无条件 `remove` 会删掉同 key 新请求的标记 | 仅在 `thumb_pending` 中仍存在该 id 时才清理 `thumb_in_flight`（超时/换代际时已由看门狗/`bump` 清理） | `src/native_app.rs:1867-1871`、`:1882-1886` |
| P3-4（仅旋转项） | **真实**：非位图点击旋转静默无效 | 旋转菜单项按 `FileCache::Bitmap` 可用性置灰 | `src/native_app.rs:2503-2510` |
| P3-6（坐标溢出 / DIB 尺寸） | **真实但边界**：损坏配置或极端尺寸下整数溢出 | 位置校验改用 `saturating_add`；`biSizeImage` 改用 `saturating_mul` | `src/native_app.rs:2580-2583`、`src/shell_thumb.rs:80` |

### 6.2 复核后判定为假阳性或无需修复（未改动代码）

| ID | 判定理由 |
| --- | --- |
| P3-2 | `sync_status` 空实现、`zoom_default_or_fit` 仅测试使用、`ViewBackground` 其它变体无入口——均为死代码/未启用功能，**不产生用户可见的正确性缺陷**，属于可选清理而非 BUG。 |
| P3-3 | `BM` 两字节误判时文件本身已损坏（缺少 PNG 等真实 magic），按后缀解码同样失败；`<svg` 文本启发式在已知格式 magic 之后才运行，未知二进制误判后也会解码失败。无实际收益，跳过。 |
| P3-4（最近文件 10 项） | 菜单只显示 10 项是与最近文件列表上限（20）独立的产品设计取舍，不是逻辑错误，跳过。 |
| P3-5 | 缓存键 `to_string_lossy` 碰撞与固定临时文件名的并发写，都需要非 UTF-8 路径或多个进程同时写同一键才能触发，且本程序为单实例；属于理论风险，跳过。 |
| P3-6（其余项） | `DRIVE_REMOTE=4` 硬编码但取值正确；WIC 缓冲区饱和乘法后有 `catch_unwind` 兜底；`from_utf16_lossy` 只影响非法文件名；无引号命令行参数是 Windows 运行时参数解析行为，程序侧无法修正。均跳过。 |

### 6.3 修复后验证

- `cargo check --all-targets`：通过，无错误、无警告。
- `cargo test --lib`：**57 项全部通过**（新增 `svg_dims_fallback_is_unicode_safe`、`svg_view_raster_follows_zoom` 两项回归测试）。
- 对 P1-1 的原始外部探针重新执行：6 个含非 ASCII 的 SVG 用例全部正常返回，原先 panic 的用例现返回 `Ok(None)`，无 panic。
- 本轮仅修改了上述源码文件与本报告；未新增或修改其它配置。

---

## 7. 后续补充：画廊返回逻辑

**用户反馈**：画廊模式点开图片后没有返回逻辑。

**复核结论**：切换入口实际存在（右侧工具栏按钮 + 右键菜单“切换画廊”，均依赖 `gallery_dir`/`gallery_entries` 非空），但存在三点真实缺口：

1. `WM_KEYDOWN` 没有处理 `VK_ESCAPE`，用户常用的 Esc 返回无效；
2. 返回时走 `open_gallery()`，无条件把 `gallery_scroll_y` 重置为 0，从列表中段点开的图片返回后会被带回第一行；
3. 查看模式下按钮文案“画廊”、菜单文案“切换画廊”语义模糊，不像明确的“返回”操作。

**已实施**：

- 新增 `NativeAppState::return_to_gallery()`：直接恢复 `gallery_mode`，保留并钳制原滚动位置，沿用已有目录扫描结果与 GPU/内存缩略图缓存，不触发重新枚举（网络目录尤其重要）；
- `show_gallery_for_current_context()` 改为优先调用该返回方法；
- `WM_KEYDOWN` 增加 Esc → 返回画廊（无可返回上下文时交回 `DefWindowProc`）；
- 工具栏按钮在查看模式且存在画廊上下文时显示“返回”，右键菜单对应显示“返回画廊/查看图片”。

**验证**：`cargo check --all-targets` 无警告；`cargo test --lib` 57 项全部通过。

---

## 8. 渲染架构重构与菜单现代化（本次实施）

**选择方案**：采用“完整客户区 D2D + 内容裁剪 + D2D 绘制工具条/状态栏”，而不是子窗口方案。理由：所有输入/焦点/拖放事件仍由唯一主 HWND 处理，无需转发鼠标消息、无需管理子窗口生命周期；根因（GDI 与 D2D 分层、HWND 目标被拉伸覆盖整个客户区）被彻底消除。

**具体改动**：

1. `D2D1_HWND_RENDER_TARGET_PROPERTIES::pixelSize` 与 `Resize()` 改为整个客户区（`native_app.rs:643`、`layout_controls`）。
2. `render()` 在 `BeginDraw` 后先清空整客户区，用 `PushAxisAlignedClip(render_rect)` 把图像/画廊内容限制在绘制区，绘制完内容后在同一帧里用 D2D 画工具条与状态栏，最后统一 `EndDraw`（`native_app.rs:2108`）。局部失效不再擦掉工具栏。
3. 新增 `draw_chrome()`（圆角按钮、悬停高亮、DirectWrite 文本）与 `ensure_fonts()`（按 DPI 缓存 `Microsoft YaHei UI` 文本格式，`native_app.rs:2162`、`:2271`）。
4. 删除原 GDI `paint_chrome` / `fill_rect` / `frame_rect` / `draw_text_line` / `rgb`；`WM_PAINT` 只保留 `BeginPaint`/`EndPaint` 用于验证窗口。
5. 工具栏按钮增加悬停状态 `toolbar_hover`，`WM_MOUSEMOVE` 更新并按需重绘。
6. 右键菜单改为自绘（`MFT_OWNERDRAW` + `WM_MEASUREITEM`/`WM_DRAWITEM`）：深色/浅色主题背景、圆角高亮、矢量单色图标、DPI 感知字体；最近文件由子菜单改为平铺 5 项；不可用项（如非位图旋转、无 ICO 时的切帧）置灰。菜单样式通过线程局部 `MENU_PAINT` 传递，避免在 `TrackPopupMenu` 嵌套循环中与 `RefCell<NativeAppState>` 冲突。
7. `Cargo.toml` 新增 `Win32_Graphics_DirectWrite` 与 `Win32_UI_Controls` 特性。

**验证**：`cargo check --all-targets` 无警告；`cargo build` 链接成功；`cargo test --lib` 57 项全部通过。

### 8.1 后续修复：自绘菜单无法显示

**现象**：右键菜单完全没有出现。

**根因**：`WM_MEASUREITEM` / `WM_DRAWITEM` 处理器用 `wparam == ODT_MENU` 判断消息来源。实际运行验证（临时日志，已移除）发现 `TrackPopupMenu` 发出的这两个消息 `wParam = 0`，判断恒为假，导致 `MEASUREITEMSTRUCT` 的宽高从未被填写（保持 0），菜单项尺寸为零，菜单窗口不可见；同时 `WM_DRAWITEM` 也不会自绘。此外 `lparam` 空指针判断被误写成 `!lparam.0 != 0`。

**修复**：改为直接检查结构体中的 `CtlType == ODT_MENU`，并修正 `lparam.0 != 0` 判断。重新构建后实际右键截图确认菜单正常显示（含图标、主题背景、最近文件、置灰项）。

**验证**：`cargo check --all-targets` 无警告；`cargo test --lib` 57 项全部通过。
