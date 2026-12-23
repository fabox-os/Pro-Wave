//! What a project keeps of a region's loop, and the way back: an audio region is saved as the
//! loop and the part of it played, and follows the project again when the project opens.
use super::adapt::LoopKey;
use super::link::LoopLink;
use crate::model::{AudioRegion, Region, RegionParams};
use prowave_project::AppleLoopDoc;

fn key_of(doc: &AppleLoopDoc) -> Option<LoopKey> {
    doc.key.filter(|&k| k < 12).map(|root| LoopKey {
        root,
        minor: doc.minor,
    })
}

/// The loop of region `r`, if it has one.
pub fn to_doc(r: &Region) -> Option<AppleLoopDoc> {
    let link = r
        .audio
        .as_ref()
        .filter(|a| a.flex.is_none())
        .and_then(|a| a.follow.as_ref());
    let (beats, key, percussive) = match link {
        Some(l) => (l.beats, l.key, l.percussive),
        None => (None, Some(r.params.loop_key?), false),
    };
    Some(AppleLoopDoc {
        beats,
        key: key.map(|k| k.root),
        minor: key.is_some_and(|k| k.minor),
        percussive,
    })
}

/// Gives a region read from a project its loop back.
pub fn from_doc(doc: &AppleLoopDoc, audio: Option<&mut AudioRegion>, params: &mut RegionParams) {
    let key = key_of(doc);
    match audio {
        Some(a) if a.flex.is_none() => {
            a.follow = LoopLink::loaded(a.file.clone(), doc.beats, key, doc.percussive);
        }
        Some(_) => {}
        None => params.loop_key = key,
    }
}
