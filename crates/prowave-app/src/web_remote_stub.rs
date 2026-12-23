//! The Web Remote is the desktop app serving its own transport and mixer; a page cannot
//! accept connections, so the browser build says so.
use crate::i18n::tr;
use crate::menu_features::Feature;
use crate::mixer::Meters;
use crate::model::Project;
use crate::waker::Waker;

const LABELS: &[&str] = &["Web Remote…"];

pub(crate) const FEATURE: Feature = Feature {
    labels: LABELS,
    apply: |_, _, s| {
        s.status = Some(tr("The Web Remote is part of the desktop app.").into());
    },
    ..Feature::NONE
};

#[derive(Default)]
pub struct Remote;

pub(crate) fn tick(_: &Waker, _: f64, _: &mut Project, _: &mut Remote, _: &Meters) {}
