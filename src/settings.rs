use crate::{
    engine::{self, Kind},
    runtime,
};
use anyhow::{bail, ensure, Context, Result};
use serde::{Deserialize, Serialize};
use std::{
    env, fs,
    io::ErrorKind,
    net::Ipv6Addr,
    path::{Path, PathBuf},
};

#[derive(Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Settings {
    pub cli: Profile,
    pub app: Profile,
    pub ide: Profile,
    pub legacy_login: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub app_legacy_login: bool,
}

#[derive(Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Profile {
    pub executable: Option<PathBuf>,
    pub patch_file: Option<PathBuf>,
    pub proxy: Option<String>,
    pub enabled: bool,
}

impl Profile {
    pub fn active_proxy(&self) -> Option<&str> {
        self.proxy.as_deref().filter(|_| self.enabled)
    }
}

impl Settings {
    pub fn path() -> Result<PathBuf> {
        Ok(runtime::state_dir()?.join("panel.json"))
    }

    pub fn load() -> Result<Self> {
        let path = Self::path()?;
        let bytes = match fs::read(&path) {
            Ok(b) => b,
            Err(e) if e.kind() == ErrorKind::NotFound => return Ok(Self::default()),
            Err(e) => return Err(e.into()),
        };
        // Do not surface serde error text: it can include a URL with credentials.
        let settings: Self = serde_json::from_slice(&bytes)
            .map_err(|_| anyhow::anyhow!("Invalid panel settings in {}", path.display()))?;
        settings.validate()?;
        Ok(settings)
    }

    fn validate(&self) -> Result<()> {
        for kind in [Kind::Cli, Kind::App, Kind::Ide] {
            let profile = self.profile(kind);
            if let Some(url) = &profile.proxy {
                validate_proxy(url, kind)?;
            }
            ensure!(
                !profile.enabled || profile.proxy.is_some(),
                "Missing proxy URL"
            );
            for path in profile.executable.iter().chain(&profile.patch_file) {
                ensure!(path.is_absolute(), "Expected an absolute path");
            }
        }
        Ok(())
    }

    pub fn save(&self, previous: &Self) -> Result<()> {
        self.validate()?;
        let _lock = runtime::lock()?;
        ensure!(
            Self::load()? == *previous,
            "Настройки изменились. Откройте ppagy заново"
        );
        // NamedTempFile creates a private file (0600 on Unix) before replacement.
        engine::atomic_write(&Self::path()?, &serde_json::to_vec_pretty(self)?, None)
    }

    pub fn profile(&self, kind: Kind) -> &Profile {
        match kind {
            Kind::Cli => &self.cli,
            Kind::App => &self.app,
            Kind::Ide => &self.ide,
        }
    }

    pub fn profile_mut(&mut self, kind: Kind) -> &mut Profile {
        match kind {
            Kind::Cli => &mut self.cli,
            Kind::App => &mut self.app,
            Kind::Ide => &mut self.ide,
        }
    }

    pub fn target(&self, kind: Kind, explicit: Option<PathBuf>) -> Result<PathBuf> {
        let profile = self.profile(kind);
        let key = match kind {
            Kind::Cli => "PAGY_AGY",
            Kind::App => "PAGY_APP",
            Kind::Ide => "PAGY_IDE",
        };
        let path = explicit
            .or_else(|| env::var_os(key).map(PathBuf::from))
            .or_else(|| {
                if kind == Kind::Cli {
                    profile.executable.clone()
                } else {
                    profile.patch_file.clone()
                }
            });
        runtime::discover(kind, path, profile.executable.as_deref())
    }

    pub fn launcher(&self, kind: Kind) -> Result<PathBuf> {
        if kind == Kind::Cli {
            return self.target(kind, None);
        }
        if let Some(path) = &self.profile(kind).executable {
            ensure!(path.is_file(), "Not a file: {}", path.display());
            return Ok(path.clone());
        }
        let target = self.target(kind, None)?;
        let root = runtime::process_root(&target, kind);
        #[cfg(target_os = "linux")]
        return crate::discovery::launcher(&root, kind)
            .context("Выберите исполняемый файл в ppagy");

        #[cfg(not(target_os = "linux"))]
        let names: &[&str] = if cfg!(target_os = "macos") {
            if kind == Kind::App {
                &["Contents/MacOS/Antigravity"]
            } else {
                &["Contents/MacOS/Antigravity IDE", "Contents/MacOS/Electron"]
            }
        } else if cfg!(windows) {
            if kind == Kind::App {
                &["Antigravity.exe"]
            } else {
                &["Antigravity IDE.exe", "Antigravity.exe"]
            }
        } else if kind == Kind::App {
            &["antigravity"]
        } else {
            &["bin/antigravity-ide", "antigravity-ide"]
        };
        #[cfg(not(target_os = "linux"))]
        names
            .iter()
            .map(|name| root.join(name))
            .find(|p| p.is_file())
            .context("Выберите исполняемый файл в ppagy")
    }
}

pub fn expand_home(path: &str) -> PathBuf {
    if let Some(home) = dirs::home_dir() {
        if path == "~" {
            return home;
        }
        if let Some(rest) = path.strip_prefix("~/") {
            return home.join(rest);
        }
    }
    Path::new(path).to_owned()
}

pub fn validate_proxy(url: &str, kind: Kind) -> Result<()> {
    const INVALID: &str = "Неверный proxy URL · socks5://host:1080";
    let (scheme, address) = url.split_once("://").context(INVALID)?;
    ensure!(
        matches!(scheme, "socks5" | "socks5h" | "http" | "https")
            && !url.chars().any(|c| c.is_whitespace() || c.is_control()),
        INVALID
    );
    let address = address.strip_suffix('/').unwrap_or(address);
    ensure!(!address.contains(['/', '?', '#', '\\']), INVALID);
    let server = if let Some((auth, server)) = address.rsplit_once('@') {
        ensure!(!auth.is_empty() && !auth.contains('@'), INVALID);
        if kind != Kind::Cli {
            crate::relay::credentials(auth)?;
        }
        server
    } else {
        address
    };
    let (host, port) =
        if let Some((h, p)) = server.rsplit_once(':').filter(|_| !server.ends_with(']')) {
            (h, Some(p))
        } else {
            (server, None)
        };
    if let Some(p) = port {
        ensure!(
            p.bytes().all(|c| c.is_ascii_digit()) && p.parse::<u16>().is_ok_and(|n| n > 0),
            INVALID
        );
    } else if scheme.starts_with("socks") {
        bail!(INVALID);
    }
    if let Some(ip) = host.strip_prefix('[').and_then(|s| s.strip_suffix(']')) {
        ensure!(ip.parse::<Ipv6Addr>().is_ok(), INVALID);
    } else {
        ensure!(
            host.len() <= 253
                && host
                    .trim_end_matches('.')
                    .split('.')
                    .all(|part| !part.is_empty()
                        && part.len() <= 63
                        && !part.starts_with('-')
                        && !part.ends_with('-')
                        && part
                            .bytes()
                            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')),
            INVALID
        );
    }
    Ok(())
}

pub fn masked(url: &str) -> String {
    if let Some((_, host)) = url.rsplit_once('@') {
        format!(
            "{}://••••@{host}",
            url.split_once("://").map_or("", |v| v.0)
        )
    } else {
        url.to_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn proxy_validation_and_redaction() {
        for url in [
            "http://localhost",
            "https://[::1]:3130",
            "socks5h://127.0.0.1:8080/",
            "socks5://host:80",
        ] {
            validate_proxy(url, Kind::App).unwrap();
        }
        let auth = "socks5://hello:secret@host:1080";
        validate_proxy(auth, Kind::Cli).unwrap();
        assert_eq!(masked(auth), "socks5://••••@host:1080");
        for kind in [Kind::App, Kind::Ide] {
            validate_proxy(auth, kind).unwrap();
            for invalid in [
                "http://secret@host",
                "socks5://:secret@host:1080",
                "https://u:secret%xx@host",
                "socks5://secret:@host:80",
            ] {
                assert!(!validate_proxy(invalid, kind)
                    .unwrap_err()
                    .to_string()
                    .contains("secret"));
            }
        }
        for url in [
            "ftp://host",
            "http://",
            "http://:8080",
            "https://host:0",
            "http://a:65536",
            "http://host/test",
            "socks5://ip",
            "https://a,b",
            "https://a\nb",
            "http://u:p@a@b",
            "socks5://::1:10",
        ] {
            assert!(validate_proxy(url, Kind::Cli).is_err(), "{url}");
        }
    }
}
