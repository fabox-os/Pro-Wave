//! The state of the windows and jobs of the File menu features (`ViewState::file_menu`). Each
//! feature owns one field and its module says what is in it.
#[derive(Default)]
pub struct FileMenu {
    pub close: crate::close_window::State,
    pub template: crate::templates::State,
    pub alternatives: crate::alternatives_ui::State,
    pub clean_up: crate::clean_up::State,
    pub consolidate: crate::consolidate::State,
    pub rename: crate::rename_project::State,
    pub library: crate::sound_library::State,
    pub aaf: crate::aaf_export::State,
    pub adm: crate::adm_export::State,
    pub atmos: crate::atmos::State,
    pub bounce: crate::bounce_dialog::State,
    pub export: crate::export_tracks::State,
    pub in_place: crate::bounce_tracks::State,
    pub in_regions: crate::bounce_regions::State,
    pub share: crate::share_song::State,
    pub signing: crate::signing::State,
    pub page: crate::page_setup::State,
    pub print: crate::print_project::State,
}

impl FileMenu {
    /// Closes every window and cancels every render (the project they are about is gone).
    pub fn close_all(&mut self) {
        *self = Self::default();
    }

    /// Whether tracks or the song are being rendered to files.
    pub fn rendering(&self) -> bool {
        self.export.running()
            || self.in_place.running()
            || self.in_regions.running()
            || self.share.running()
            || self.adm.running()
            || self.aaf.running()
    }

    /// Which windows are open, one letter each, so a test can see that an entry did something.
    #[cfg(any(test, feature = "test-support"))]
    pub fn summary(&self) -> String {
        [
            self.template.is_open(),
            self.alternatives.is_open(),
            self.clean_up.is_open(),
            self.consolidate.is_open(),
            self.rename.is_open(),
            self.library.is_open(),
            self.aaf.is_open(),
            self.adm.is_open(),
            self.atmos.is_open(),
            self.bounce.is_open(),
            self.export.is_open(),
            self.in_place.is_open(),
            self.in_regions.is_open(),
            self.share.is_open(),
            self.signing.is_open(),
            self.page.is_open(),
            self.print.is_open(),
        ]
        .map(|open| if open { 'o' } else { '-' })
        .iter()
        .collect()
    }
}
