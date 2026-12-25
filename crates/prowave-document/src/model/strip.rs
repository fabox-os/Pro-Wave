//! What a channel strip holds: its inserts, sends, automation mode and group.
/// One send slot of a channel strip (Logic: "Bus 1" with a level knob). The engine copies the
/// strip's signal to the bus; the Aux strip that listens to the bus plays it.
#[derive(Clone, Copy, PartialEq, Default, Debug)]
pub struct SendSlot {
    /// Bus number 1..=[`prowave_engine::MAX_BUSES`], or `None` for an empty slot.
    pub bus: Option<u16>,
    /// 0..=1 send level (the knob; see `prowave_engine::send_gain`).
    pub level: f32,
    /// Pre-fader send (shown with the "eye" icon).
    pub pre: bool,
    /// Post Fader instead of Post Pan, and Independent Pan.
    pub tap: prowave_engine::SendTap,
}

/// Most sends in one channel strip.
pub const MAX_SENDS: usize = prowave_engine::MAX_SENDS;

/// One effect in a channel strip's Audio FX slot (Logic: a plug-in): what it is, whether it is
/// bypassed, and its settings in the units of `FxKind::params`.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Insert {
    pub kind: prowave_engine::FxKind,
    pub bypass: bool,
    pub params: [f32; prowave_engine::MAX_FX_PARAMS],
    /// For a Space Designer set to `IR Type` 2: the impulse-response file it plays.
    pub ir_file: Option<crate::ir_files::IrFileId>,
    /// For a `Plug-in` effect: the LADSPA plug-in (its settings in `params` are positions from
    /// 0 to 1 along each control's range).
    pub plugin: Option<crate::plugins::PluginId>,
    /// A hosted CLAP, VST3 or Audio Unit plug-in: its number in `crate::hosted_plugins`, or 0 for
    /// anything else. The plug-in keeps its own settings; `params` is unused.
    pub hosted: u32,
    /// The settings that do not fit in `params` (see [`crate::fx_banks`]); `None` for an
    /// effect without any, or one that has the settings it started with.
    pub bank: Option<crate::fx_banks::BankId>,
    /// The bus a hosted plug-in's side chain listens to, 0 for none.
    pub side: u16,
    /// Which insert this is, for a plug-in window that follows it.
    pub id: InsertId,
}

/// The identity of an insert while the program runs: kept when it is moved, edited or brought
/// back by Undo, new for a new plug-in and for a project read from disk. It is not saved and is
/// no part of equality, so that two inserts with the same settings stay equal.
#[derive(Clone, Copy, Debug)]
pub struct InsertId(u32);

impl InsertId {
    /// An identity no other insert has.
    #[allow(clippy::new_without_default)]
    pub fn new() -> Self {
        static NEXT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(1);
        Self(NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed))
    }

    /// Whether both name the same insert.
    pub fn same(self, other: Self) -> bool {
        self.0 == other.0
    }
}

impl PartialEq for InsertId {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

impl Insert {
    /// A new effect of `kind` with its default settings.
    pub fn new(kind: prowave_engine::FxKind) -> Self {
        Self {
            kind,
            bypass: false,
            params: kind.defaults(),
            ir_file: None,
            plugin: None,
            hosted: 0,
            bank: None,
            side: 0,
            id: InsertId::new(),
        }
    }

    /// A new effect that is the LADSPA plug-in `plugin`, with the plug-in's default settings.
    pub fn new_plugin(plugin: crate::plugins::PluginId) -> Self {
        Self {
            kind: prowave_engine::FxKind::Plugin,
            bypass: false,
            params: crate::plugins::default_params(plugin),
            ir_file: None,
            plugin: Some(plugin),
            hosted: 0,
            bank: None,
            side: 0,
            id: InsertId::new(),
        }
    }

    /// The hosted CLAP, VST3 or Audio Unit plug-in with number `hosted` in
    /// `crate::hosted_plugins`.
    pub fn new_hosted(hosted: u32) -> Self {
        Self {
            hosted,
            ..Self::new(prowave_engine::FxKind::Plugin)
        }
    }

    /// Whether the engine can go from one to the other by moving settings, without making
    /// the effect anew.
    pub fn same_processor(&self, other: &Self) -> bool {
        self.kind == other.kind
            && self.plugin == other.plugin
            && self.hosted == other.hosted
            && self.side == other.side
    }

    /// The effect's kind name; for a plug-in see [`Insert::label`].
    pub fn name(&self) -> &'static str {
        if self.hosted != 0 {
            crate::hosted_plugins::name(self.hosted)
        } else {
            self.kind.name()
        }
    }

    /// What the strip's slot and the effect window show: the plug-in's own name for a plug-in.
    pub fn label(&self) -> String {
        match self.plugin {
            Some(id) => crate::plugins::name(id),
            None if self.hosted != 0 => crate::hosted_plugins::name(self.hosted).to_string(),
            None => self.kind.name().to_string(),
        }
    }
}

/// The effects a Library patch names (names that are no effect here are left out).
pub fn inserts_from_names(names: &[&str]) -> Vec<Insert> {
    names
        .iter()
        .filter_map(|n| prowave_engine::FxKind::from_name(n))
        .map(Insert::new)
        .take(prowave_engine::MAX_INSERTS)
        .collect()
}

/// Logic's automation modes of a channel strip.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub enum AutoMode {
    Off,
    /// Plays the automation back.
    #[default]
    Read,
    /// Plays it back until the control is touched, writes while it is held, and returns to
    /// the automation when it is let go.
    Touch,
    /// Like Touch, but keeps writing after the control is let go, until playback stops.
    Latch,
    /// Writes the control's value all the time while playing.
    Write,
}

impl AutoMode {
    pub const ALL: [AutoMode; 5] = [
        AutoMode::Off,
        AutoMode::Read,
        AutoMode::Touch,
        AutoMode::Latch,
        AutoMode::Write,
    ];

    pub fn label(self) -> &'static str {
        match self {
            AutoMode::Off => "Off",
            AutoMode::Read => "Read",
            AutoMode::Touch => "Touch",
            AutoMode::Latch => "Latch",
            AutoMode::Write => "Write",
        }
    }
}

/// A mix group (Logic: Group): tracks whose controls move together. The attributes say which.
#[derive(Clone, PartialEq, Debug)]
pub struct MixGroup {
    pub name: String,
    /// Moving one fader moves the others by the same number of dB.
    pub volume: bool,
    pub pan: bool,
    pub mute: bool,
    pub solo: bool,
}

/// Most mix groups in a project.
pub const MAX_GROUPS: usize = 64;

impl MixGroup {
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            volume: true,
            pan: true,
            mute: true,
            solo: true,
        }
    }
}
