//! The outputs of a multi-output instrument in its window (Logic: the Aux channel strips
//! added for outputs 3-4, 5-6...): a bus for each pair. A bus gets its Aux strip, as a
//! send's does.

use crate::i18n::{tr, trf};
use crate::model::Project;
use egui::Ui;

/// The wording of a choice.
fn name(bus: u16) -> String {
    match bus {
        0 => tr("Off").to_string(),
        n => trf("Bus {}", &[&n]),
    }
}

/// The wording of pair `pair`, counted from the main one: "Output 3-4" for the first.
fn pair_name(pair: usize) -> String {
    let first = 2 * pair + 3;
    trf("Output {}", &[&format!("{first}-{}", first + 1)])
}

/// A folded section with one menu per pair; nothing for a plug-in with its main output only.
pub(crate) fn section(ui: &mut Ui, outputs: &mut Vec<u16>, pairs: usize) {
    if pairs == 0 {
        return;
    }
    egui::CollapsingHeader::new(tr("Multi-Output"))
        .id_salt("plugin_outputs")
        .show(ui, |ui| {
            for pair in 0..pairs {
                let mut bus = outputs.get(pair).copied().unwrap_or(0);
                ui.horizontal(|ui| {
                    ui.label(pair_name(pair));
                    egui::ComboBox::from_id_salt(("plugin_output", pair))
                        .width(120.0)
                        .selected_text(name(bus))
                        .show_ui(ui, |ui| {
                            for n in 0..=prowave_engine::MAX_BUSES as u16 {
                                if ui.selectable_label(bus == n, name(n)).clicked() {
                                    bus = n;
                                }
                            }
                        });
                });
                if bus != outputs.get(pair).copied().unwrap_or(0) {
                    outputs.resize(outputs.len().max(pair + 1), 0);
                    outputs[pair] = bus;
                }
            }
        });
}

/// A bus an output newly plays into gets an Aux strip to play it, the selection unchanged.
pub(crate) fn make_audible(p: &mut Project, track: usize, before: &[u16]) {
    let Some(now) = p.tracks.get(track).map(|t| t.hosted_outputs.clone()) else {
        return;
    };
    for (pair, &bus) in now.iter().enumerate() {
        if bus != 0 && before.get(pair) != Some(&bus) {
            p.add_aux_for_bus(bus);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::TrackKind;

    #[test]
    fn an_output_sent_to_a_bus_gets_its_aux_strip_once() {
        let mut p = Project::demo();
        let i = p.add_track(TrackKind::Instrument);
        let before = p.tracks[i].hosted_outputs.clone();
        p.tracks[i].hosted_outputs = vec![0, 41];
        let tracks = p.tracks.len();
        make_audible(&mut p, i, &before);
        assert_eq!(p.tracks.len(), tracks + 1);
        assert_eq!(p.selected_track, i);
        let aux = p.tracks.len() - 1;
        assert_eq!(
            (p.tracks[aux].kind, p.aux_bus_of(aux)),
            (TrackKind::Aux, 41)
        );
        let same = p.tracks[i].hosted_outputs.clone();
        make_audible(&mut p, i, &same);
        assert_eq!(p.tracks.len(), tracks + 1);
        assert_eq!(pair_name(1), trf("Output {}", &[&"5-6"]));
    }
}
