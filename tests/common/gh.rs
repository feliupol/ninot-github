//! Drives the official GitHub CLI against a TLS fake.
//!
//! Unix only: on Windows `gh` reads certificates from the system store and ignores
//! `SSL_CERT_FILE`, so it would not trust the fake's certificate authority.
//!
//! Each test binary appends JSON lines of `{"test", "gh"}` and `{"test", "hit"}` to its own
//! file under `CARGO_TARGET_TMPDIR/gh-coverage/`. `cargo xtask gh-coverage` reads every file.

#![cfg(unix)]

use std::fs::File;
use std::io::Write as _;
use std::ops::Deref;
use std::path::Path;
use std::process::{Command, Output};
use std::sync::{Mutex, OnceLock};

use ninot_github::Server;
use ninot_github::server::Options;
use serde_json::{Value, json};

/// JSON lines written by this test binary. The crate name keeps parallel `gh_cli*` binaries
/// from truncating one shared log.
fn coverage_log() -> &'static Path {
    static PATH: OnceLock<std::path::PathBuf> = OnceLock::new();
    PATH.get_or_init(|| {
        std::path::PathBuf::from(concat!(
            env!("CARGO_TARGET_TMPDIR"),
            "/gh-coverage/",
            env!("CARGO_CRATE_NAME"),
            ".jsonl"
        ))
    })
}

fn log_coverage(entry: Value) {
    static LOG: OnceLock<Mutex<File>> = OnceLock::new();
    let log = LOG.get_or_init(|| {
        let path = coverage_log();
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        Mutex::new(File::create(path).unwrap())
    });
    writeln!(log.lock().unwrap(), "{entry}").unwrap();
}

/// Name of the running test, which the test harness gives its thread.
fn test_name() -> String {
    std::thread::current()
        .name()
        .unwrap_or("unknown")
        .to_owned()
}

/// HTTPS fake that logs every operation it served when dropped.
pub struct Fake(Server);

impl Deref for Fake {
    type Target = Server;

    fn deref(&self) -> &Server {
        &self.0
    }
}

impl Drop for Fake {
    fn drop(&mut self) {
        let test = test_name();
        for hit in self.0.hits() {
            log_coverage(json!({ "test": test, "hit": hit.to_string() }));
        }
    }
}

fn invoke(
    server: &Server,
    config: &Path,
    dir: &Path,
    token: Option<&str>,
    args: &[&str],
) -> Output {
    let mut command = gh_command(server, config, args);
    command.current_dir(dir);
    if let Some(token) = token {
        command.env("GH_ENTERPRISE_TOKEN", token);
    }
    command
        .output()
        .expect("cannot run gh; install the GitHub CLI to run these tests")
}

/// Builds the shared, isolated `gh` command and logs its arguments for coverage.
pub fn gh_command(server: &Server, config: &Path, args: &[&str]) -> Command {
    log_coverage(json!({ "test": test_name(), "gh": args }));
    let mut command = isolated(Command::new("gh"), server, config);
    command.args(args).current_dir(config);
    command
}

fn stdout(output: &Output, args: &[&str]) -> String {
    assert!(
        output.status.success(),
        "gh {} failed: {}",
        args.join(" "),
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8_lossy(&output.stdout).into_owned()
}

/// Runs `gh` against `server` with an isolated configuration, returning stdout.
///
/// # Panics
/// When `gh` cannot be started or exits unsuccessfully. The panic includes stderr.
pub fn gh(server: &Server, config: &Path, args: &[&str]) -> String {
    stdout(&invoke(server, config, config, None, args), args)
}

/// Runs `gh` in `dir` and returns stdout.
///
/// # Panics
/// When `gh` cannot be started or exits unsuccessfully.
pub fn gh_in(server: &Server, config: &Path, dir: &Path, args: &[&str]) -> String {
    stdout(&invoke(server, config, dir, None, args), args)
}

/// Runs `gh` authenticated as `token` instead of the admin token, and returns stdout.
///
/// # Panics
/// When `gh` cannot be started or exits unsuccessfully.
pub fn gh_as(server: &Server, config: &Path, token: &str, args: &[&str]) -> String {
    stdout(&invoke(server, config, config, Some(token), args), args)
}

/// Runs `gh` and parses its stdout as JSON.
///
/// # Panics
/// When `gh` fails or stdout is not JSON.
pub fn gh_json(server: &Server, config: &Path, args: &[&str]) -> Value {
    serde_json::from_str(&gh(server, config, args)).unwrap()
}

/// Runs `gh` in `dir` and parses its stdout as JSON.
///
/// # Panics
/// When `gh` fails or stdout is not JSON.
pub fn gh_json_in(server: &Server, config: &Path, dir: &Path, args: &[&str]) -> Value {
    serde_json::from_str(&gh_in(server, config, dir, args)).unwrap()
}

/// Runs `gh` and returns its raw output, including a non-zero exit.
pub fn gh_output(server: &Server, config: &Path, args: &[&str]) -> Output {
    invoke(server, config, config, None, args)
}

/// Runs `gh` authenticated with `token` and returns its raw output.
pub fn gh_output_as(server: &Server, config: &Path, token: &str, args: &[&str]) -> Output {
    invoke(server, config, config, Some(token), args)
}

/// Runs `gh` in `dir` and returns its raw output, including a non-zero exit.
pub fn gh_output_in(server: &Server, config: &Path, dir: &Path, args: &[&str]) -> Output {
    invoke(server, config, dir, None, args)
}

/// Runs `git` in `dir` with the configuration `gh` sees, returning stdout.
///
/// # Panics
/// When `git` cannot be started or exits unsuccessfully.
pub fn git(server: &Server, config: &Path, dir: &Path, args: &[&str]) -> String {
    let output = isolated(super::git_command(), server, config)
        .args([
            "-c",
            "user.name=Admin",
            "-c",
            "user.email=admin@example.com",
        ])
        .args(args)
        .current_dir(dir)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "git {} failed: {}",
        args.join(" "),
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8_lossy(&output.stdout).into_owned()
}

/// Points `command` at `server` with its configuration, including git's, under `config`.
fn isolated(mut command: Command, server: &Server, config: &Path) -> Command {
    let host = server.url().strip_prefix("https://").unwrap();
    let ca = server.ca_cert_path().unwrap();
    command
        .env("GH_CONFIG_DIR", config)
        .env("GH_HOST", host)
        .env("GH_ENTERPRISE_TOKEN", server.admin_token())
        .env("SSL_CERT_FILE", &ca)
        .env("GIT_SSL_CAINFO", &ca)
        .env("GH_PROMPT_DISABLED", "1")
        .env("NO_COLOR", "1")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", config.join(".gitconfig"))
        .env("GIT_TERMINAL_PROMPT", "0")
        .env_remove("GH_TOKEN")
        .env_remove("GITHUB_TOKEN");
    command
}

/// Starts an HTTPS fake on a free local port.
///
/// # Panics
/// When the fake cannot bind or build its certificate.
pub fn tls_server() -> Fake {
    Fake(
        Server::start_with(Options {
            tls: true,
            ..Default::default()
        })
        .unwrap(),
    )
}
