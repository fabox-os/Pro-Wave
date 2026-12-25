//! The outputs of a multi-output instrument in its window (Logic: the Aux channel strips
//! added for outputs 3-4, 5-6...): a bus for each pair.

use crate::i18n::tr;
use egui::Ui;
use prowave_studio::plugin_outputs::{bus_name, choose, pair_name};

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
                        .selected_text(bus_name(bus))
                        .show_ui(ui, |ui| {
                            for n in 0..=prowave_engine::MAX_BUSES as u16 {
                                if ui.selectable_label(bus == n, bus_name(n)).clicked() {
                                    bus = n;
                                }
                            }
                        });
                });
                choose(outputs, pair, bus);
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::i18n::trf;
    use crate::model::{Project, TrackKind};
    use prowave_studio::plugin_outputs::make_audible;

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
