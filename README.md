![RongPin · 截图、贴图，在图上直接选字](assets/banner.svg)

<p align="center">
  <a href="https://github.com/Argrule/RongPin/actions/workflows/windows.yml"><img alt="三平台构建状态" src="https://github.com/Argrule/RongPin/actions/workflows/windows.yml/badge.svg?branch=main"></a>
</p>

<p align="center">
  <a href="https://github.com/Argrule/RongPin/releases/latest">下载最新版</a> ·
  <a href="#快速开始">快速开始</a> ·
  <a href="#快捷键">快捷键</a> ·
  <a href="#贴图取字">贴图取字</a> ·
  <a href="#源码构建">源码构建</a> ·
  <a href="https://github.com/Argrule/RongPin/issues">反馈问题</a>
</p>

**RongPin** 是一款用 Rust 编写的桌面截图工具，常驻系统托盘。把截图贴在屏幕上，既能边看边对照，也能像选网页文字一样拖选图中文字，按 <kbd>Ctrl</kbd> + <kbd>C</kbd> 复制。

识别模型随程序提供，使用 PaddleOCR 和 ONNX Runtime 在本机运行。**截图、贴图和文字识别都可以离线使用。**

## 快速开始

> [!IMPORTANT]
> 目前仅保证 **Windows x64** 上的功能和使用体验。macOS 和 Linux 支持尚不完善，后续会持续改进。

打开 **[下载最新版](https://github.com/Argrule/RongPin/releases/latest)**，在 **Assets** 中按系统选择文件，无需登录。下表以 0.4.0 为例。每个版本附带 `SHA256SUMS.txt`，可用于核对下载文件。

| 系统 | 下载文件 | 安装与启动 |
| --- | --- | --- |
| Windows x64 | `RongPin-0.4.0-windows-x64-setup.exe` | 退出旧版后运行安装程序，安装到当前用户目录，从开始菜单启动 |
| Windows x64 便携版 | `RongPin-0.4.0-windows-x64.zip` | 完整解压，保留 `runtime` 目录，双击 `RongPin.exe` |
| macOS 13+，Intel 和 Apple Silicon | `RongPin-0.4.0-macos-universal.dmg` | 打开磁盘映像，将 RongPin 拖入“应用程序”，启动后按系统提示授予屏幕录制权限 |
| Ubuntu 24.04 x64 | `RongPin-0.4.0-linux-amd64.deb` | 在下载目录运行 `sudo apt install ./RongPin-0.4.0-linux-amd64.deb`，从应用菜单或用 `rongpin` 启动 |

各版本都内置文字检测和识别模型，并附带 ONNX Runtime，无需另装 Python、Windows OCR 或 WebView2。Linux 安装时可能需要联网补齐 GTK、AppIndicator 和中文字体等系统依赖，建议使用支持托盘的 X11 桌面。macOS 应用使用临时签名，未经过 Apple 开发者签名和公证，首次启动可能受到系统限制。

Windows 启动后，在任务栏通知区域找到橙色取景框图标。左键截图，中键贴出剪贴板内容，右键打开菜单和设置。

| 想做什么 | 怎么操作 |
| --- | --- |
| 截一张图发给别人 | 按 **Ctrl + F1**，拖出选区，松开鼠标后直接粘贴到聊天窗口 |
| 把参考图放在旁边 | 按 **F1** 框选，再按 **Ctrl + T** 置顶。拖动空白处移动，滚轮缩放 |
| 临时让贴图让开 | 按 **Shift + F3** 隐藏全部贴图，再按一次原位恢复 |
| 把一段话当便签 | 复制文字后按 **F3**。复制 `#F8713C` 或 `248, 113, 60` 则生成色卡 |
| 从图片里复制一段话 | 在贴图上拖选文字，按 **Ctrl + C**。双击空白处关闭贴图 |
| 一次复制整块文字 | 按 **Ctrl + Alt + O** 框选，识别完成后文字会自动全选，按 **Ctrl + C** 复制 |

## 快捷键

| 全局快捷键 | 功能 |
| --- | --- |
| <kbd>F1</kbd> | 区域截图。拖动框选，或单击选中窗口 |
| <kbd>Ctrl</kbd> + <kbd>F1</kbd> | 框选后自动复制图片 |
| <kbd>F3</kbd> | 贴出图片、纯文本、颜色或文件路径。复制单个 PNG、JPEG、BMP 文件可直接贴图。截图时优先贴出选区 |
| <kbd>Shift</kbd> + <kbd>F3</kbd> | 隐藏或显示全部贴图 |
| <kbd>Ctrl</kbd> + <kbd>Alt</kbd> + <kbd>O</kbd> | 取字贴图，自动选中全部识别结果 |
| <kbd>Ctrl</kbd> + <kbd>Alt</kbd> + <kbd>F</kbd> | 全屏截图并进入标注 |

**修改按键**　右键托盘图标 → **修改快捷键** → 选择功能 → 按下新组合键。按 Esc 取消。菜单显示“冲突”时，可以换一个组合键，或释放被占用的按键，RongPin 会自动重试。

<details>
<summary><strong>截图与标注快捷键</strong></summary>

| 操作 | 按键 |
| --- | --- |
| 取色并复制色值 | 框选前用 WASD 微调光标，Shift 切换 HEX / RGB，C 复制 |
| 复用上次选区 | 截图时按 R |
| 浏览最近截图 | 无标注时按逗号、句号前后切换 |
| 放大 / 缩小选区边界 | Ctrl + 方向键 / Ctrl + Shift + 方向键 |
| 选中全屏 / 框选正方形 | Ctrl + A / 按住 Shift 拖动 |
| 移动选区 | 方向键每次 1 像素，按住 Shift 每次 10 像素 |
| 贴出选区 | Ctrl + T、P 或在选区内单击中键 |
| 贴图并选中所有文字 | O |
| 撤销 / 重做标注 | Ctrl + Z / Ctrl + Y |
| 复制图片 / 保存为 PNG 或 JPEG | Enter 或 Ctrl + C / Ctrl + S |
| 快速保存 PNG | Ctrl + Shift + S，首次使用选择本次运行的目录 |
| 显示或隐藏工具条 / 调节笔粗 | 空格 / 选中标注工具后滚动滚轮 |
| 清除全部标注 | Ctrl + Shift + Z |
| 结束文字输入 / 换行 | Enter / Shift + Enter |
| 取消当前操作 | Esc |

</details>

## 贴图取字

每张贴图都会在后台识别。鼠标移到可选文字上时，指针会变成文本光标。支持跨行拖选、反向选择、按住 Shift 扩选和双击选中文字块。

- **复制文字**　拖选后按 Ctrl + C，按 Ctrl + A 可以全选。
- **复制图片**　未选中文字时按 Ctrl + C。已有选区时，按 Ctrl + Shift + C 仍可复制整张图。
- **移动和关闭**　文字密集时按住 Alt 拖动。按 Esc 或 Ctrl + W 关闭贴图，托盘可恢复最后关闭的一张。双击非文字区域或按 Shift + Esc 则跳过此恢复记录。截图历史和剪贴板单独保留。

识别适合横排中文、英文和数字。竖排、倾斜或低对比度文字可能会出现漏字或选区偏移，复杂表格和公式会按普通文字处理。

## 贴图操作

| 想做什么 | 怎么操作 |
| --- | --- |
| 调整大小和透明度 | 滚轮缩放，Ctrl + 滚轮调整不透明度，中键单击或按 0 还原 |
| 缩成小图 | Shift + 双击，再次操作恢复 |
| 点击贴图后面的窗口 | 右键贴图 → 鼠标穿透。恢复时右键托盘 → **取消所有鼠标穿透** |
| 旋转、翻转、灰度、反色 | 1 / 2 顺时针或逆时针旋转，3 / 4 水平或垂直翻转，5 转灰度，6 反色 |
| 取色 | 按住 Alt 移动鼠标，Shift 切换格式，C 复制 |
| 裁剪或标注 | 右键选择裁剪后拖出区域，Esc 取消。空格打开副本进行标注 |
| 替换或撤销 | Ctrl + V 替换为剪贴板图片，Ctrl + Z 在最近一次变换前后切换 |
| 保存贴图 | Ctrl + S 另存为，Ctrl + Shift + S 快速保存 |
| 切换置顶 / 找回屏幕外的贴图 | 右键贴图切换置顶。更换显示器后可由托盘找回移出屏幕的贴图 |

## 更多功能

- **标注与编辑**　框选后可添加矩形、椭圆、箭头、画笔、文字和马赛克。点击工具条的「…」展开直线、荧光笔、模糊、自动编号及橡皮擦。点击调色板右侧的吸管可从图中取色。也可先复制 HEX 或 RGB 色值，选好工具后按 Ctrl + V 设置颜色。托盘菜单也能打开本地图片或剪贴板图片，编辑时按住 Alt 拖动平移，Ctrl + 滚轮缩放，按 0 复位。
- **延时截图**　可设置 3、5 或 10 秒延时，方便截取悬浮菜单。
- **滚动长截图**　框选滚动区域，避开固定顶栏，点击“开始滚动拼接”。缓慢向下滚动，保留部分重叠内容，点击“完成”后继续编辑。
- **区域录制**　支持无声 MP4 和 GIF。仅录制需要 FFmpeg，将 `ffmpeg.exe` 放在程序旁边或加入 `PATH`。
- **最近截图**　托盘菜单可重新打开最近使用的图片。记录仅在本次运行的内存中保留，最多 5 张。大图会提前淘汰较早的记录。清空记录也会清除最近关闭的贴图和上次选区。

## 源码构建

Windows x64 需要 Rust 工具链（项目指定 1.91.0）、MSVC 和 Windows SDK。仓库已包含该平台所需的 ONNX Runtime 动态库与 OCR 模型。

```powershell
git clone https://github.com/Argrule/RongPin.git
cd RongPin
cargo build --locked --release
.\target\release\RongPin.exe
```

构建时会把运行库复制到 `target/release/runtime/win-x64/`。如需便携包，在 PowerShell 7 中运行 `./scripts/package-windows.ps1`，压缩包会生成在 `target/` 下。

### 自动构建与发布

推送到 `main`、推送 `v*` 标签、向 `main` 提交拉取请求或手动触发工作流时，GitHub Actions 会生成上表中的安装包。上传前，工作流会从安装目录、解压目录或挂载的磁盘映像运行 `--check-ocr`，使用内置样图检查中英文识别。macOS 在 Intel 运行器上测试，并校验通用程序和运行库都包含 Apple Silicon 架构。

日常构建的测试包可登录 GitHub 后在 [Desktop builds](https://github.com/Argrule/RongPin/actions/workflows/windows.yml) 的 **Artifacts** 中下载。普通推送和拉取请求不会创建 Release。

发布新版本时，先更新 `Cargo.toml` 和 `Cargo.lock` 中的版本号并合入 `main`。在 **Desktop builds → Run workflow** 中选择 `main`，勾选发布选项，或推送对应的 `vX.Y.Z` 标签。三平台检查全部通过后，工作流会将四个文件和 SHA-256 校验清单发布到 [Releases](https://github.com/Argrule/RongPin/releases)，保留已发布的版本。

<details>
<summary>运行测试</summary>

```powershell
cargo test --locked --release --workspace
cargo clippy --locked --release --workspace --all-targets -- -D warnings
```

退出托盘程序后，可执行 `cargo run --locked --release --features pin-demo` 打开示例图片，体验贴图和取字。

</details>

<details>
<summary>macOS 和 Linux 构建说明（实验性）</summary>

这两个平台的完整桌面应用尚未经过实机验证。请在目标系统上先运行 `python3 scripts/runtime.py` 准备对应架构的 ONNX Runtime，再执行 `cargo build --locked --release`。macOS 13 及以上使用 1.23.2，已有旧运行库的用户请重新执行脚本。Linux 使用 1.22.0。窗口和绘制分别使用 Tao 和 tiny-skia，macOS 与 Linux 使用 softbuffer 显示图像。Linux 需要 GTK 3、AppIndicator 和中文字体。自动探测窗口、贴图透明度和录制时隐藏控制条目前仅在 Windows 上实现。

</details>

## 反馈与致谢

欢迎通过 [GitHub Issues](https://github.com/Argrule/RongPin/issues) 提交问题或建议。遇到显示或取字问题时，请附上系统版本、屏幕缩放比例和复现步骤，示例图片请先遮盖隐私信息。

感谢 [PaddleOCR](https://github.com/PaddlePaddle/PaddleOCR)、[RapidOCR](https://github.com/RapidAI/RapidOCR) 和 [ONNX Runtime](https://github.com/microsoft/onnxruntime)。模型来源、校验值与第三方许可证见[第三方组件说明](licenses/README.md)。
