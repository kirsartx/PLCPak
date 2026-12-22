# PLCPak Rust

里程碑 1：快速处理（去广告 + 压缩）的命令行与终端界面。设计见 `docs/superpowers/specs/2026-12-22-rust-rewrite-design.md`。

## 构建与测试

```powershell
cd rust
cargo test --workspace
cargo build --release
```

产物在 `rust\target\release\`：`plcpak-cli.exe`、`plcpak-tui.exe`。

## 用法

```powershell
.\target\release\plcpak-cli.exe "D:\游戏"                     # 去广告并压缩为 7z（预设读配置，默认均衡）
.\target\release\plcpak-cli.exe -Preview "D:\游戏"            # 只预览
.\target\release\plcpak-cli.exe -Format tar.zst -Preset fastest "D:\游戏"
.\target\release\plcpak-tui.exe                               # 交互界面
```

数据目录按 v1.0.75 规则查找（开发时为仓库 `dev\`），也可用环境变量 `PLCPAK_DATA_DIR` 指定。只按名字匹配的文件默认不删，加 `-IncludeNameOnly` 才删。

## 基准

```powershell
powershell -ExecutionPolicy Bypass -File rust\bench\run-bench.ps1
```

结果写入 `docs\superpowers\bench\m1-results.md`。
