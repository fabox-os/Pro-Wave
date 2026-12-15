use prowave_gpui_kit::run_window;
use prowave_gpui_mixer::MixerView;

fn main() {
    run_window(1130.0, 690.0, |_, cx| MixerView::new(cx));
}
