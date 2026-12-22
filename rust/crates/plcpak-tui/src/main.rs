mod app;
mod banner;
mod input;

use std::io::IsTerminal;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let interactive = std::io::stdin().is_terminal() && std::io::stdout().is_terminal();
    if args
        .iter()
        .any(|a| a.eq_ignore_ascii_case("-version") || a == "--version")
    {
        banner::print_ansi(&[
            "PLCPak".to_string(),
            plcpak_core::version::tui_display_name(),
            "快速处理 · 去广告 · 压缩".to_string(),
        ]);
        return;
    }
    if !args.is_empty() || !interactive {
        if args.is_empty() {
            banner::print_ansi(&[plcpak_core::version::tui_display_name()]);
            println!(
                "没有交互终端。用法与 plcpak-cli 相同，例如: plcpak-tui -Preview -Path \"D:\\游戏\""
            );
            return;
        }
        let cancel = plcpak_core::cancel::CancelToken::new();
        let handler = cancel.clone();
        let _ = ctrlc::set_handler(move || handler.cancel());
        std::process::exit(plcpak_cli::run(&args, &cancel));
    }
    std::process::exit(app::run());
}
