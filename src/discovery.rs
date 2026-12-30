//! Linux installations can split the command and its resources across
//! ~/.local/bin and ~/.local/opt. Prefer a single installation root.
use crate::engine::Kind;
use std::{
    env, fs,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
};

fn command_names(kind: Kind) -> &'static [&'static str] {
    match kind {
        Kind::Cli => &["agy"],
        Kind::App => &["antigravity-app", "antigravity"],
        Kind::Ide => &["antigravity-ide"],
    }
}

fn target_in(root: &Path, kind: Kind) -> Option<PathBuf> {
    let path = root.join(match kind {
        Kind::App => "resources/bin/language_server",
        Kind::Ide => "resources/app/out/main.js",
        Kind::Cli => return None,
    });
    path.is_file().then_some(path)
}

fn executable(path: &Path) -> bool {
    fs::metadata(path).is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
}

fn beside_launcher(path: &Path, kind: Kind) -> Option<PathBuf> {
    let real = path.canonicalize().ok()?;
    let dir = real.parent()?;
    target_in(dir, kind).or_else(|| {
        if dir.ends_with("bin") {
            target_in(dir.parent()?, kind)
        } else {
            None
        }
    })
}

fn in_bin(dir: PathBuf, kind: Kind) -> impl Iterator<Item = PathBuf> {
    command_names(kind)
        .iter()
        .map(move |name| dir.join(name))
        .filter(|path| executable(path))
}

fn commands(kind: Kind) -> impl Iterator<Item = PathBuf> {
    env::var_os("PATH")
        .into_iter()
        .flat_map(|paths| env::split_paths(&paths).collect::<Vec<_>>())
        .filter(|dir| dir.is_absolute())
        .flat_map(move |dir| in_bin(dir, kind))
}

pub(crate) fn target(home: &Path, kind: Kind, preferred: Option<&Path>) -> Option<PathBuf> {
    let mut local_bin = in_bin(home.join(".local/bin"), kind);
    let names: &[&str] = match kind {
        Kind::App => &["Antigravity", "antigravity"],
        Kind::Ide => &["Antigravity IDE", "antigravity-ide", "Antigravity-IDE"],
        Kind::Cli => return local_bin.next(),
    };
    if let Some(target) = preferred.and_then(|path| beside_launcher(path, kind)) {
        return Some(target);
    }

    // Keep an orphan target available for inspection, but prefer a complete
    // installation when another copy is present. Never rank by patch status.
    let mut fallback = None;
    let mut in_dir = |base: &Path| {
        for name in names {
            let root = base.join(name);
            if let Some(path) = target_in(&root, kind) {
                if launcher(&root, kind).is_some() {
                    return Some(path);
                }
                fallback.get_or_insert(path);
            }
        }
        None
    };
    if let Some(target) = in_dir(&home.join(".local/share/antigravity-patched")) {
        return Some(target);
    }
    for bin in local_bin {
        if let Some(target) = beside_launcher(&bin, kind) {
            return Some(target);
        }
    }
    for base in [
        ".local/opt",
        ".local/share",
        ".local/lib",
        "Applications",
        "opt",
    ] {
        if let Some(target) = in_dir(&home.join(base)) {
            return Some(target);
        }
    }
    if let Some(target) = dirs::data_local_dir().as_deref().and_then(&mut in_dir) {
        return Some(target);
    }
    if let Some(target) = commands(kind).find_map(|path| beside_launcher(&path, kind)) {
        return Some(target);
    }
    [
        "/opt",
        "/usr/share",
        "/usr/lib",
        "/usr/local/opt",
        "/usr/local/share",
        "/usr/local/lib",
    ]
    .iter()
    .find_map(|base| in_dir(Path::new(base)))
    .or(fallback)
}

pub(crate) fn launcher(root: &Path, kind: Kind) -> Option<PathBuf> {
    let names: &[&str] = match kind {
        Kind::App => &[
            "antigravity-app",
            "antigravity",
            "Antigravity",
            "bin/antigravity-app",
            "bin/antigravity",
        ],
        Kind::Ide => &["bin/antigravity-ide", "antigravity-ide", "Antigravity IDE"],
        Kind::Cli => return None,
    };
    if let Some(path) = names
        .iter()
        .map(|name| root.join(name))
        .find(|path| executable(path))
    {
        return Some(path);
    }

    // Follow symlinked commands even when the real binary has a versioned name.
    let target = target_in(root, kind)?.canonicalize().ok()?;
    let local = dirs::home_dir()
        .into_iter()
        .flat_map(|home| in_bin(home.join(".local/bin"), kind));
    for path in local.chain(commands(kind)) {
        if beside_launcher(&path, kind)
            .and_then(|p| p.canonicalize().ok())
            .as_ref()
            == Some(&target)
        {
            return Some(path);
        }
    }

    // A standalone launcher is only paired with resources in its own prefix.
    let base = root.parent()?;
    let prefix = match base.to_str()? {
        "/opt" => Path::new("/usr/local"),
        _ if base.ends_with("opt") || base.ends_with("share") || base.ends_with("lib") => {
            base.parent()?
        }
        _ => return None,
    };
    in_bin(prefix.join("bin"), kind).find(|path| beside_launcher(path, kind).is_none())
}
