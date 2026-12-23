//! The paper and margins a project prints on.
use prowave_project::PageSetupDoc;

/// The margins a page can have, in millimetres.
pub const MARGINS: std::ops::RangeInclusive<f32> = 0.0..=50.0;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Paper {
    #[default]
    A4,
    Letter,
    Legal,
    A3,
}

impl Paper {
    pub const ALL: [Paper; 4] = [Paper::A4, Paper::Letter, Paper::Legal, Paper::A3];

    pub fn name(self) -> &'static str {
        match self {
            Paper::A4 => "A4",
            Paper::Letter => "US Letter",
            Paper::Legal => "US Legal",
            Paper::A3 => "A3",
        }
    }

    /// Width and height of the upright sheet, in points (1/72 inch).
    fn points(self) -> (f32, f32) {
        match self {
            Paper::A4 => (595.28, 841.89),
            Paper::Letter => (612.0, 792.0),
            Paper::Legal => (612.0, 1008.0),
            Paper::A3 => (841.89, 1190.55),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct PageSetup {
    pub paper: Paper,
    pub landscape: bool,
    pub margin_mm: f32,
}

impl Default for PageSetup {
    fn default() -> Self {
        Self {
            paper: Paper::A4,
            landscape: true,
            margin_mm: 12.0,
        }
    }
}

impl PageSetup {
    /// Width, height and margin of a page, in points.
    pub fn page(&self) -> (f32, f32, f32) {
        let (w, h) = self.paper.points();
        let (w, h) = if self.landscape { (h, w) } else { (w, h) };
        (w, h, self.margin_mm * 72.0 / 25.4)
    }

    /// What the project file keeps (nothing for the default).
    pub fn to_doc(self) -> Option<PageSetupDoc> {
        (self != Self::default()).then(|| PageSetupDoc {
            paper: self.paper.name().to_string(),
            landscape: self.landscape,
            margin_mm: self.margin_mm,
        })
    }

    /// Reads it back; a file is untrusted, so unknown paper and wild margins give the defaults.
    pub fn from_doc(doc: Option<&PageSetupDoc>) -> Self {
        let Some(doc) = doc else {
            return Self::default();
        };
        Self {
            paper: Paper::ALL
                .into_iter()
                .find(|p| p.name() == doc.paper)
                .unwrap_or_default(),
            landscape: doc.landscape,
            margin_mm: if MARGINS.contains(&doc.margin_mm) {
                doc.margin_mm
            } else {
                Self::default().margin_mm
            },
        }
    }
}
