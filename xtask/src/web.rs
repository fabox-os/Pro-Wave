//! `cargo xtask web`: builds the browser version into `target/web` and, with `--serve`, serves
//! it on this computer with the headers that allow shared memory.
use std::io::{BufRead, BufReader, Write};
use std::net::{Ipv4Addr, TcpListener, TcpStream};
use std::path::{Component, Path, PathBuf};
use std::time::Duration;

use crate::{cmd, root, run, Step};

const PORT: u16 = 8080;

/// `RUSTFLAGS` for the browser: those of the environment, the choice of random source
/// `getrandom` 0.3 wants there, and the 128-bit vector instructions every current browser
/// runs, which the engine's loops need to keep up on one thread.
pub fn rustflags() -> String {
    let set = std::env::var("RUSTFLAGS").unwrap_or_default();
    format!("{set} --cfg getrandom_backend=\"wasm_js\" -C target-feature=+simd128")
        .trim()
        .to_string()
}

/// The `wasm-bindgen` version the build links, which its command line tool must match.
fn bindgen_version(lock: &str) -> Option<&str> {
    let mut lines = lock.lines();
    lines.find(|l| *l == "name = \"wasm-bindgen\"")?;
    lines
        .next()?
        .strip_prefix("version = \"")?
        .strip_suffix('"')
}

fn bindgen_installed(version: &str) -> bool {
    cmd("wasm-bindgen")
        .arg("--version")
        .output()
        .is_ok_and(|o| {
            String::from_utf8_lossy(&o.stdout).split_whitespace().last() == Some(version)
        })
}

/// Builds `target/web`. Returns false, with the reason printed, if it cannot.
fn build() -> bool {
    let lock = std::fs::read_to_string(root().join("Cargo.lock")).unwrap_or_default();
    let Some(version) = bindgen_version(&lock) else {
        eprintln!("xtask web: Cargo.lock names no wasm-bindgen");
        return false;
    };
    if !bindgen_installed(version) {
        eprintln!(
            "xtask web: wasm-bindgen {version} is needed: `cargo install wasm-bindgen-cli \
             --version {version} --locked --root target/tools-root`"
        );
        return false;
    }
    let compiled = run(&Step {
        name: "web build",
        program: "cargo",
        args: vec![
            "build",
            "-p",
            "prowave-app",
            "--target",
            "wasm32-unknown-unknown",
            "--profile",
            "web",
        ],
        env: vec![("RUSTFLAGS", rustflags())],
    });
    if !compiled {
        return false;
    }
    let out = root().join("target").join("web");
    // Old hashed snippet folders would pile up.
    let _ = std::fs::remove_dir_all(&out);
    let target =
        std::env::var_os("CARGO_TARGET_DIR").map_or_else(|| root().join("target"), PathBuf::from);
    let wasm = target.join("wasm32-unknown-unknown/web/prowave.wasm");
    let bound = cmd("wasm-bindgen")
        .args([
            "--target",
            "web",
            "--no-typescript",
            "--out-name",
            "prowave",
        ])
        .arg("--out-dir")
        .arg(&out)
        .arg(wasm)
        .status()
        .is_ok_and(|s| s.success());
    if !bound {
        eprintln!("xtask web: wasm-bindgen failed");
        return false;
    }
    let pages = root().join("crates/prowave-wasm/web");
    if let Err(e) = copy_files(&pages, &out) {
        eprintln!("xtask web: cannot copy the page: {e}");
        return false;
    }
    println!("\nThe web build is in {}", out.display());
    true
}

fn copy_files(from: &Path, to: &Path) -> std::io::Result<()> {
    for entry in std::fs::read_dir(from)? {
        let entry = entry?;
        if entry.file_type()?.is_file() {
            std::fs::copy(entry.path(), to.join(entry.file_name()))?;
        }
    }
    Ok(())
}

/// The file a request names, inside `dir`; `None` for a path that would leave it.
fn file_for(dir: &Path, request: &str) -> Option<PathBuf> {
    let path = request.split(['?', '#']).next()?.strip_prefix('/')?;
    let path = if path.is_empty() { "index.html" } else { path };
    let plain = Path::new(path)
        .components()
        .all(|c| matches!(c, Component::Normal(_)));
    (plain && !path.contains('\\')).then(|| dir.join(path))
}

fn content_type(path: &Path) -> &'static str {
    match path.extension().and_then(|e| e.to_str()) {
        Some("html") => "text/html; charset=utf-8",
        Some("js") => "text/javascript; charset=utf-8",
        Some("wasm") => "application/wasm",
        _ => "application/octet-stream",
    }
}

fn answer(mut stream: TcpStream, dir: &Path) -> std::io::Result<()> {
    stream.set_read_timeout(Some(Duration::from_secs(10)))?;
    let mut reader = BufReader::new(stream.try_clone()?);
    let mut line = String::new();
    reader.read_line(&mut line)?;
    // The headers are not needed, but are read so that closing does not reset the connection.
    let mut header = String::new();
    while reader.read_line(&mut header)? > 2 {
        header.clear();
    }
    let request = line.split_whitespace().nth(1).unwrap_or_default();
    let found = file_for(dir, request)
        .and_then(|p| std::fs::read(&p).ok().map(|body| (content_type(&p), body)));
    let (status, kind, body) = match found {
        Some((kind, body)) => ("200 OK", kind, body),
        None => ("404 Not Found", "text/plain", b"not found".to_vec()),
    };
    write!(
        stream,
        "HTTP/1.1 {status}\r\nContent-Type: {kind}\r\nContent-Length: {}\r\n\
         Connection: close\r\nCache-Control: no-store\r\n\
         Cross-Origin-Opener-Policy: same-origin\r\n\
         Cross-Origin-Embedder-Policy: require-corp\r\n\r\n",
        body.len()
    )?;
    stream.write_all(&body)
}

/// Serves `target/web` to this computer until stopped.
fn serve(port: u16) -> bool {
    let dir = root().join("target").join("web");
    let listener = match TcpListener::bind((Ipv4Addr::LOCALHOST, port)) {
        Ok(listener) => listener,
        Err(e) => {
            eprintln!("xtask web: cannot listen on port {port}: {e}");
            return false;
        }
    };
    println!("Pro Wave in the browser: http://localhost:{port}");
    for stream in listener.incoming().flatten() {
        let dir = dir.clone();
        std::thread::spawn(move || {
            let _ = answer(stream, &dir);
        });
    }
    true
}

/// `cargo xtask web [--serve [port]] [--no-build]`
pub fn web(args: &[String]) -> bool {
    let mut port = None;
    let mut wanted = true;
    let mut args = args.iter().peekable();
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--serve" => {
                let given = args.peek().and_then(|a| a.parse().ok());
                if given.is_some() {
                    args.next();
                }
                port = Some(given.unwrap_or(PORT));
            }
            "--no-build" => wanted = false,
            other => {
                eprintln!("xtask web: unknown argument {other}");
                return false;
            }
        }
    }
    (!wanted || build()) && port.is_none_or(serve)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn requests_cannot_leave_the_served_folder() {
        let dir = Path::new("web");
        assert_eq!(file_for(dir, "/"), Some(dir.join("index.html")));
        assert_eq!(
            file_for(dir, "/snippets/a/host.js?x=1"),
            Some(dir.join("snippets/a/host.js"))
        );
        for bad in [
            "/../Cargo.toml",
            "//etc/passwd",
            "/a/../../b",
            "x",
            "",
            "/..\\x",
        ] {
            assert_eq!(file_for(dir, bad), None, "{bad}");
        }
    }

    #[test]
    fn the_bindgen_version_is_read_from_the_lock_file() {
        let lock = "name = \"wasm-bindgen\"\nversion = \"0.2.1\"\n";
        assert_eq!(bindgen_version(lock), Some("0.2.1"));
        assert_eq!(bindgen_version("name = \"other\""), None);
    }
}
