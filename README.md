# RongPin 0.2.2

轻量托盘截图工具。启动后不打开首页。左键单击托盘图标开始截图，右键打开功能菜单和快捷键设置。如果 Windows 把图标收起，请在任务栏通知区的小箭头中找橙色取景框图标。

## 贴图取字

1. 按 **Ctrl + Alt + A**，拖出选区，按 **P** 将它贴在原处。也可以直接按 **Ctrl + Alt + V** 贴出剪贴板图片。
2. 每张贴图都会在后台识别。识别较慢时右下角会暂时显示小圆点。鼠标移到文字上会变成文本光标，直接拖选，按 **Ctrl + C** 复制所选文字。支持反向选择、跨行选择、Shift 扩选及 Ctrl + A 全选。
3. 双击文字选中该文字块，**双击非文字区域关闭贴图**。拖动空白位置移动，文字密集时按住 Alt 拖动。滚轮缩放，Esc 关闭。
4. 未选中文本时 Ctrl + C 复制整张图片。Ctrl + Shift + C 始终复制图片。按 Ctrl + S 保存，或在贴图上右键选择操作。
5. 只想取字时，按 **Ctrl + Alt + O** 并框选，或在截图工具栏按 **O**。结果直接在贴图上全选，无需打开识别面板。按 Ctrl + C 即可复制。

## 托盘菜单与快捷键

| 默认按键 | 功能 |
| --- | --- |
| Ctrl + Alt + A | 区域截图，Windows 下也可单击窗口 |
| Ctrl + Alt + O | 取字贴图，识别完成后预选全部文字 |
| Ctrl + Alt + V | 剪贴板贴图 |
| Ctrl + Alt + F | 全屏截图并进入标注 |

右键托盘图标，选择“修改快捷键”，再点对应操作并按下新的组合键。Esc 取消。若原按键已被占用，菜单会标出冲突，程序每 5 秒重试。旧版本仍在运行时，请在保留好所需图片后从旧版菜单退出。快捷键保存在 Windows 的 `%LOCALAPPDATA%\RongPin\keys.json`，其他平台使用 `~/.config/RongPin/keys.json`。

托盘还提供截图延时、长截图、区域录制、打开图片编辑或贴图、编辑剪贴板图片、最近截图、关闭所有贴图及退出。最近记录仅在本次运行的内存中保留，最多 5 张。

## 截图和录制

- 按住 Shift 拖动框选正方形，选区前按 C 复制色值。选区后可用方向键微调，Shift + 方向键移动 10 像素。Ctrl + A 全选。
- 支持方框、椭圆、箭头、自由画笔、马赛克、文字。Enter 提交文字，Shift + Enter 换行。Ctrl + Z 撤销，Ctrl + Y 重做。Enter 或 Ctrl + C 复制图片，Ctrl + S 保存 PNG 或 JPG。
- 长截图请避开固定顶栏和动画，框选滚动区后启动拼接，向下缓慢滚动并保留重叠内容。点击“完成”后可以滚轮缩放，Alt 拖动查看，按 0 恢复适应窗口。上限为 30000 像素高或 4000 万像素。
- MP4 / GIF 录制不带声音。录制使用程序同目录或 PATH 下的 FFmpeg，MP4 使用 libx264，GIF 使用 palettegen 和 paletteuse。只有录制需要 FFmpeg。

## 离线部署

解压完整 Windows x64 便携包，保持 `RongPin.exe` 与 `runtime/win-x64/` 的相对位置。文字检测和识别模型编译在 EXE 中，ONNX Runtime CPU 库随包分发。Windows 不需要 OCR 语言包、Python、PaddlePaddle、PixPin 或网络连接。截图遮罩、标注工具和贴图在 Windows 上使用 WebView2。关闭最后一张贴图不会退出托盘进程，模型会在闲置约两分钟后释放。

识别针对横排中文、英文和数字。选字坐标使用检测区域和 CTC 时序估计，竖排、倾斜、低对比度或特别密集的文字可能出现偏差。复杂表格及数学公式没有结构化还原。受系统保护的窗口可能无法截取。

## 源码构建

Rust 1.91.0。Windows x64 使用 MSVC 和 Windows SDK。项目内置该目标的 ONNX Runtime 文件。前端资源直接嵌入程序，不需要 Node 服务。

```powershell
cargo build --locked --release
cargo test --locked --release --workspace
cargo clippy --locked --release --workspace --all-targets -- -D warnings
node tests/pin.cjs
node tests/presentation.cjs
```

构建产物在 `target/release/`，包括程序和相邻的 runtime 目录。Node 仅用于执行交互回归测试。启动 `cargo run --release --features pin-demo` 可使用内置测试图验证编辑器、P 贴图和 O 取字，开始前先退出同版本托盘程序。该功能默认关闭。额外执行 `cargo test --release --workspace -- --include-ignored` 会短暂录制桌面左上角 81 × 65 像素并验证两种编码，随后删除测试视频。

- `ocr/` 是独立的 Rust 推理库。可单独执行 `cargo test --release -p rongpin-ocr`。测试覆盖浅色、深色、小字号、空白图和字符坐标。
- `src/capture.rs` 隔离系统抓屏实现。Windows 使用 GDI 和 DWM，其余桌面目标使用 screenshots。自动探测窗口仅在 Windows 提供。
- `src/tray.rs` 管理系统菜单。`src/ocr.rs` 负责后台队列及释放模型。`ui/pin.js` 处理文字命中、选择高亮与快捷键。
- macOS 及 Linux 原生构建前，可在对应机器运行 `python3 scripts/runtime.py`，从校验过的 ONNX Runtime 1.22.0 发行包提取本机架构的动态库。此步骤只在构建时需要。macOS 使用 WKWebView，Linux 还需 GTK3、WebKitGTK 4.1、AppIndicator 及截图所需的系统库。不同桌面的录屏权限、Wayland 限制、托盘行为和缩放方式可能有差异。
- 本次已在 Windows x64 实机验证。Linux x64 和 macOS 的运行库提取经过验证，尚未在这两个系统上编译、运行整套桌面应用。

模型来源、许可证和二进制校验值见 [第三方说明](licenses/README.md)。
