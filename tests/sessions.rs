#![cfg(unix)]

use std::{
    fs,
    io::{BufRead, BufReader, Read, Write},
    net::TcpStream,
    os::unix::fs::PermissionsExt,
    path::Path,
    process::{Child, Command, Stdio},
    time::Duration,
};
use tempfile::{tempdir, TempDir};

const PAGY: &str = env!("CARGO_BIN_EXE_pagy");
const PANEL: &str = env!("CARGO_BIN_EXE_ppagy");

fn fixture() -> TempDir {
    let dir = tempdir().unwrap();
    let exe = dir.path().join("agy");
    fs::write(&exe, r#"#!/bin/sh
set -eu
cd "$PAGY_STATE_DIR"
[ "$1" = "--no-server" ] && [ "$AGY_UNIFIED_LOGIN" = false ] && [ "$HTTPS_PROXY" = "http://127.0.0.1:8080" ] || exit 8
shift
echo "$*" >> calls
case "$*" in
  'login --status')
    if [ -f failure ]; then echo "keyring unavailable" >&2; exit 1; fi
    if [ -f account ]; then echo "Signed in as $(cat account) (Google OAuth)."; exit 0; fi
    echo "Error: not signed in; run 'agy login' to sign in" >&2; exit 1 ;;
  'login'|'login --no-browser') cp next account ;;
  'logout') rm account ;;
  'usage --json')
    if [ -f failure ]; then echo secret-proxy >&2; exit 1; fi
    echo '{"status":"SUCCESS","response":"private","command":{"data":{"email":"fake@example.org","groups":[{"name":"Gemini","description":"secret","buckets":[{"window":"5h","remaining_fraction":0.4321,"reset_time":"2027-01-03T22:00:00Z"},{"window":"weekly","remaining_fraction":0}]}]}}}' ;;
  *) exit 9 ;;
esac
"#).unwrap();
    fs::set_permissions(exe, fs::Permissions::from_mode(0o755)).unwrap();
    fs::write(
        dir.path().join("panel.json"),
        r#"{"cli":{"enabled":true,"proxy":"http://127.0.0.1:8080"},"legacy_login":true}"#,
    )
    .unwrap();
    dir
}

fn cli(dir: &Path, bin: &str, args: &[&str]) -> Command {
    let mut cmd = Command::new(bin);
    cmd.args(args)
        .env_clear()
        .env("PATH", "/usr/bin:/bin")
        .env("HOME", dir)
        .env("PAGY_AGY", dir.join("agy"))
        .env("PAGY_STATE_DIR", dir)
        .stdin(Stdio::null());
    cmd
}

fn session(dir: &Path, args: &[&str], ok: bool) -> String {
    let out = cli(dir, PAGY, &["session"]).args(args).output().unwrap();
    assert_eq!(out.status.success(), ok, "{args:?} {out:?}");
    String::from_utf8(out.stdout).unwrap()
}

#[test]
fn profiles_use_native_login_and_verify_identity() {
    let t = fixture();
    let dir = t.path();
    fs::write(dir.join("account"), "one@example.org").unwrap();
    session(dir, &["add", "main"], true);
    session(dir, &["add", "main"], false);
    session(dir, &["add", "../bad"], false);
    session(dir, &["add", "work"], false); // no implicit logout
    session(dir, &["use", "missing", "--yes"], false);
    assert!(!fs::read_to_string(dir.join("calls"))
        .unwrap()
        .contains("logout"));
    fs::write(dir.join("next"), "work@example.org").unwrap();
    session(dir, &["add", "work", "--yes", "--no-browser"], true);
    assert!(session(dir, &["list"], true).contains("● work"));
    assert!(fs::read_to_string(dir.join("calls"))
        .unwrap()
        .contains("login --no-browser"));
    let file = dir.join("sessions.json");
    let stored = fs::read_to_string(&file).unwrap();
    assert!(!stored.contains("example.org"));
    assert_eq!(
        fs::metadata(&file).unwrap().permissions().mode() & 0o777,
        0o600
    );
    session(dir, &["use", "main", "--yes"], false); // wrong account
    assert_eq!(stored, fs::read_to_string(file).unwrap());
    fs::write(dir.join("next"), "ONE@example.org").unwrap();
    session(dir, &["use", "main", "--yes"], true);
    assert!(session(dir, &["status"], true).contains("● main"));
    session(dir, &["remove", "main"], true);
    assert!(dir.join("account").exists());
    session(dir, &["logout"], false);
    session(dir, &["logout", "--yes"], true);
    assert!(!dir.join("account").exists());
    session(dir, &["add", "personal"], true);
    assert!(session(dir, &["list"], true).contains("● personal"));
}

#[test]
fn keyring_errors_do_not_start_login() {
    let t = fixture();
    let dir = t.path();
    fs::write(dir.join("failure"), "").unwrap();
    session(dir, &["add", "work", "--yes"], false);
    assert_eq!(
        fs::read_to_string(dir.join("calls")).unwrap(),
        "login --status\n"
    );
    assert!(!dir.join("sessions.json").exists());
}

#[test]
fn usage_command_filters_account_fields() {
    let t = fixture();
    let out = cli(t.path(), PANEL, &["usage", "--json"]).output().unwrap();
    assert!(out.status.success(), "{out:?}");
    let text = String::from_utf8(out.stdout).unwrap();
    assert!(!text.contains("secret") && !text.contains("private") && !text.contains('@'));
    let val: serde_json::Value = serde_json::from_str(&text).unwrap();
    let buckets = &val["groups"][0]["buckets"];
    assert_eq!(buckets[0]["remaining_percent"], 43.21);
    assert_eq!(buckets[1]["remaining_percent"], 0.0);
    assert!(buckets[1]["reset_time"].is_null());
    let out = cli(t.path(), PANEL, &["usage"]).output().unwrap();
    assert!(String::from_utf8(out.stdout).unwrap().contains("43.21%"));
}

struct Server(Child);
impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

#[test]
fn widget_is_read_only_cached_and_scoped_to_loopback() {
    let t = fixture();
    let dir = t.path();
    let mut server = Server(
        cli(dir, PANEL, &["serve", "--port", "0"])
            .stdout(Stdio::piped())
            .spawn()
            .unwrap(),
    );
    let mut endpoint = String::new();
    BufReader::new(server.0.stdout.take().unwrap())
        .read_line(&mut endpoint)
        .unwrap();
    assert!(endpoint.starts_with("http://127.0.0.1:"));
    let addr = endpoint
        .trim()
        .strip_prefix("http://")
        .unwrap()
        .strip_suffix("/v1/usage")
        .unwrap();
    let get = |req: &str, host: &str| {
        let mut s = TcpStream::connect(addr).unwrap();
        s.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        write!(s, "{req} HTTP/1.1\r\nHost: {host}\r\n\r\n").unwrap();
        let mut buf = String::new();
        s.read_to_string(&mut buf).unwrap();
        buf
    };
    let path = "GET /v1/usage";
    assert!(get(path, "other.test").starts_with("HTTP/1.1 403"));
    assert!(get(
        path,
        &format!("{addr}\r\nOrigin: https://unrelated.invalid")
    )
    .starts_with("HTTP/1.1 403"));
    assert!(get("POST /v1/usage", addr).starts_with("HTTP/1.1 404"));
    assert!(get("GET /v1/login", addr).starts_with("HTTP/1.1 404"));
    assert!(!dir.join("calls").exists());
    let json = get(path, addr);
    assert!(json.starts_with("HTTP/1.1 200") && json.contains("43.21"));
    assert_eq!(json, get(path, addr));
    assert_eq!(
        fs::read_to_string(dir.join("calls")).unwrap(),
        "usage --json\n"
    );
    fs::write(dir.join("next"), "work@example.org").unwrap();
    session(dir, &["add", "work"], true);
    fs::write(dir.join("failure"), "").unwrap();
    let error = get(path, addr);
    assert!(error.starts_with("HTTP/1.1 503") && error.contains("usage_unavailable"));
    assert!(!error.contains("secret-proxy") && !error.contains("43.21"));
}
