use prowave_gpui_kit::run_window;
use prowave_gpui_piano_roll::PianoRollView;

fn main() {
    run_window(1100.0, 640.0, PianoRollView::new);
}
