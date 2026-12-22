const VALUE_OPTIONS: &[&str] = &[
    "-format",
    "--format",
    "-volumesizemb",
    "--volume-size",
    "-adconfirmthreshold",
    "--ad-confirm-threshold",
    "-adscantimeoutsec",
    "--ad-scan-timeout",
    "-compressthreads",
    "--compress-threads",
    "-userecyclebin",
    "--use-recycle-bin",
    "-previewbeforeclean",
    "--preview-before-clean",
    "-skipstorecompress",
    "--skip-store-compress",
    "-tempdir",
    "--temp-dir",
    "-preset",
    "--preset",
];

const FLAGS: &[&str] = &[
    "-preview",
    "--preview",
    "-clean",
    "--clean",
    "-compress",
    "--compress",
    "-force",
    "--force",
    "-json",
    "--json",
    "-nogui",
    "--no-gui",
    "-help",
    "-h",
    "--help",
    "-version",
    "--version",
    "-showconfig",
    "--show-config",
    "-setconfig",
    "--set-config",
    "-includenameonly",
    "--include-name-only",
    "-addsample",
    "--add-sample",
    "-syncmanifest",
    "--sync-manifest",
    "-listsamples",
    "--list-samples",
];

fn eq(a: &str, b: &str) -> bool {
    a.to_lowercase() == b.to_lowercase()
}

pub fn has_flag(args: &[String], names: &[&str]) -> bool {
    args.iter().any(|a| names.iter().any(|n| eq(a, n)))
}

pub fn get_option(args: &[String], names: &[&str]) -> Option<String> {
    args.windows(2)
        .find(|pair| names.iter().any(|n| eq(&pair[0], n)))
        .map(|pair| pair[1].clone())
}

pub fn is_job_command(args: &[String]) -> bool {
    args.iter().any(|a| {
        let lower = a.to_lowercase();
        lower.starts_with("-job") || lower.starts_with("--job")
    })
}

fn looks_like_negative_number(arg: &str) -> bool {
    let mut chars = arg.chars();
    chars.next() == Some('-') && chars.next().is_some_and(|c| c.is_ascii_digit())
}

fn is_option_token(arg: &str) -> bool {
    !looks_like_negative_number(arg) && arg.starts_with('-') && arg.len() > 1
}

pub fn collect_paths(args: &[String]) -> Result<Vec<String>, String> {
    let mut paths = Vec::new();
    let mut i = 0;
    while i < args.len() {
        let arg = &args[i];
        let lower = arg.to_lowercase();
        if lower == "-path" || lower == "--path" {
            let mut any = false;
            while i + 1 < args.len() && !is_option_token(&args[i + 1]) {
                i += 1;
                paths.push(args[i].clone());
                any = true;
            }
            if !any {
                return Err("错误: -Path 需要至少一个路径".into());
            }
        } else if VALUE_OPTIONS.contains(&lower.as_str()) {
            if i + 1 >= args.len() || is_option_token(&args[i + 1]) {
                return Err(format!("错误: {arg} 需要参数"));
            }
            i += 1;
        } else if is_option_token(arg) {
            if !FLAGS.contains(&lower.as_str()) {
                return Err(format!("错误: 未知参数 {arg}"));
            }
        } else {
            paths.push(arg.clone());
        }
        i += 1;
    }
    Ok(paths)
}

pub fn parse_bool(value: &str) -> Option<bool> {
    match value.trim().to_lowercase().as_str() {
        "true" | "1" | "yes" | "y" | "是" => Some(true),
        "false" | "0" | "no" | "n" | "否" => Some(false),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(items: &[&str]) -> Vec<String> {
        items.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn flags_are_case_insensitive() {
        assert!(has_flag(&v(&["-preview"]), &["-Preview", "--preview"]));
        assert_eq!(
            get_option(&v(&["-FORMAT", "tar.zst"]), &["-Format"]),
            Some("tar.zst".into())
        );
        assert_eq!(get_option(&v(&["-Format"]), &["-Format"]), None);
    }

    #[test]
    fn collects_bare_and_path_option_values() {
        let args = v(&[
            "D:\\a b", "-Path", "D:\\c", "D:\\d", "-Format", "7z", "-Force", "D:\\e",
        ]);
        assert_eq!(
            collect_paths(&args).unwrap(),
            v(&["D:\\a b", "D:\\c", "D:\\d", "D:\\e"])
        );
    }

    #[test]
    fn reports_unknown_and_missing_values() {
        assert_eq!(
            collect_paths(&v(&["-Bogus"])).unwrap_err(),
            "错误: 未知参数 -Bogus"
        );
        assert_eq!(
            collect_paths(&v(&["-Format"])).unwrap_err(),
            "错误: -Format 需要参数"
        );
        assert_eq!(
            collect_paths(&v(&["-Path"])).unwrap_err(),
            "错误: -Path 需要至少一个路径"
        );
    }

    #[test]
    fn negative_numbers_are_values() {
        assert_eq!(
            collect_paths(&v(&["-CompressThreads", "-1"])).unwrap(),
            Vec::<String>::new()
        );
    }

    #[test]
    fn job_commands_detected() {
        assert!(is_job_command(&v(&["-JobList"])));
        assert!(is_job_command(&v(&["--job-run"])));
        assert!(!is_job_command(&v(&["D:\\jobs"])));
    }

    #[test]
    fn bool_words() {
        assert_eq!(parse_bool("是"), Some(true));
        assert_eq!(parse_bool("No"), Some(false));
        assert_eq!(parse_bool("maybe"), None);
    }
}
