fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let cancel = plcpak_core::cancel::CancelToken::new();
    let handler = cancel.clone();
    let _ = ctrlc::set_handler(move || handler.cancel());
    std::process::exit(plcpak_cli::run(&args, &cancel));
}
