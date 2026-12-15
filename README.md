# ZSplit 0.2.3

Rust 2024 + CPUI 0.3.0。官方源码 https://github.com/DEEIX-AI/cpui ，参考 docs/guide.md 和 crates/cpui/src/file_dialog.rs。实际版本以 Cargo.lock 为准。

## 构建

Linux x86-64 使用 Rust 1.100.1。Windows 11 安装 Visual Studio C++ 桌面开发工具、Windows SDK 和稳定版 MSVC Rust 后，在项目根目录运行

    cargo test --locked --release
    cargo build --locked --release

输出 target/release/zsplit.exe 或 target/release/zsplit。首次需要 Cargo 下载依赖。Windows 隐藏控制台，文件弹窗及拖放交给 CPUI 的平台后端。Linux 需要 X11 或 Wayland、中文字体，文件选择需要桌面 portal、zenity 或 kdialog。可从终端传入一个文件路径。

## 使用

选择或拖入一个静态日志，默认 256 MiB，可编辑右侧正整数。输出父目录必须存在。自动创建同名去扩展名加 _split 的目录，已存在时拒绝覆盖。请预留至少一个源文件大小的可用空间。源文件不变，按编号依次拼接分片可还原字节。若超过 999999 份请按数字排序。

向前在目标内找最后一个 LF，超长单行完整保留。向后在目标处或之后结束当前行。支持 LF、CRLF 以及带 BOM 的 UTF-16 LE/BE，BOM 只留在第一片。严格模式按字节切割。仅 CR 的日志在保护模式下视为一行。空文件拒绝处理。使用 Unicode 路径。

进度按已写入字节数计算，速度为平均速度，扫描超长行时可能暂时不变。取消或出错尝试删除本次分片，强制结束进程可能留下文件。运行中关闭窗口会先取消，清理后再次关闭。请勿在运行中修改源文件或输出。未对每次任务自动重读校验。

## 测试

常规测试包括无窗口 CPUI 点击流程、边界、取消和冲突。完整测试另需约 13 GiB 空间，Linux 可运行

    mkdir -p target
    TMPDIR="$PWD/target" cargo test --locked --release -- --include-ignored --nocapture

Windows 可将 TEMP 和 TMP 指向有足够空间的目录。6 GiB 用例会实际写入源文件和分片并按顺序逐字节比较，成功后清理。未验证真实桌面弹窗、拖放及 Windows 构建。

## 0.2.0

B 款斜切 Z 的矢量原稿、多尺寸 ICO 和窗口图标均在 assets 内。Windows 原生构建使用 winresource 和 Windows SDK 写入 EXE 图标。右下角 GWF 为 36 px 斜体，蓝紫色 9% 不透明度。
完成后自动打开输出目录默认关闭，仅本次运行记忆。成功后可以再次打开分片所在目录。Windows 使用 explorer.exe，Linux 使用 xdg-open，macOS 使用 open。仅检测文件管理器进程能否启动。未实测系统文件管理器和真实桌面水印效果。

## 0.2.1

Windows 首次绘制时，将窗口移到鼠标所在显示器的工作区中央，保留默认尺寸。工作区不足时优先保持左上角可见。定位失败则保留系统位置。不会保存窗口状态，不创建配置文件或写入注册表。其他平台沿用系统默认放置方式。

## 0.2.2

固定 618 × 540 逻辑像素客户区，左右各留 24。保留系统标题栏，移除表单内标题。拆分时锁定选项，按钮原位切换为取消。

## 0.2.3

客户区宽度按表单和边距确定。首次布局用 540 作为预估高度，下一帧根据操作按钮底边加 24 逻辑像素确定最终高度，此后固定。Windows 在尺寸调整后重新居中，限制最大化样式及系统最大化命令，保留最小化与还原。GWF 在表单之后绘制，保留原色和透明度。无窗口测试覆盖内容高度和水印重叠处的点击。Windows 多屏、最大化按钮、双击标题栏与最小化还原仍需实机验证。
