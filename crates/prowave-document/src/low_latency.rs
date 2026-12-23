//! The Low Latency Monitoring Mode settings, which are of the computer and not of the project.
use std::path::PathBuf;

/// Logic's default limit, in milliseconds.
pub const DEFAULT_LIMIT_MS: f32 = 5.0;

/// The largest limit that can be set.
pub const MAX_LIMIT_MS: f32 = 30.0;

/// The mode's switch and limit. It is a setting of the program, not of the project.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LowLatency {
    pub on: bool,
    pub limit_ms: f32,
}

impl Default for LowLatency {
    fn default() -> Self {
        Self {
            on: false,
            limit_ms: DEFAULT_LIMIT_MS,
        }
    }
}

impl LowLatency {
    pub fn parse(text: &str) -> Self {
        let mut out = Self::default();
        for line in text.lines().map(str::trim) {
            if line == "on=1" {
                out.on = true;
            } else if let Some(ms) = line.strip_prefix("limit=") {
                if let Ok(ms) = ms.parse::<f32>() {
                    if ms.is_finite() {
                        out.limit_ms = ms.clamp(0.0, MAX_LIMIT_MS);
                    }
                }
            }
        }
        out
    }

    pub fn to_text(self) -> String {
        format!("on={}\nlimit={}\n", u8::from(self.on), self.limit_ms)
    }

    /// The saved setting, or the default.
    pub fn load() -> Self {
        file()
            .and_then(|f| crate::settings_store::read(&f, 1024).ok())
            .map_or_else(Self::default, |text| Self::parse(&text))
    }

    /// Best effort, as the audio output choice is saved. Tests write nothing.
    pub fn save(self) {
        if cfg!(any(test, feature = "test-support")) {
            return;
        }
        let Some(file) = file() else { return };
        if let Err(e) = crate::settings_store::write(&file, &self.to_text()) {
            tracing::warn!("could not save the low latency setting: {e}");
        }
    }
}

pub fn file() -> Option<PathBuf> {
    crate::settings_store::file("low_latency.txt")
}
