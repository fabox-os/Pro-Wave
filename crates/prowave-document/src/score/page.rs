//! How the Score Editor lays the page out: the settings its Layout menu and key commands change.

/// Stored in the project.
#[derive(Clone, Debug, PartialEq)]
pub struct ScoreSettings {
    /// Pages instead of one long line.
    pub page_view: bool,
    pub page_rulers: bool,
    pub instrument_names: bool,
    /// Each voice of a chord on its own staff.
    pub explode_polyphony: bool,
    /// Every region of the project's tracks, one under the other.
    pub explode_folders: bool,
}

impl Default for ScoreSettings {
    fn default() -> Self {
        Self {
            page_view: false,
            page_rulers: true,
            instrument_names: true,
            explode_polyphony: false,
            explode_folders: false,
        }
    }
}
