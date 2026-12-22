//! Which strips the mixer shows.
use super::*;

/// The strips the mixer shows, in order: the tracks (or only the selected one), then the
/// Stereo Out and the Master when their filter buttons are on.
pub(super) fn strip_keys(p: &Project, v: &MixerView) -> Vec<StripKey> {
    let mut keys: Vec<StripKey> = if p.tracks.is_empty() {
        Vec::new()
    } else {
        match v.mode {
            MixerMode::Single => vec![StripKey::Track(p.selected_track.min(p.tracks.len() - 1))],
            MixerMode::Tracks | MixerMode::All => {
                let flow = v
                    .signal_flow
                    .then(|| crate::signal_flow::path(p, p.selected_track.min(p.tracks.len() - 1)));
                (0..p.tracks.len())
                    .filter(|i| strip_visible(p.tracks[*i].kind, &v.filters))
                    .filter(|&i| {
                        !pad_stack::hidden(p, i)
                            && (v.mode == MixerMode::All || !p.hidden_by_view(i))
                    })
                    .filter(|i| flow.as_ref().is_none_or(|f| f.contains(i)))
                    .map(StripKey::Track)
                    .collect()
            }
        }
    };
    if v.filters[5] {
        keys.push(StripKey::StereoOut);
    }
    if v.filters[6] && v.mode != MixerMode::Single {
        keys.push(StripKey::Master);
    }
    keys
}
