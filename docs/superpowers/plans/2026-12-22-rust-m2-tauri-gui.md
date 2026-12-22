# PLCPak Rust 里程碑 2：Tauri 图形界面 实施计划

> **For agentic workers:** 按任务顺序实现。步骤用 `- [ ]` 跟踪。

**Goal:** 做出类似 WinUI 的 Windows 桌面程序：左侧导航、快速处理、设置。任务、发布、统计先留在导航里，页面写明下一阶段再做。

**Architecture:** `rust/app/src-tauri` 是 Tauri 2 宿主，只转发命令和进度事件。界面是 `rust/app/ui` 的静态页面。业务仍走 `plcpak-core` 的 `Engine`。

**Tech Stack:** Tauri 2、系统 WebView2、现有 `plcpak-core`。

设计：里程碑 2 是「Tauri 应用：快速处理页、设置页、主题与语言」。完整五页功能在里程碑 3–5。

## 范围

- 窗口标题 `PLCPak`，左侧五项：快速处理、任务、发布、统计、设置。
- 快速处理：添加文件夹、扫描、列出哈希匹配和仅名字匹配。哈希匹配默认勾选，仅名字匹配默认不勾选。确认后只删勾选项，再按预设和格式压缩。进度显示百分比、MB/s、剩余时间。可取消。
- 设置：读写 `compress-config.json` 的分卷、阈值、超时、线程、哈希上限、回收站、预设。
- 主题跟随系统，可选手动浅色/深色。中文界面。
- 不改 `winui/`。不在这一步做任务、发布、统计、Telegram。

## 任务

1. `Engine::run` 增加可选的勾选清单 `selected_rels`。`None` 时保持现在的删除规则。补一条测试。
2. 建立 Tauri 工程并接入工作区。
3. 命令：应用信息、扫描、开始处理、取消、读/写设置、打开输出目录。
4. 界面：导航、快速处理、设置、主题。
5. `cargo test --workspace`，编译并启动窗口做一次冒烟。
