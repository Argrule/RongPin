<div align="center">

![RongPin — 截图、贴图，在图上直接选字](assets/banner.svg)

<p>
  <a href="https://github.com/Argrule/RongPin/actions/workflows/windows.yml"><img alt="构建状态" src="https://github.com/Argrule/RongPin/actions/workflows/windows.yml/badge.svg?branch=main"></a>
  <a href="https://github.com/Argrule/RongPin/releases/latest"><img alt="最新版本" src="https://img.shields.io/github/v/release/Argrule/RongPin?label=%E6%9C%80%E6%96%B0%E7%89%88%E6%9C%AC&color=F15A28"></a>
  <img alt="Rust 1.91" src="https://img.shields.io/badge/Rust-1.91-202737?logo=rust">
  <img alt="离线 PaddleOCR" src="https://img.shields.io/badge/OCR-PaddleOCR%20v4%20%E7%A6%BB%E7%BA%BF-288AFF">
  <img alt="桌面平台" src="https://img.shields.io/badge/%E5%B9%B3%E5%8F%B0-Windows%20x64%20%7C%20macOS%20%7C%20Linux-475569">
</p>

<p>
  <strong><a href="https://github.com/Argrule/RongPin/releases/latest">下载最新版</a></strong> ·
  <a href="#核心特性">核心特性</a> ·
  <a href="#下载与安装">下载与安装</a> ·
  <a href="#快速上手">快速上手</a> ·
  <a href="#快捷键速查">快捷键速查</a> ·
  <a href="#贴图与离线取字">贴图与离线取字</a> ·
  <a href="#进阶功能">进阶功能</a> ·
  <a href="#源码构建">源码构建</a> ·
  <a href="https://github.com/Argrule/RongPin/issues">反馈问题</a>
</p>

</div>

**RongPin** 是一款使用原生 **Rust** 编写的桌面截图、贴图与离线取字工具，常驻系统托盘或 macOS 菜单栏。把参考画面钉在屏幕旁对照时，无需打开额外的识别窗口，就能像选中网页文字一样直接在贴图上拖选目标内容，按 <kbd>Ctrl</kbd> + <kbd>C</kbd>（Mac 用 <kbd>⌘C</kbd>）即刻复制。

程序内置 **PaddleOCR（PP-OCRv4）** 检测与识别模型及 **ONNX Runtime** 推理引擎，截图、贴图与文字识别**全程在本机离线运行**，无需联网，也无需另装 Python、Windows OCR 或 WebView2。

---

## 核心特性

下图的快捷键以 Windows 为例，Mac 用户请看[全局快捷键](#全局快捷键)。

![RongPin 四大核心特性概览](assets/features.svg)

---

## 下载与安装

前往 **[GitHub Releases 最新版](https://github.com/Argrule/RongPin/releases/latest)**（无需登录），在页面底部的 **Assets** 中按系统选择安装包。每个版本均附带 `SHA256SUMS.txt`，可用于校验下载文件完整性。

| 操作系统 | 安装包格式 | 安装与启动方式 |
| :--- | :--- | :--- |
| **Windows x64（安装版）** | `RongPin-*-windows-x64-setup.exe` | 退出旧版后运行安装程序，默认安装至当前用户目录，从开始菜单启动 |
| **Windows x64（便携版）** | `RongPin-*-windows-x64.zip` | 完整解压并保留同级 `runtime` 目录，双击 `RongPin.exe` 即可运行 |
| **macOS 13+ · Apple Silicon**（M 系列） | `RongPin-*-macos-arm64.dmg` | 打开磁盘映像，将 RongPin 拖入「应用程序」，首次截图时按提示授予屏幕录制权限 |
| **macOS 13+ · Intel** | `RongPin-*-macos-x64.dmg` | 安装和授权步骤同上 |
| **Ubuntu 24.04 x64** | `RongPin-*-linux-amd64.deb` | 执行 `sudo apt install ./RongPin-*-linux-amd64.deb`，从应用菜单或终端 `rongpin` 启动 |

> [!IMPORTANT]
> **平台支持说明**
> - 目前仅完整验证并保证 **Windows x64** 上的全部功能与交互体验；macOS 与 Linux 版本尚处于持续完善阶段。
> - 在 ** → 关于本机** 查看 Mac 型号。芯片为 Apple M 系列时下载 `arm64`，处理器为 Intel 时下载 `x64`。v0.4.1 的 `universal` 包兼容两种芯片，菜单与退出方式见下文。
> - macOS 应用采用临时签名，未经 Apple 开发者签名与公证，首次启动可能受系统限制。
> - **Linux**：安装 `.deb` 时可能需联网补齐 GTK 3、AppIndicator 与中文字体等系统依赖，建议在支持系统托盘的 **X11** 桌面环境下使用。

---

## 快速上手

![RongPin 托盘交互与三步上手工作流](assets/workflow.svg)

**多显示器** Windows 和 Linux 默认允许跨屏框选。在托盘菜单勾选「仅截取鼠标所在屏幕」可以限定到一块屏幕。Mac 始终截取鼠标所在屏幕。剪贴板贴图优先出现在鼠标所在屏幕。

**Windows** 用户可按上图操作，左键单击托盘图标截图，中键贴出剪贴板内容，右键打开菜单。Linux 通过桌面的托盘菜单操作。

**macOS** 启动后只在屏幕右上角显示 **RongPin 状态栏图标**，不占用底部 Dock。左键截图，中键贴出剪贴板内容，右键（触控板双指点按）打开菜单，可修改快捷键或选择「退出 RongPin」。

首次截图需要录屏权限。若无法截取其他应用窗口，请在「系统设置 → 隐私与安全性」的录屏权限中允许当前安装的 RongPin，退出后重新打开。macOS 14 及以上使用 ScreenCaptureKit，macOS 13 使用 Quartz。截图和导入的图片会转换到 sRGB，复制图片和保存 PNG 时写入相应的 ICC 配置。

**Mac 快速上手**　按 **F1** 框选，按 **F3** 或 **⌘T** 贴图，拖选图中文字后按 **⌘C** 复制。若按键调节了亮度或打开了调度中心，请用 **Fn + F1** 和 **Fn + F3**。

### 常见场景速查（Windows / Linux）

| 你想做什么 | 操作方式 |
| :--- | :--- |
| **截一张图直接发到聊天窗口** | 按 <kbd>Ctrl</kbd> + <kbd>F1</kbd> 拖出选区，松开鼠标自动复制图片，直接粘贴即可 |
| **把参考图钉在屏幕旁对照** | 按 <kbd>F1</kbd> 框选后按 <kbd>Ctrl</kbd> + <kbd>T</kbd> 置顶贴出；拖动空白处移动，滚动滚轮缩放 |
| **从图片里复制一段文字** | 直接在贴图文字上拖选，按 <kbd>Ctrl</kbd> + <kbd>C</kbd> 复制；双击非文字空白处关闭贴图 |
| **一次性提取整块文字** | 按 <kbd>Ctrl</kbd> + <kbd>Alt</kbd> + <kbd>O</kbd> 框选，识别完成后文字自动全选，按 <kbd>Ctrl</kbd> + <kbd>C</kbd> 复制 |
| **把文字或色值变成桌面便签** | 复制文本后按 <kbd>F3</kbd> 生成文字贴图；复制 `#F8713C` 或 `248, 113, 60` 自动生成色卡 |
| **临时让所有贴图让开视野** | 按 <kbd>Shift</kbd> + <kbd>F3</kbd> 一键隐藏全部贴图，再按一次在原位恢复 |

---

## 快捷键速查

### 全局快捷键

| 功能 | Windows / Linux | macOS |
| --- | --- | --- |
| 区域截图 | `F1` | `F1` |
| 快速截图并复制 | `Ctrl+F1` | `⌘F1` |
| 全屏截图 | `Ctrl+Alt+F` | `⌥⌘F` |
| 剪贴板贴图（截图时贴出选区） | `F3` | `F3` |
| 隐藏或显示全部贴图 | `Shift+F3` | `⇧F3` |
| 取字贴图并全选文字 | `Ctrl+Alt+O` | `⌥⌘O` |

Mac 上，⌘ 表示 Command，⌥ 表示 Option，⇧ 表示 Shift。部分键盘需同时按住 Fn 或地球仪键才能使用 F1、F3。参见 [Apple 功能键说明](https://support.apple.com/zh-cn/102439)。

右键单击托盘图标或 Mac 右上角的状态栏图标，选择 **修改快捷键 → 要更改的功能**，按下新的功能键或组合键，按 Esc 取消。若显示「冲突」，可更换组合键。释放被占用的快捷键后，RongPin 会自动重试注册。

### 截图与标注界面快捷键

下表及贴图操作以 Windows 为例。**Mac 上用 Command 代替 Ctrl，Option 代替 Alt**。撤销用 `⌘Z`，重做用 `⇧⌘Z`，清空全部标注用 `⌥⌘Delete`（退格键）。按 `⌘W` 关闭当前截图或贴图，`⌘Q` 退出应用。

| 功能 | 快捷操作 |
| :--- | :--- |
| **放大镜像素取色** | 框选前用 <kbd>W</kbd> <kbd>A</kbd> <kbd>S</kbd> <kbd>D</kbd> 微调光标，<kbd>Shift</kbd> 切换 `HEX` / `RGB`，按 <kbd>C</kbd> 复制色值 |
| **全屏选区 / 正方形选区** | <kbd>Ctrl</kbd> + <kbd>A</kbd> / 按住 <kbd>Shift</kbd> 拖动鼠标 |
| **复用上次选区 / 浏览历史** | 按 <kbd>R</kbd> 复用上次选区；无标注时按 <kbd>,</kbd> / <kbd>.</kbd> 前后切换最近截图 |
| **像素级移动选区** | 方向键每次移动 `1 px`，按住 <kbd>Shift</kbd> + 方向键每次移动 `10 px` |
| **放大 / 缩小选区边界** | <kbd>Ctrl</kbd> + 方向键 / <kbd>Ctrl</kbd> + <kbd>Shift</kbd> + 方向键 |
| **调节画笔粗细 / 隐藏工具条** | 选中标注工具后滚动**滚轮**（或点击 `+` / `−`）/ 按 <kbd>Space</kbd> 切换工具条显隐 |
| **文字输入确认 / 换行** | <kbd>Enter</kbd> 结束输入 / <kbd>Shift</kbd> + <kbd>Enter</kbd> 换行 |
| **撤销 / 重做 / 清空全部标注** | <kbd>Ctrl</kbd> + <kbd>Z</kbd> / <kbd>Ctrl</kbd> + <kbd>Y</kbd> / <kbd>Ctrl</kbd> + <kbd>Shift</kbd> + <kbd>Z</kbd> |
| **贴出选区 / 贴图并全选文字** | <kbd>Ctrl</kbd> + <kbd>T</kbd>、<kbd>P</kbd> 或选区内**单击鼠标中键** / 按 <kbd>O</kbd> 贴图并全选文字 |
| **复制图片到剪贴板** | <kbd>Enter</kbd> 或 <kbd>Ctrl</kbd> + <kbd>C</kbd> |
| **另存为 / 快速保存 PNG** | <kbd>Ctrl</kbd> + <kbd>S</kbd> 另存为 `PNG` 或 `JPEG` / <kbd>Ctrl</kbd> + <kbd>Shift</kbd> + <kbd>S</kbd> 快速保存（首次指定本次运行目录） |
| **取消当前工具或退出截图** | <kbd>Esc</kbd> |

---

## 贴图与离线取字

### 图上直接选字

图片贴出后自动在后台离线识别。文字便签可直接选择文字。灰度、反色、撤销和未切断文字行的裁剪会尽量复用现有结果。鼠标移至可选文字上方时，指针自动变为 `I` 型文本光标：

- **灵活选区**：支持跨行拖选、反向选择、按住 <kbd>Shift</kbd> 单击扩选、**双击**快速选中整行文字块，或按 <kbd>Ctrl</kbd> + <kbd>A</kbd> 全选。
- **智能复制**：已选中文字时按 <kbd>Ctrl</kbd> + <kbd>C</kbd> 复制文本；未选中文字时按 <kbd>Ctrl</kbd> + <kbd>C</kbd> 复制整张图（已有文字选区时，按 <kbd>Ctrl</kbd> + <kbd>Shift</kbd> + <kbd>C</kbd> 仍可强制复制原图）。
- **防误触拖动**：文字密集不易点到空白处时，按住 <kbd>Alt</kbd> 即可在任意位置直接拖动贴图。

> [!NOTE]
> 内置识别模型针对**横排中文、英文与数字**进行了优化。竖排、倾斜或低对比度文字可能出现漏字或选区偏移；复杂表格与数学公式会按普通文本行处理。

### 贴图交互与图像变换

| 操作目标 | 操作方式 |
| :--- | :--- |
| **缩放与不透明度** | 滚轮（或 <kbd>+</kbd> / <kbd>-</kbd>）缩放大小；<kbd>Ctrl</kbd> + 滚轮调节不透明度；**中键单击**或按 <kbd>0</kbd> 一键还原 |
| **微调贴图位置** | 方向键每次移动 `1 px`，按住 <kbd>Shift</kbd> + 方向键每次移动 `10 px` |
| **折叠为缩略图** | <kbd>Shift</kbd> + **左键双击**缩成小图，再次操作恢复原尺寸 |
| **鼠标穿透与窗口置顶** | 右键贴图切换**置顶**或开启**鼠标穿透**（穿透后可点击下方窗口；右键托盘 → **取消所有鼠标穿透**即可恢复） |
| **旋转、翻转与滤镜** | <kbd>1</kbd> 顺时针旋转、<kbd>2</kbd> 逆时针旋转、<kbd>3</kbd> 水平翻转、<kbd>4</kbd> 垂直翻转、<kbd>5</kbd> 灰度、<kbd>6</kbd> 反色（变换后自动重新识别文字） |
| **贴图内取色** | 按住 <kbd>Alt</kbd> 移动鼠标唤出放大镜，<kbd>Shift</kbd> 切换 `HEX` / `RGB`，按 <kbd>Alt</kbd> + <kbd>C</kbd> 复制色值 |
| **二次裁剪与副本标注** | 右键选择**裁剪**后拖出区域（<kbd>Esc</kbd> 取消）；按 <kbd>Space</kbd> 打开贴图副本进入完整标注界面 |
| **替换图片与撤销变换** | <kbd>Ctrl</kbd> + <kbd>V</kbd> 替换为剪贴板图片；<kbd>Ctrl</kbd> + <kbd>Z</kbd> 在最近一次图像变换前后切换 |
| **保存与多屏找回** | <kbd>Ctrl</kbd> + <kbd>S</kbd> 另存为，<kbd>Ctrl</kbd> + <kbd>Shift</kbd> + <kbd>S</kbd> 快速保存；切换外接显示器后可由托盘**找回屏幕外的贴图** |
| **关闭与恢复记录** | 按 <kbd>Esc</kbd> 或 <kbd>Ctrl</kbd> + <kbd>W</kbd> 关闭（托盘可恢复最后关闭的一张）；**双击非文字空白处**或按 <kbd>Shift</kbd> + <kbd>Esc</kbd> 则跳过此恢复记录 |

---

## 进阶功能

| 功能模块 | 使用说明 |
| :--- | :--- |
| **12 种标注与外部图片编辑** | 主工具条提供**矩形、椭圆、箭头、画笔、马赛克、文字**，点击 `•••` 展开**直线、荧光笔、模糊、自动编号（①②③）、橡皮擦**。支持调色板**吸管**画面取色，或复制 `#HEX` / `RGB` 后按 <kbd>Ctrl</kbd> + <kbd>V</kbd> 套用颜色。托盘亦可打开本地图片或剪贴板图像，编辑时按住 <kbd>Alt</kbd> 拖拽平移、<kbd>Ctrl</kbd> + 滚轮缩放、按 <kbd>0</kbd> 复位 |
| **滚动长截图** | 框选滚动内容区（避开固定顶栏或底栏），点击**开始滚动拼接**后缓慢向下滚动并保留部分重叠画面，完成后点击**完成**继续标注或保存 |
| **区域录制（MP4 / GIF）** | 支持录制无声 `MP4` 视频与 `GIF` 动图。**仅录制功能需要 FFmpeg**（Windows 可将 `ffmpeg.exe` 放在程序旁，macOS 会查找 Homebrew 的默认安装位置，也可使用系统 `PATH`） |
| **延时截图** | 右键托盘可在 `无延时`、`3 秒`、`5 秒`、`10 秒` 间切换，方便截取一触即逝的悬浮菜单 |
| **内存级最近记录** | 托盘「历史记录容量」可选关闭或保留 1、5、10 张，默认 5 张。最近截图与最近关闭的贴图合计最多使用约 71.5 MiB 的像素数据。超出预算的单张图片会跳过记录。图片只保存在内存中，关闭记录会清除两类图片，清空记录还会重置上次选区 |

---

## 源码构建

在 **Windows x64** 上编译需要 Rust 工具链（`rust-toolchain` 指定 `1.91.0`）、MSVC 生成工具与 Windows SDK。仓库已内置该平台所需的 ONNX Runtime 动态库与 PP-OCRv4 模型，克隆后可直接编译：

```powershell
git clone https://github.com/Argrule/RongPin.git
cd RongPin
cargo build --locked --release
.\target\release\RongPin.exe
```

编译脚本会自动将运行库复制到 `target/release/runtime/win-x64/`。如需生成便携压缩包，可在 **PowerShell 7** 中运行 `./scripts/package-windows.ps1`，产物位于 `target/` 目录下；如需重新生成多尺寸程序图标，可运行 `node assets/icon.cjs`。

<details>
<summary><strong>运行测试、代码检查与贴图演示模式</strong></summary>

```powershell
cargo test --locked --release --workspace
cargo clippy --locked --release --workspace --all-targets -- -D warnings
```

退出后台托盘中的 RongPin 后，可执行以下命令打开内置样图，快速体验贴图与图上取字：

```powershell
cargo run --locked --release --features pin-demo
```

</details>

<details>
<summary><strong>macOS 与 Linux 构建说明（实验性）</strong></summary>

这两个平台的完整桌面应用尚未经过全量实机验证。请在目标系统上先拉取并校验对应架构的 ONNX Runtime，再执行编译：

```bash
python3 scripts/runtime.py
cargo build --locked --release
```

- **运行库版本**：macOS 13+ 使用 ONNX Runtime `1.23.2`（已有旧版运行库的用户请重新执行脚本）；Linux 使用 `1.22.0`。
- **图形与系统依赖**：窗口与矢量绘制分别使用 `tao` 和 `tiny-skia`，macOS 与 Linux 使用 `softbuffer` 显示图像。Linux 需要 GTK 3、AppIndicator 与中文字体。
- **平台特性差异**：自动探测窗口目前仅在 Windows 上实现。Linux 的贴图透明度需要桌面合成器支持，Wayland 下鼠标定位与跨屏截图可能受限。

</details>

<details>
<summary><strong>GitHub Actions 自动构建与版本发布流程</strong></summary>

- 向 `main` 推送代码或提交拉取请求时，GitHub Actions 会构建五个安装包。如果只改动 Markdown、`docs/` 下的文件或 README 的三张插图，则跳过构建。推送 `v*` 标签和手动运行不受此限制。上传前，工作流会运行 `--check-ocr` 测试中英文识别。两个 macOS 版本分别在对应芯片的运行器上编译，并从挂载的 DMG 检查程序和运行库架构、Dock 隐藏状态、状态栏菜单、快捷键设置入口与退出命令。
- 登录 GitHub 后，可在 [Desktop builds](https://github.com/Argrule/RongPin/actions/workflows/windows.yml) 的 **Artifacts** 中下载测试包。**测试包保留 7 天**，已发布的正式版不受影响。
- **发布正式版本**：更新 `Cargo.toml` 和 `Cargo.lock` 中的版本号并合入 `main` 后，在 **Desktop builds → Run workflow** 中选择 `main` 并勾选发布选项，或推送对应的 `vX.Y.Z` 标签。两种发布方式都会优先复用 `main` 上同一提交、同一次成功构建的五个文件。遇到正在进行的构建会先等待，超时会停止发布。如果没有完整有效的产物，工作流会重新构建并测试。发布前会校验下载文件，并随安装包上传 `SHA256SUMS.txt` 到 [Releases](https://github.com/Argrule/RongPin/releases)。

</details>

---

## 反馈与致谢

欢迎通过 [GitHub Issues](https://github.com/Argrule/RongPin/issues) 提交问题或建议。遇到显示或取字问题时，请附上**系统版本、屏幕缩放比例与复现步骤**，上传示例图片前请先遮盖隐私信息。

感谢 [PaddleOCR](https://github.com/PaddlePaddle/PaddleOCR)、[RapidOCR](https://github.com/RapidAI/RapidOCR) 与 [ONNX Runtime](https://github.com/microsoft/onnxruntime)。内置模型来源、`SHA-256` 校验值与开源许可证详见 **[第三方组件说明](licenses/README.md)**。
