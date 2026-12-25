//! The mapping view of the Smart Controls: what the chosen knob moves, over which part of its
//! range, its name, and Learn (the next control moved anywhere is added to the knob).

use crate::model::Project;
use crate::smart_layout::{self, Mapping, MAX_MAPS};
pub use crate::smart_targets::Target;
use crate::smart_targets::{self as targets, Scope};
use crate::{i18n::trf, ViewState};

/// Learn is listening: for which knob, and where every control stood when it started.
pub struct Learn {
    pub scope: Scope,
    pub knob: usize,
    pub before: Vec<(Target, f32)>,
}

/// Starts listening for the next control moved, for knob `knob`.
pub fn begin(p: &Project, scope: Scope, knob: usize) -> Learn {
    Learn {
        scope,
        knob,
        before: targets::available(p, scope)
            .into_iter()
            .filter_map(|t| targets::read_own(p, scope, t).map(|v| (t, v)))
            .collect(),
    }
}

/// While Learn listens, takes the first control that moved.
pub fn poll(p: &mut Project, s: &mut ViewState) {
    let Some(learn) = &s.smart.learn else {
        return;
    };
    let scope = crate::smart_controls::scope(p, s);
    if scope != learn.scope || s.smart.knob != learn.knob {
        s.smart.learn = None;
        return;
    }
    let moved = learn
        .before
        .iter()
        .find(|(t, was)| targets::read_own(p, scope, *t).is_some_and(|v| (v - was).abs() > 1e-3));
    let Some(&(target, _)) = moved else {
        return;
    };
    let knob = learn.knob;
    s.smart.learn = None;
    if add(p, scope, knob, target) {
        let (from, name) = targets::label(p, scope, target);
        s.status = Some(trf(
            "Smart Controls: knob {} now moves {}",
            &[&(knob + 1), &format!("{from} · {name}")],
        ));
    }
}

/// Makes knob `knob` move `target` too. Returns whether it was added.
pub fn add(p: &mut Project, scope: Scope, knob: usize, target: Target) -> bool {
    let mut layout = smart_layout::layout(p, scope);
    let Some(k) = layout.knobs.get_mut(knob) else {
        return false;
    };
    if k.maps.len() >= MAX_MAPS || k.maps.iter().any(|m| m.target == target) {
        return false;
    }
    k.maps.push(Mapping::new(target));
    smart_layout::set_custom(p, scope, Some(layout));
    true
}

/// Changes knob `knob`'s mapping with `change`; the project keeps a mapping of its own only
/// when something changed.
pub fn edit(
    p: &mut Project,
    scope: Scope,
    knob: usize,
    change: impl FnOnce(&mut smart_layout::Knob),
) {
    let mut layout = smart_layout::layout(p, scope);
    let before = layout.clone();
    if let Some(k) = layout.knobs.get_mut(knob) {
        change(k);
    }
    if layout != before {
        smart_layout::set_custom(p, scope, Some(layout));
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests;
