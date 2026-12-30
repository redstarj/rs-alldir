# R.S AllDir

[English](README.md) | [한국어](README.ko.md) | [日本語](README.ja.md) | **中文**

用 Rust 和 [GPUI](https://www.gpui.rs/) 编写的快速 Windows 文件资源管理器。
文件管理器、图片查看器、即时搜索和 PDF 查看器，合而为一。

> ⭐ 如果觉得好用，欢迎[给本仓库点 Star](https://github.com/redstarj/rs-alldir)，让更多人发现它。

📱 **也有 Android 版：**[下载 Android 版](https://github.com/redstarj/rs-alldir-android-releases/releases/latest)。

![R.S AllDir 演示](docs/demo.gif)

![R.S AllDir 截图](docs/screenshot.png)

## 功能

- **1–4 个面板**，带标签页、地址栏、收藏夹和最近文件夹
- **文件列表**：名称 / 日期 / 类型 / 大小列、排序、列表与网格（缩略图）视图、
  扩展名配色、可选的文件夹大小列
- **预览**：图片、文本、PDF（使用 Windows 内置的 Windows.Data.Pdf，无需额外 DLL）、
  Word / Excel / PowerPoint / 韩文（hwp、hwpx）文档的表格与标题、双文件对比预览
- **即时搜索**：全盘文件名索引（通过 NTFS 变更日志保持最新；
  可选的快速 NTFS 索引直接读取文件表）。
  语法：`a | b`（或）、`!词`（排除）、`(a|b) c`（分组）、`ext:jpg;png`、
  `size:>10mb`、`date:today`、通配符 `*` 和 `?`
- **文档内容搜索**（可选）：搜索文档和文本文件内部，并显示匹配片段。
  默认关闭，日常搜索不会变慢
- **压缩文件**（zip、cbz、7z、cb7）：像文件夹一样浏览和解压（支持密码）；
  编辑 zip/cbz 内部（添加、删除、重命名、新建文件夹）
- **文件操作**：使用 Windows 进度窗口复制 / 移动 / 删除、
  删除到回收站（Shift+Delete 永久删除）、撤销、批量重命名、拖放、
  重复文件查找（SHA-256）、双文件夹比较
- **网络（UNC）**：在地址栏输入 `\\服务器\共享`，用 `\\服务器` 列出共享，
  映射网络驱动器
- **工作区**：保存和恢复面板/标签布局；面板同步导航
- **内置文本编辑器**（F4）：Python、Rust、Markdown 语法高亮；
  保留 UTF-8 / UTF-16 LE / CP949 编码和换行符
- **右键菜单**：自有命令在上，Windows 外壳菜单在下；可隐藏或重排菜单项
- **托盘常驻**，带全局搜索热键（默认 Ctrl+Alt+Space），随 Windows 启动
- **界面语言**：English、한국어、日本語、简体中文。深色与浅色主题
- **自动更新**：从 GitHub Releases 检查并安装新版本

## 下载

从 [Releases](https://github.com/redstarj/rs-alldir/releases/latest) 下载最新版本，
解压后运行 `rs-alldir` 文件夹中的 `rs-alldir.exe`（Windows 64 位）。

| 文件 | 设置保存位置 |
|---|---|
| `rs-alldir-<版本>-win-x64.zip`（普通版） | `%LOCALAPPDATA%\rs-alldir` |
| `rs-alldir-<版本>-win-x64-portable.zip`（便携版） | 程序旁边的 `data` 文件夹 |

程序未做代码签名，Windows 可能会提示未知发布者。
此版本仅用 DirectX 11 绘制；需要 OpenGL 的旧电脑请使用
[0.17.1](https://github.com/redstarj/rs-alldir/releases/tag/v0.17.1)。

### Android 版

面向手机的独立应用（Android 8.0 及以上）。请在 [Android 版下载页面](https://github.com/redstarj/rs-alldir-android-releases) 获取 APK。Android 版不公开源代码。

## 快捷键（摘要）

| 按键 | 操作 |
|---|---|
| Enter / Backspace | 打开 / 上级文件夹 |
| Tab | 切换面板 |
| Ctrl+T / Ctrl+W / Ctrl+Tab | 新建标签 / 关闭标签 / 切换标签 |
| Ctrl+C / X / V / A | 复制 / 剪切 / 粘贴 / 全选 |
| F2 / Ctrl+F2 | 重命名 / 批量重命名 |
| F4 | 编辑 |
| F5 | 刷新 (Ctrl+R也可以) |
| Ctrl+F5 / Ctrl+F6 | 复制 / 移动到另一面板 |
| Delete / Shift+Delete | 删除（回收站） / 永久删除 |
| Ctrl+Z | 撤销 |
| Ctrl+Shift+N | 新建文件夹 |
| Ctrl+L / Ctrl+F / Ctrl+Shift+F | 输入路径 / 搜索 / 搜索窗口 |
| Ctrl+, | 设置 |

快捷键可在设置中更改。

## 构建

```powershell
cargo +nightly build --release
```

需要 Rust nightly 和 Visual Studio C++ 构建工具（GPUI 需要 nightly）。

## 版本历史

[CHANGELOG.en.md](CHANGELOG.en.md)（英文）/ [CHANGELOG.md](CHANGELOG.md)（韩文）

## 许可证

[MIT + Commons Clause](LICENSE)。个人和公司均可免费使用、修改和再分发，
但不得出售。由于这一限制，它不是 OSI 定义的“开源”许可证。
第三方组件见 [THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md)。
