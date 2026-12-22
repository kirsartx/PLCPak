use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone)]
pub struct AppPaths {
    pub app_root: PathBuf,
    pub package_root: PathBuf,
    pub data_root: PathBuf,
    pub logs_root: PathBuf,
    pub scripts_root: PathBuf,
    considered: Vec<PathBuf>,
}

impl AppPaths {
    pub fn new(app_root: &Path, probe_ancestors: bool) -> Self {
        let app_root = full(app_root);
        let package_root = resolve_package_root(&app_root);
        let mut considered = Vec::new();
        let data_root =
            resolve_data_root(&app_root, &package_root, probe_ancestors, &mut considered);
        Self {
            logs_root: resolve_directory(&package_root, "logs"),
            scripts_root: resolve_directory(&package_root, "scripts"),
            app_root,
            package_root,
            data_root,
            considered,
        }
    }

    pub fn with_data_root(app_root: &Path, data_root: &Path) -> Self {
        let app_root = full(app_root);
        let package_root = resolve_package_root(&app_root);
        let data_root = full(data_root);
        let _ = fs::create_dir_all(&data_root);
        Self {
            logs_root: resolve_directory(&package_root, "logs"),
            scripts_root: resolve_directory(&package_root, "scripts"),
            considered: vec![data_root.clone()],
            app_root,
            package_root,
            data_root,
        }
    }

    pub fn for_tool_executable() -> Self {
        let exe_dir = std::env::current_exe()
            .ok()
            .and_then(|p| p.parent().map(Path::to_path_buf))
            .unwrap_or_else(|| PathBuf::from("."));
        match std::env::var_os("PLCPAK_DATA_DIR") {
            Some(dir) if !dir.is_empty() => Self::with_data_root(&exe_dir, Path::new(&dir)),
            _ => Self::new(&exe_dir, true),
        }
    }

    pub fn config_path(&self) -> PathBuf {
        self.data_root.join("compress-config.json")
    }

    pub fn db_path(&self) -> PathBuf {
        self.data_root.join("plcpak.db")
    }

    pub fn seven_zip_path(&self) -> PathBuf {
        self.data_root.join("7-Zip-Zstandard").join("7z.exe")
    }

    pub fn ad_samples_dir(&self) -> PathBuf {
        let current = self.data_root.join("AD-Samples");
        if current.is_dir() {
            return current;
        }
        let legacy = self.data_root.join("AD-simple");
        if legacy.is_dir() { legacy } else { current }
    }

    pub fn seven_zip_search_paths(&self) -> Vec<PathBuf> {
        let mut list = Vec::new();
        push_unique(&mut list, self.seven_zip_path());
        for root in &self.considered {
            push_unique(&mut list, root.join("7-Zip-Zstandard").join("7z.exe"));
        }
        push_unique(&mut list, PathBuf::from(r"C:\Program Files\7-Zip\7z.exe"));
        push_unique(
            &mut list,
            PathBuf::from(r"C:\Program Files (x86)\7-Zip\7z.exe"),
        );
        if let Some(pf) = std::env::var_os("ProgramFiles") {
            push_unique(&mut list, PathBuf::from(pf).join("7-Zip").join("7z.exe"));
        }
        list
    }
}

fn full(path: &Path) -> PathBuf {
    let absolute = std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf());
    normalize(&absolute)
}

fn normalize(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for component in path.components() {
        match component {
            std::path::Component::CurDir => {}
            std::path::Component::ParentDir => {
                out.pop();
            }
            other => out.push(other.as_os_str()),
        }
    }
    out
}

fn same(a: &Path, b: &Path) -> bool {
    a.to_string_lossy().to_lowercase() == b.to_string_lossy().to_lowercase()
}

fn push_unique(list: &mut Vec<PathBuf>, path: PathBuf) {
    let path = full(&path);
    if !list.iter().any(|p| same(p, &path)) {
        list.push(path);
    }
}

fn resolve_package_root(app_root: &Path) -> PathBuf {
    let is_app = app_root
        .file_name()
        .is_some_and(|n| n.to_string_lossy().eq_ignore_ascii_case("app"));
    if is_app {
        full(&app_root.join(".."))
    } else {
        app_root.to_path_buf()
    }
}

fn resolve_directory(package_root: &Path, name: &str) -> PathBuf {
    for candidate in [package_root.join(name), package_root.join("..").join(name)] {
        let candidate = full(&candidate);
        if candidate.is_dir() {
            return candidate;
        }
    }
    full(&package_root.join(name))
}

fn data_root_candidates(
    app_root: &Path,
    package_root: &Path,
    probe_ancestors: bool,
) -> Vec<PathBuf> {
    let mut list = vec![
        package_root.join("..").join("data"),
        package_root.join("data"),
        package_root.join("..").join("PLCPak.WinUI").join("data"),
        app_root.join("..").join("..").join("data"),
        app_root
            .join("..")
            .join("..")
            .join("PLCPak.WinUI")
            .join("data"),
        app_root.join("data"),
        app_root.join("..").join("data"),
        app_root.to_path_buf(),
    ];
    if probe_ancestors {
        let mut current = Some(app_root.to_path_buf());
        for _ in 0..16 {
            let Some(dir) = current else { break };
            // 到盘符根就停，不把 F:\dev 当成数据根。
            let Some(parent) = dir.parent().map(Path::to_path_buf) else {
                break;
            };
            list.push(dir.join("dev"));
            list.push(dir.join("data"));
            current = Some(parent);
        }
    }
    list
}

fn has_layout(path: &Path) -> bool {
    path.is_dir()
        && (path.join("compress-config.json").is_file()
            || path.join("AD-Samples").is_dir()
            || path.join("7-Zip-Zstandard").is_dir())
}

fn has_strong_layout(path: &Path) -> bool {
    if !path.is_dir() {
        return false;
    }
    if path.join("compress-config.json").is_file()
        || path.join("7-Zip-Zstandard").join("7z.exe").is_file()
    {
        return true;
    }
    fs::read_dir(path.join("AD-Samples"))
        .map(|mut entries| entries.any(|e| e.is_ok_and(|e| e.path().is_file())))
        .unwrap_or(false)
}

fn resolve_data_root(
    app_root: &Path,
    package_root: &Path,
    probe_ancestors: bool,
    considered: &mut Vec<PathBuf>,
) -> PathBuf {
    let mut weak = None;
    for candidate in data_root_candidates(app_root, package_root, probe_ancestors) {
        let candidate = full(&candidate);
        if !considered.iter().any(|p| same(p, &candidate)) {
            considered.push(candidate.clone());
        }
        if !probe_ancestors {
            if has_layout(&candidate) {
                return candidate;
            }
            continue;
        }
        // 构建输出里常有一个空的 AD-Samples，只是占位，不能挡住仓库里的 dev/。
        if has_strong_layout(&candidate) {
            return candidate;
        }
        if weak.is_none() && has_layout(&candidate) {
            weak = Some(candidate);
        }
    }
    if let Some(weak) = weak {
        return weak;
    }
    let preferred = full(&package_root.join("data"));
    let _ = fs::create_dir_all(&preferred);
    if !considered.iter().any(|p| same(p, &preferred)) {
        considered.push(preferred.clone());
    }
    preferred
}

#[cfg(test)]
mod tests {
    use super::*;

    fn touch(path: &Path) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, b"{}").unwrap();
    }

    #[test]
    fn published_layout_uses_sibling_data() {
        let root = tempfile::tempdir().unwrap();
        let app = root.path().join("PLCPak.Cli").join("app");
        fs::create_dir_all(&app).unwrap();
        touch(&root.path().join("data").join("compress-config.json"));
        let paths = AppPaths::new(&app, true);
        assert_eq!(paths.package_root, root.path().join("PLCPak.Cli"));
        assert_eq!(paths.data_root, root.path().join("data"));
    }

    #[test]
    fn build_output_finds_repo_dev_over_empty_samples_dir() {
        let root = tempfile::tempdir().unwrap();
        let release = root
            .path()
            .join("repo")
            .join("rust")
            .join("target")
            .join("release");
        fs::create_dir_all(release.join("data").join("AD-Samples")).unwrap();
        touch(
            &root
                .path()
                .join("repo")
                .join("dev")
                .join("compress-config.json"),
        );
        let paths = AppPaths::new(&release, true);
        assert_eq!(paths.data_root, root.path().join("repo").join("dev"));
    }

    #[test]
    fn without_probe_weak_layout_wins() {
        let root = tempfile::tempdir().unwrap();
        let release = root
            .path()
            .join("repo")
            .join("rust")
            .join("target")
            .join("release");
        fs::create_dir_all(release.join("data").join("AD-Samples")).unwrap();
        touch(
            &root
                .path()
                .join("repo")
                .join("dev")
                .join("compress-config.json"),
        );
        let paths = AppPaths::new(&release, false);
        assert_eq!(paths.data_root, release.join("data"));
    }

    #[test]
    fn no_layout_creates_package_data() {
        let root = tempfile::tempdir().unwrap();
        let app = root.path().join("bare");
        fs::create_dir_all(&app).unwrap();
        let paths = AppPaths::new(&app, false);
        assert_eq!(paths.data_root, app.join("data"));
        assert!(paths.data_root.is_dir());
    }

    #[test]
    fn explicit_data_root_is_used_and_searched_first() {
        let root = tempfile::tempdir().unwrap();
        let data = root.path().join("mydata");
        let paths = AppPaths::with_data_root(root.path(), &data);
        assert_eq!(paths.data_root, data);
        let search = paths.seven_zip_search_paths();
        assert_eq!(search[0], data.join("7-Zip-Zstandard").join("7z.exe"));
        let lowered: Vec<String> = search
            .iter()
            .map(|p| p.to_string_lossy().to_lowercase())
            .collect();
        let mut unique = lowered.clone();
        unique.dedup();
        assert_eq!(lowered.len(), unique.len());
        assert!(
            lowered
                .iter()
                .any(|p| p.ends_with("program files\\7-zip\\7z.exe"))
        );
    }

    #[test]
    fn ad_samples_dir_prefers_new_name_then_legacy() {
        let root = tempfile::tempdir().unwrap();
        let data = root.path().join("data");
        fs::create_dir_all(data.join("AD-simple")).unwrap();
        let paths = AppPaths::with_data_root(root.path(), &data);
        assert_eq!(paths.ad_samples_dir(), data.join("AD-simple"));
        fs::create_dir_all(data.join("AD-Samples")).unwrap();
        assert_eq!(paths.ad_samples_dir(), data.join("AD-Samples"));
    }
}
