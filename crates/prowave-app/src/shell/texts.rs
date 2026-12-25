//! How the values read while they are dragged, as in the egui app.

use prowave_document::fader::lin_to_db;
use prowave_document::i18n::tr;

/// A level in dB with one decimal, within the fader's range and never "-0.0".
pub(super) fn db_number(db: f32) -> String {
    let shown = format!("{:.1}", db.clamp(-60.0, 6.0));
    if shown == "-0.0" {
        "0.0".to_string()
    } else {
        shown
    }
}

pub(super) fn volume(db: f32) -> String {
    format!("{}: {} dB", tr("Volume"), db_number(db))
}

/// The control bar's slider, 0 to 1 of the output level.
pub(super) fn master_volume(level: f32) -> String {
    volume(lin_to_db(level))
}

/// A pan on Logic's scale, -64 (full left) to 63.
pub(super) fn pan(pan: f32) -> String {
    format!(
        "{}: {}",
        tr("Pan"),
        (pan * 64.0).round().clamp(-64.0, 63.0) as i32
    )
}

/// A fader that sets a send, in dB.
pub(super) fn send_db(db: f32) -> String {
    format!("{}: {} dB", tr("Send"), db_number(db))
}

/// A zoom slider, from 0 to 1.
pub(super) fn percent(value: f32) -> String {
    format!("{:.0}%", value * 100.0)
}

/// The velocity slider of the Piano Roll, from 0 to 1, as the note velocity it gives.
pub(super) fn velocity(value: f32) -> String {
    format!("{}", (value * 127.0).round().clamp(1.0, 127.0) as u8)
}

/// A send knob as the gain it sends.
pub(super) fn send(level: f32) -> String {
    let db = lin_to_db(prowave_engine::send_gain(level));
    format!("{}: {} dB", tr("Send"), db_number(db))
}

#[cfg(test)]
mod tests {
    #[test]
    fn values_read_as_in_the_egui_app() {
        assert_eq!(super::volume(-0.04), "Volume: 0.0 dB");
        assert_eq!(super::volume(-120.0), "Volume: -60.0 dB");
        assert_eq!(super::pan(1.0), "Pan: 63");
        assert_eq!(super::pan(-7.0 / 64.0), "Pan: -7");
        assert_eq!(super::send(0.5), "Send: -6.0 dB");
        assert_eq!(super::master_volume(1.0), "Volume: 0.0 dB");
    }
}
