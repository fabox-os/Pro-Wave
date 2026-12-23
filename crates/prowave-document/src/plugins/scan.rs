//! Finding the LADSPA libraries of the computer and listing what they hold. Each library is
//! opened in a child process, so that one that crashes or hangs cannot take the app with it.
use super::*;

/// The folders LADSPA libraries are looked for in: `LADSPA_PATH` if set (a list separated by `:`,
/// or `;` on Windows), else the usual places of the system.
pub fn search_paths() -> Vec<PathBuf> {
    if let Some(value) = std::env::var_os("LADSPA_PATH") {
        let list: Vec<PathBuf> = std::env::split_paths(&value)
            .filter(|p| !p.as_os_str().is_empty())
            .collect();
        if !list.is_empty() {
            return list;
        }
    }
    default_paths()
}

pub(super) fn default_paths() -> Vec<PathBuf> {
    let home = std::env::var_os("HOME").map(PathBuf::from);
    // No system below matches the browser build, which then never writes the list.
    #[cfg_attr(target_arch = "wasm32", allow(unused_mut))]
    let mut paths = Vec::new();
    #[cfg(target_os = "linux")]
    {
        for root in ["/usr/local/lib", "/usr/lib", "/usr/lib64"] {
            paths.push(Path::new(root).join("ladspa"));
        }
        if let Some(h) = &home {
            paths.push(h.join(".ladspa"));
        }
    }
    #[cfg(target_os = "macos")]
    {
        paths.push(Path::new("/Library/Audio/Plug-Ins/LADSPA").to_path_buf());
        if let Some(h) = &home {
            paths.push(h.join("Library/Audio/Plug-Ins/LADSPA"));
            paths.push(h.join(".ladspa"));
        }
        paths.push(Path::new("/usr/local/lib/ladspa").to_path_buf());
    }
    #[cfg(windows)]
    {
        let _ = &home;
        for var in ["ProgramFiles", "ProgramFiles(x86)"] {
            if let Some(pf) = std::env::var_os(var) {
                let pf = PathBuf::from(pf);
                paths.push(pf.join("LADSPA"));
                paths.push(pf.join("Audacity").join("Plug-Ins"));
            }
        }
        if let Some(app) = std::env::var_os("APPDATA") {
            paths.push(PathBuf::from(app).join("ProWave").join("ladspa"));
        }
    }
    #[cfg(not(any(target_os = "linux", target_os = "macos", windows)))]
    {
        let _ = &home;
    }
    paths
}

/// Whether `path` looks like a plug-in library on this system.
pub(super) fn is_library(path: &Path) -> bool {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase);
    match ext.as_deref() {
        Some("so") => cfg!(unix),
        Some("dylib") => cfg!(target_os = "macos"),
        Some("dll") => cfg!(windows),
        _ => false,
    }
}

/// The library files directly inside `dir`, sorted by name (a missing folder: none).
pub fn library_files(dir: &Path) -> Vec<PathBuf> {
    let Ok(read) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut files: Vec<PathBuf> = read
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| p.is_file() && is_library(p))
        .take(MAX_FILES_PER_DIR)
        .collect();
    files.sort();
    files
}

/// The file `plugin` lives in now: the saved path if it exists, else the same file name in one
/// of the search folders.
pub fn resolve_library(plugin: &PluginRef) -> Option<PathBuf> {
    if plugin.library.is_file() {
        return Some(plugin.library.clone());
    }
    let name = plugin.library.file_name()?;
    search_paths()
        .into_iter()
        .map(|dir| dir.join(name))
        .find(|p| p.is_file())
}

pub(super) fn escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '\t' => out.push_str("\\t"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            c => out.push(c),
        }
    }
    out
}

pub(super) fn unescape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('t') => out.push('\t'),
            Some('n') => out.push('\n'),
            Some('r') => out.push('\r'),
            Some(other) => out.push(other),
            None => out.push('\\'),
        }
    }
    out
}

pub(super) const HEADER: &str = "PW-LADSPA 1";

pub(super) const FOOTER: &str = "PW-END";

/// `infos` as lines of text (a `P` line for a plug-in, a `C` line for each control).
pub fn encode_infos(infos: &[PluginInfo]) -> String {
    let mut out = format!("{HEADER}\n");
    for i in infos {
        out.push_str(&format!(
            "P\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\n",
            escape(&i.library.to_string_lossy()),
            i.index,
            i.unique_id,
            escape(&i.label),
            escape(&i.name),
            escape(&i.maker),
            i.audio_in,
            i.audio_out,
            i.latency_port.map_or(-1i64, |p| p as i64),
            0,
        ));
        for c in &i.controls {
            let flags: String = [(c.toggled, 't'), (c.integer, 'i'), (c.log, 'l')]
                .iter()
                .filter(|(on, _)| *on)
                .map(|(_, ch)| *ch)
                .collect();
            out.push_str(&format!(
                "C\t{}\t{}\t{}\t{}\t{}\t{}\n",
                escape(&c.name),
                c.port,
                c.min,
                c.max,
                c.default,
                if flags.is_empty() { "-".into() } else { flags },
            ));
        }
    }
    out.push_str(FOOTER);
    out.push('\n');
    out
}

/// What [`encode_infos`] wrote. Lines before the header are ignored (a plug-in may print while
/// it loads); a missing footer means the writer died and is an error.
pub fn decode_infos(text: &str) -> Result<Vec<PluginInfo>, String> {
    let bad = |what: &str| format!("unreadable scan output: {what}");
    let mut lines = text.lines().skip_while(|l| *l != HEADER);
    if lines.next().is_none() {
        return Err(bad("no header"));
    }
    let float = |s: &str| s.parse::<f32>().map_err(|_| bad("a number"));
    let int = |s: &str| s.parse::<i64>().map_err(|_| bad("a number"));
    let mut out: Vec<PluginInfo> = Vec::new();
    let mut finished = false;
    for line in lines {
        if line == FOOTER {
            finished = true;
            break;
        }
        let f: Vec<&str> = line.split('\t').collect();
        match f.first().copied() {
            Some("P") if f.len() == 11 => out.push(PluginInfo {
                library: PathBuf::from(unescape(f[1])),
                index: int(f[2])?.max(0) as usize,
                unique_id: int(f[3])?.max(0) as u64,
                label: unescape(f[4]),
                name: unescape(f[5]),
                maker: unescape(f[6]),
                audio_in: int(f[7])?.max(0) as usize,
                audio_out: int(f[8])?.max(0) as usize,
                latency_port: usize::try_from(int(f[9])?).ok(),
                controls: Vec::new(),
            }),
            Some("C") if f.len() == 7 => {
                let plugin = out
                    .last_mut()
                    .ok_or_else(|| bad("a control with no plug-in"))?;
                plugin.controls.push(ControlInfo {
                    name: unescape(f[1]),
                    port: int(f[2])?.max(0) as usize,
                    min: float(f[3])?,
                    max: float(f[4])?,
                    default: float(f[5])?,
                    toggled: f[6].contains('t'),
                    integer: f[6].contains('i'),
                    log: f[6].contains('l'),
                });
            }
            // Anything else is noise printed by a plug-in.
            _ => {}
        }
    }
    if finished {
        Ok(out)
    } else {
        Err(bad("it stops early"))
    }
}

/// The child side of an isolated scan: `prowave --scan-ladspa <file>` prints what is in the
/// library. Returns the process exit code.
pub fn scan_main(path: &Path) -> i32 {
    match Library::load(path) {
        Ok(library) => {
            print!("{}", encode_infos(&infos_of(&library, path)));
            0
        }
        Err(e) => {
            eprintln!("{e}");
            1
        }
    }
}

/// Reads the library at `path` in a child process (`exe --scan-ladspa <path>`) with a time
/// limit. A crash, a hang or a library that cannot be read is an error.
pub fn scan_library_isolated(
    exe: &Path,
    path: &Path,
    timeout: Duration,
) -> Result<Vec<PluginInfo>, String> {
    let mut child = Command::new(exe)
        .arg("--scan-ladspa")
        .arg(path)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("cannot start {}: {e}", exe.display()))?;
    let Some(stdout) = child.stdout.take() else {
        return Err("no output pipe".into());
    };
    // Read on another thread so a chatty plug-in cannot fill the pipe and stall the child.
    let reader = std::thread::spawn(move || {
        let mut bytes = Vec::new();
        let _ = stdout.take(MAX_OUTPUT).read_to_end(&mut bytes);
        String::from_utf8_lossy(&bytes).into_owned()
    });
    let start = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if start.elapsed() > timeout => {
                let _ = child.kill();
                let _ = child.wait();
                // Not joined: a grandchild the plug-in started may still hold the pipe open,
                // and the reader ends by itself when the pipe closes.
                drop(reader);
                return Err(format!(
                    "{} did not answer in {} s",
                    path.display(),
                    timeout.as_secs()
                ));
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(5)),
            Err(e) => return Err(e.to_string()),
        }
    };
    let text = reader.join().unwrap_or_default();
    if !status.success() {
        return Err(format!("{} stopped the scan ({status})", path.display()));
    }
    decode_infos(&text)
}

/// The libraries that failed to scan, with how many times: stored in `quarantine.json`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Quarantine {
    failures: BTreeMap<String, u32>,
}

impl Quarantine {
    /// Reads the list from `file` (a missing or damaged file: an empty list).
    pub fn load(file: &Path) -> Self {
        let failures = std::fs::read(file)
            .ok()
            .and_then(|b| serde_json::from_slice::<BTreeMap<String, u32>>(&b).ok())
            .unwrap_or_default();
        Self { failures }
    }

    pub fn save(&self, file: &Path) -> std::io::Result<()> {
        if let Some(dir) = file.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let json = serde_json::to_vec_pretty(&self.failures).map_err(std::io::Error::other)?;
        std::fs::write(file, json)
    }

    fn key(library: &Path) -> String {
        library.to_string_lossy().into_owned()
    }

    /// Counts one more failed scan of `library`.
    pub fn record_failure(&mut self, library: &Path) {
        let n = self.failures.entry(Self::key(library)).or_insert(0);
        *n = n.saturating_add(1);
    }

    /// A scan worked: the library's failures are forgotten.
    pub fn record_success(&mut self, library: &Path) {
        self.failures.remove(&Self::key(library));
    }

    /// Whether `library` has failed [`MAX_FAILURES`] times and is no longer tried.
    pub fn is_blocked(&self, library: &Path) -> bool {
        self.failures
            .get(&Self::key(library))
            .is_some_and(|n| *n >= MAX_FAILURES)
    }

    /// The blocked libraries.
    pub fn blocked(&self) -> Vec<PathBuf> {
        self.failures
            .iter()
            .filter(|(_, n)| **n >= MAX_FAILURES)
            .map(|(p, _)| PathBuf::from(p))
            .collect()
    }

    /// Lets the user try `library` again.
    pub fn release(&mut self, library: &Path) {
        self.failures.remove(&Self::key(library));
    }
}

/// What the scan found so far.
#[derive(Clone, Debug, Default)]
pub struct Catalog {
    pub plugins: Vec<PluginInfo>,
    /// Libraries that crashed, hung or could not be read, with why.
    pub failed: Vec<(PathBuf, String)>,
    /// Libraries left alone because they failed three times.
    pub skipped: Vec<PathBuf>,
    pub scanning: bool,
    pub scanned: bool,
}

impl Catalog {
    /// The plug-ins that can sit in an Audio FX slot.
    pub fn effects(&self) -> impl Iterator<Item = &PluginInfo> {
        self.plugins.iter().filter(|p| p.is_effect())
    }
}

/// Scans every folder in `dirs`, skipping quarantined libraries and counting failures in
/// `quarantine`. With `isolate_with` each library is read by that program in a child process.
pub fn scan_all(
    dirs: &[PathBuf],
    isolate_with: Option<&Path>,
    timeout: Duration,
    quarantine: &mut Quarantine,
) -> Catalog {
    let mut found = Catalog::default();
    for dir in dirs {
        for file in library_files(dir) {
            if quarantine.is_blocked(&file) {
                found.skipped.push(file);
                continue;
            }
            let result = match isolate_with {
                Some(exe) => scan_library_isolated(exe, &file, timeout),
                None => Library::load(&file)
                    .map(|l| infos_of(&l, &file))
                    .map_err(|e| e.to_string()),
            };
            match result {
                Ok(mut list) => {
                    quarantine.record_success(&file);
                    found.plugins.append(&mut list);
                }
                Err(e) => {
                    quarantine.record_failure(&file);
                    found.failed.push((file, e));
                }
            }
        }
    }
    found.plugins.sort_by_key(|p| p.name.to_lowercase());
    found.scanned = true;
    found
}
