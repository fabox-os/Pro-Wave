//! Window > Chartroom (Ctrl/Cmd+Shift+P): type a few letters of what you want to do and run it.
//!
//! The chartroom lists every command of the menu bar that can be chosen right now (greyed-out
//! entries are left out), best match first, with the menu it lives in and its shortcut. The
//! letters only have to appear in order (`shmx` finds Show Mixer); matches at the start of a
//! word and runs of letters score higher. Up and Down choose, Enter runs, Escape (or a click
//! outside) closes. Running goes through the same `menus::apply` as the menu bar, so a command
//! does exactly what its menu entry does.
use crate::i18n::tr;
use crate::menus;
use crate::model::Project;
use egui::{Align2, Color32, Key, Modifiers, RichText, ScrollArea, TextEdit};

/// Rows shown at once; more are reached by scrolling.
const VISIBLE_ROWS: f32 = 10.0;
const ROW_HEIGHT: f32 = 22.0;
const WIDTH: f32 = 480.0;

#[derive(Default)]
pub struct Chartroom {
    pub open: bool,
    query: String,
    /// The chosen row.
    at: usize,
    /// The window was just opened: the text field takes the keyboard.
    fresh: bool,
}

/// Window > Chartroom.
pub fn toggle(c: &mut Chartroom) {
    c.open = !c.open;
    if c.open {
        c.query.clear();
        c.at = 0;
        c.fresh = true;
    }
}

impl Chartroom {
    /// For pictures (`PROWAVE_SHOT_SCENE=chartroom`): the window with `text` already typed.
    pub fn type_for_picture(&mut self, text: &str) {
        self.query = text.to_string();
    }
}

/// One command that can be run.
#[derive(Clone, Debug, PartialEq)]
struct Hit {
    label: &'static str,
    menu: &'static str,
    score: i32,
}

/// How well `query` matches `text`: its letters must appear in `text` in order (case does not
/// matter). `None` when they do not. Higher is better: a letter that starts a word, or follows
/// the one before it, adds to the score; a shorter text wins a tie.
fn score(query: &str, text: &str) -> Option<i32> {
    let query: Vec<char> = query
        .chars()
        .filter(|c| !c.is_whitespace())
        .flat_map(char::to_lowercase)
        .collect();
    if query.is_empty() {
        return Some(0);
    }
    let text: Vec<char> = text.chars().flat_map(char::to_lowercase).collect();
    let (mut at, mut total, mut last) = (0, 0i32, None::<usize>);
    for q in query {
        let found = (at..text.len()).find(|&i| text[i] == q)?;
        let starts_word = found == 0 || !text[found - 1].is_alphanumeric();
        total += 10;
        if starts_word {
            total += 15;
        }
        match last {
            Some(prev) if prev + 1 == found => total += 20,
            // The further from the one before, the less it counts.
            Some(prev) => total -= (found - prev - 1).min(8) as i32,
            None if found == 0 => total += 10,
            None => {}
        }
        last = Some(found);
        at = found + 1;
    }
    Some(total * 4 - text.len() as i32)
}

/// The commands that match `query`, best first (menu order among equals). `can_run` says which
/// entries can be chosen now.
fn rank(
    query: &str,
    entries: &[(&'static str, &'static str)],
    can_run: impl Fn(&str) -> bool,
) -> Vec<Hit> {
    let mut hits: Vec<Hit> = entries
        .iter()
        .filter(|(_, label)| can_run(label))
        .filter_map(|&(menu, label)| {
            // The shown text is the translated one; the English one matches too.
            let shown = score(query, tr(label));
            let plain = score(query, label);
            Some(Hit {
                label,
                menu,
                score: shown.max(plain)?,
            })
        })
        .collect();
    hits.sort_by_key(|h| std::cmp::Reverse(h.score));
    hits
}

/// Every command of the menu bar with the menu it is in (submenu entries are listed under the
/// menu that holds their submenu). The Chartroom itself is left out.
fn commands() -> Vec<(&'static str, &'static str)> {
    let mut out = Vec::new();
    for (menu, items) in menus::MENUS {
        for &item in items {
            if item == "-" || item == "Open Recent" {
                continue;
            }
            match menus::submenu(item) {
                Some(children) => out.extend(children.iter().map(|&c| (menu, c))),
                None => out.push((menu, item)),
            }
        }
    }
    out.retain(|(_, label)| *label != "Chartroom");
    // A name that two menus share is listed once, under the first.
    let mut seen = std::collections::HashSet::new();
    out.retain(|(_, label)| seen.insert(*label));
    out
}

/// Moves the chosen row by `delta`, staying inside the list.
fn step(at: usize, delta: isize, len: usize) -> usize {
    if len == 0 {
        return 0;
    }
    at.saturating_add_signed(delta).min(len - 1)
}

pub fn show(ctx: &egui::Context, p: &mut Project, s: &mut crate::UiState) {
    if !s.chartroom.open {
        return;
    }
    // The state lives in `UiState` so a command can reach it; take it out while it is drawn.
    let mut c = std::mem::take(&mut s.chartroom);
    let run = draw(ctx, &mut c, p, s);
    s.chartroom = c;
    if let Some(label) = run {
        s.chartroom.open = false;
        menus::apply(label, p, s);
    }
}

/// Draws the window; returns the command to run, if one was chosen.
fn draw(
    ctx: &egui::Context,
    c: &mut Chartroom,
    p: &Project,
    s: &crate::UiState,
) -> Option<&'static str> {
    let before = c.query.clone();
    let hits = rank(&before, &commands(), |label| menus::enabled(label, p, s));
    c.at = step(c.at, 0, hits.len());
    let (down, up, enter, escape) = ctx.input_mut(|i| {
        (
            i.consume_key(Modifiers::NONE, Key::ArrowDown),
            i.consume_key(Modifiers::NONE, Key::ArrowUp),
            i.consume_key(Modifiers::NONE, Key::Enter),
            i.consume_key(Modifiers::NONE, Key::Escape),
        )
    });
    if down {
        c.at = step(c.at, 1, hits.len());
    }
    if up {
        c.at = step(c.at, -1, hits.len());
    }
    let mut chosen = enter.then(|| hits.get(c.at).map(|h| h.label)).flatten();
    let window = egui::Window::new("chartroom")
        .title_bar(false)
        .resizable(false)
        .collapsible(false)
        .anchor(Align2::CENTER_TOP, [0.0, 90.0])
        .default_width(WIDTH)
        .show(ctx, |ui| {
            ui.set_width(WIDTH);
            let field = ui.add(
                TextEdit::singleline(&mut c.query)
                    .hint_text(tr("Type a command…"))
                    .desired_width(f32::INFINITY),
            );
            if c.fresh {
                field.request_focus();
                c.fresh = false;
            }
            ui.add_space(4.0);
            if hits.is_empty() {
                ui.label(RichText::new(tr("No results")).weak());
            }
            ScrollArea::vertical()
                .max_height(VISIBLE_ROWS * ROW_HEIGHT)
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    for (i, hit) in hits.iter().enumerate() {
                        let selected = i == c.at;
                        let row = ui.horizontal(|ui| {
                            ui.set_min_height(ROW_HEIGHT);
                            let mark = if menus::checked(hit.label, p, s) {
                                "✓ "
                            } else {
                                ""
                            };
                            ui.label(RichText::new(format!("{mark}{}", tr(hit.label))).strong());
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if let Some(k) = menus::shortcut(hit.label) {
                                        ui.label(
                                            RichText::new(ctx.format_shortcut(&k)).small().weak(),
                                        );
                                    }
                                    ui.label(
                                        RichText::new(tr(hit.menu)).small().color(Color32::GRAY),
                                    );
                                },
                            );
                        });
                        let resp = row.response.interact(egui::Sense::click());
                        if selected {
                            ui.painter().rect_filled(
                                row.response.rect.expand(2.0),
                                3.0,
                                Color32::from_rgba_unmultiplied(0x22, 0xd3, 0xee, 40),
                            );
                            if down || up {
                                ui.scroll_to_rect(row.response.rect, None);
                            }
                        }
                        if resp.hovered() {
                            c.at = i;
                        }
                        if resp.clicked() {
                            chosen = Some(hit.label);
                        }
                    }
                });
        });
    if c.query != before {
        c.at = 0;
    }
    let outside = window.is_some_and(|w| {
        ctx.input(|i| i.pointer.any_pressed())
            && ctx
                .pointer_interact_pos()
                .is_some_and(|pos| !w.response.rect.contains(pos))
    });
    if escape || outside {
        c.open = false;
    }
    chosen
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn letters_must_appear_in_order() {
        assert!(score("shmx", "Show Mixer").is_some());
        assert!(score("mixer", "Show Mixer").is_some());
        assert!(score("xm", "Show Mixer").is_none());
        assert!(score("zzz", "Show Mixer").is_none());
        assert!(score("MIX", "show mixer").is_some());
        assert_eq!(score("", "Anything"), Some(0));
        assert_eq!(score("  ", "Anything"), Some(0));
    }

    #[test]
    fn word_starts_and_runs_score_higher_and_shorter_wins() {
        // "mix" at the start of a word beats the same letters scattered.
        let word = score("mix", "Show Mixer").expect("matches");
        let scattered = score("mix", "Mute Imaginary Xylophone").expect("matches");
        assert!(word > scattered);
        // The same match in a shorter text scores higher.
        assert!(score("mix", "Mixer").expect("m") > score("mix", "Mixer Settings").expect("m"));
    }

    #[test]
    fn the_best_match_comes_first_and_greyed_entries_are_left_out() {
        let entries = [
            ("File", "Save"),
            ("View", "Show Mixer"),
            ("Window", "Mixer"),
            ("Mix", "Bounce"),
        ];
        let hits = rank("mixer", &entries, |_| true);
        assert_eq!(hits.first().map(|h| h.label), Some("Mixer"));
        assert_eq!(hits.len(), 2);
        let hits = rank("mixer", &entries, |label| label != "Mixer");
        assert_eq!(
            hits.iter().map(|h| h.label).collect::<Vec<_>>(),
            ["Show Mixer"]
        );
        // With nothing typed, everything that can run is listed, in menu order.
        let hits = rank("", &entries, |_| true);
        assert_eq!(
            hits.iter().map(|h| h.label).collect::<Vec<_>>(),
            ["Save", "Show Mixer", "Mixer", "Bounce"]
        );
    }

    #[test]
    fn the_choice_stays_inside_the_list() {
        assert_eq!(step(0, -1, 5), 0);
        assert_eq!(step(4, 1, 5), 4);
        assert_eq!(step(2, 1, 5), 3);
        assert_eq!(step(7, 0, 5), 4);
        assert_eq!(step(3, 1, 0), 0);
    }

    #[test]
    fn every_command_is_listed_once_with_its_menu_and_the_chartroom_is_not() {
        let all = commands();
        assert!(all.contains(&("View", "Show Mixer")));
        assert!(all.iter().all(|(_, l)| *l != "-" && *l != "Chartroom"));
        let mut labels: Vec<_> = all.iter().map(|(_, l)| *l).collect();
        let n = labels.len();
        labels.sort_unstable();
        labels.dedup();
        assert_eq!(n, labels.len(), "each name once");
    }

    #[test]
    fn typing_finds_a_command_that_the_menu_can_run_now() {
        let mut p = Project::demo();
        let mut s = crate::UiState::new();
        toggle(&mut s.chartroom);
        assert!(s.chartroom.open && s.chartroom.fresh);
        let hits = rank("show lib", &commands(), |l| menus::enabled(l, &p, &s));
        assert_eq!(hits.first().map(|h| h.label), Some("Show Library"));
        let was = s.show_library;
        menus::apply("Show Library", &mut p, &mut s);
        assert_ne!(s.show_library, was);
        // Opening it again starts from an empty field.
        s.chartroom.query = "old".into();
        toggle(&mut s.chartroom);
        toggle(&mut s.chartroom);
        assert!(s.chartroom.query.is_empty());
    }
}
