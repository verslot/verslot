use super::PathStatus;
use crate::storage::mutation::{create_directory, is_link};
use std::fs::{self, OpenOptions};
use std::io::{self, Read, Write};
use std::path::Path;

// A login profile can source .bashrc. Keep repeated sourcing harmless and
// never interpolate a user-supplied path into shell code.
const ENTRY: &str = r#"case ":$PATH:" in *":$HOME/.verslot/shims:"*) ;; *) export PATH="$HOME/.verslot/shims${PATH:+:$PATH}" ;; esac"#;

pub(super) fn configure(
    home: &Path,
    shell: Option<&Path>,
    zdotdir: Option<&Path>,
) -> io::Result<PathStatus> {
    #[cfg(unix)]
    if home.as_os_str().as_encoded_bytes().contains(&b':') {
        return Ok(PathStatus::Manual);
    }
    let files = match shell
        .and_then(Path::file_name)
        .and_then(|name| name.to_str())
    {
        Some("bash") => {
            // Never mask an existing login profile by creating a higher-priority one.
            let mut login = home.join(".bash_profile");
            for name in [".bash_profile", ".bash_login", ".profile"] {
                let path = home.join(name);
                match fs::symlink_metadata(&path) {
                    Ok(_) => {
                        login = path;
                        break;
                    }
                    Err(e) if e.kind() == io::ErrorKind::NotFound => {}
                    Err(e) => return Err(e),
                }
            }
            vec![home.join(".bashrc"), login]
        }
        Some("zsh") => {
            let dir = zdotdir.unwrap_or(home);
            if !dir.is_absolute() {
                return Ok(PathStatus::Manual);
            }
            if let Ok(relative) = dir.strip_prefix(home) {
                let root = fs::canonicalize(home)?;
                let mut parent = root.clone();
                for part in relative.components() {
                    if !matches!(part, std::path::Component::Normal(_)) {
                        return Ok(PathStatus::Manual);
                    }
                    parent.push(part);
                    create_directory(&root, &parent)?;
                }
            } else if fs::canonicalize(dir).as_deref().ok() != Some(dir) {
                // Only create directories under HOME. Don't follow an external link.
                return Ok(PathStatus::Manual);
            }
            vec![dir.join(".zshrc")]
        }
        _ => return Ok(PathStatus::Manual),
    };

    // Check both Bash startup files before editing either one.
    for path in &files {
        let parent = fs::symlink_metadata(path.parent().unwrap())?;
        if is_link(&parent) || !parent.is_dir() {
            return Ok(PathStatus::Manual);
        }
        match fs::symlink_metadata(path) {
            Ok(meta) if is_link(&meta) || !regular(&meta) => return Ok(PathStatus::Manual),
            Ok(_) => {}
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) => return Err(e),
        }
    }
    let mut status = PathStatus::Unchanged;
    for path in files {
        if append_entry(&path)
            .map_err(|e| io::Error::new(e.kind(), format!("{}: {e}", path.display())))?
        {
            status = PathStatus::Updated;
        }
    }
    Ok(status)
}

fn regular(meta: &fs::Metadata) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        if meta.nlink() != 1 {
            return false;
        }
    }
    meta.is_file()
}

fn append_entry(path: &Path) -> io::Result<bool> {
    let mut options = OpenOptions::new();
    options.read(true).append(true).create(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options
            .mode(0o600)
            .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK | libc::O_NOCTTY);
    }
    let mut file = options.open(path)?;
    if !regular(&file.metadata()?) {
        return Err(io::Error::other("unsafe startup file"));
    }
    file.try_lock().map_err(io::Error::from)?;
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes)?;
    if bytes.split(|&b| b == b'\n').any(|line| {
        let line = line.trim_ascii();
        line == ENTRY.as_bytes() || line == br#"export PATH="$HOME/.verslot/shims:$PATH""#
    }) {
        return Ok(false);
    }
    let separator = if bytes.is_empty() || bytes.ends_with(b"\n") {
        ""
    } else {
        "\n"
    };
    file.write_all(format!("{separator}# Verslot\n{ENTRY}\n").as_bytes())?;
    file.sync_all()?;
    Ok(true)
}
