pub const VERSION: &str = env!("CARGO_PKG_VERSION");

pub fn cli_display_name() -> String {
    format!("PLCPak CLI v{VERSION}")
}

pub fn tui_display_name() -> String {
    format!("PLCPak TUI v{VERSION}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn display_names_use_package_version() {
        assert_eq!(cli_display_name(), "PLCPak CLI v2.0.0-alpha.2");
        assert_eq!(tui_display_name(), "PLCPak TUI v2.0.0-alpha.2");
    }
}
