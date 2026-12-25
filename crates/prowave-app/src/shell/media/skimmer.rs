//! Window > Skimmer: what to clean in the selected audio region, how hard, and Clean Up.

use gpui::{div, App, Div, ParentElement, SharedString, Styled};
use prowave_document::i18n::tr;
use prowave_engine::skimmer::Settings;
use prowave_studio::skimmer_ui;
use prowave_ui_kit::{dp, Button, Edit, Slider, Taper};

use super::check;
use crate::shell::choices::say;
use crate::shell::{Look, Shell};

/// Changes the settings the window shows.
fn change(shell: &mut Shell, change: impl FnOnce(&mut Settings)) {
    let mut settings = shell.session.ui.skimmer.settings.unwrap_or_default();
    change(&mut settings);
    shell.session.ui.skimmer.settings = Some(settings);
}

/// A slider with its name and figure.
fn dial(
    look: &Look,
    id: &'static str,
    text: &str,
    (value, low, high): (f32, f32, f32),
    figure: String,
    enabled: bool,
    set: impl Fn(&mut Settings, f32) + 'static,
) -> Div {
    let shell = look.shell.clone();
    let set = std::rc::Rc::new(set);
    let slider = Slider::new(id, value, Taper::linear(low, high))
        .width(130.0)
        .label(say(text))
        .disabled(!enabled)
        .on_edit(move |edit, _, cx: &mut App| {
            if let &Edit::Change(value) = edit {
                let set = set.clone();
                shell.update(cx, |shell, cx| {
                    change(shell, |settings| set(settings, value));
                    cx.notify();
                });
            }
        });
    div()
        .flex()
        .items_center()
        .gap(dp(8.0))
        .pl(dp(21.0))
        .child(slider)
        .child(div().w(dp(48.0)).child(figure))
        .child(div().text_color(look.theme.label).child(say(text)))
}

pub(in crate::shell) fn content(look: &Look) -> Div {
    let t = look.theme;
    let s = look.view();
    let settings = s.skimmer.settings.unwrap_or_default();
    let target = skimmer_ui::target(look.project(), s);
    let name: Option<SharedString> = target.and_then(|(track, region)| {
        let region = look.project().tracks.get(track)?.regions.get(region)?;
        Some(region.name.clone().into())
    });
    let busy = s.skimmer.job.is_some();
    let nothing = !(settings.dc || settings.clicks || settings.noise);
    let head = match name {
        Some(name) => div().text_size(dp(13.0)).child(name),
        None => div()
            .text_color(t.text_dim)
            .child(say("Select an audio region to clean up.")),
    };
    let start = Button::new("skimmer-clean")
        .text(tr(if busy { "Cleaning…" } else { "Clean Up" }))
        .min_width(90.0)
        .disabled(target.is_none() || busy || nothing)
        .on_click(look.act(move |session| {
            let (p, s) = (&mut session.project, &mut session.ui);
            if let Some((track, region)) = skimmer_ui::target(p, s) {
                skimmer_ui::start(p, s, track, region);
            }
        }));
    div()
        .flex()
        .flex_col()
        .gap(dp(6.0))
        .p(dp(12.0))
        .child(head)
        .child(check(
            look,
            "skimmer-dc",
            "Remove DC Offset",
            settings.dc,
            |shell, on| {
                change(shell, |k| k.dc = on);
            },
        ))
        .child(check(
            look,
            "skimmer-clicks",
            "Remove Clicks",
            settings.clicks,
            |shell, on| change(shell, |k| k.clicks = on),
        ))
        .child(dial(
            look,
            "skimmer-click-sensitivity",
            "Sensitivity",
            (settings.click_sensitivity, 1.0, 10.0),
            format!("{:.1}", settings.click_sensitivity),
            settings.clicks,
            |k, v| k.click_sensitivity = v,
        ))
        .child(check(
            look,
            "skimmer-noise",
            "Reduce Noise",
            settings.noise,
            |shell, on| change(shell, |k| k.noise = on),
        ))
        .child(dial(
            look,
            "skimmer-reduction",
            "Reduction",
            (settings.reduction_db, 0.0, 30.0),
            format!("{:.0} dB", settings.reduction_db),
            settings.noise,
            |k, v| k.reduction_db = v,
        ))
        .child(dial(
            look,
            "skimmer-noise-sensitivity",
            "Sensitivity",
            (settings.noise_sensitivity, 1.0, 10.0),
            format!("{:.1}", settings.noise_sensitivity),
            settings.noise,
            |k, v| k.noise_sensitivity = v,
        ))
        .child(div().pt(dp(6.0)).flex().child(start))
}
