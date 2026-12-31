//! Window > Chartroom (Ctrl/Cmd+Shift+P): type a few letters of what you want to do and run it.
//!
//! Chartroom lists available menu commands, or all commands with unavailable rows clearly marked,
//! best match first, with each menu and shortcut. The
//! letters only have to appear in order (`shmx` finds Show Mixer); matches at the start of a
//! word and runs of letters score higher. Up and Down choose, Enter runs, Escape (or a click
//! outside) closes. Running goes through the same `menus::apply` as the menu bar, so a command
//! does exactly what its menu entry does.
use crate::i18n::tr;
use crate::menus;
use crate::model::Project;
use egui::{
    vec2, Align2, Color32, FontId, Key, Modifiers, RichText, ScrollArea, Sense, Stroke, TextEdit,
};

/// Rows shown at once; more are reached by scrolling.
const ROW_HEIGHT: f32 = 30.0;
const SIDEBAR: f32 = 142.0;
const WIDTH: f32 = 620.0;
const ACCENT: Color32 = Color32::from_rgb(0x84, 0xa9, 0xdf);
const INK: Color32 = crate::studio_panel::TEXT;
const MUTED: Color32 = crate::studio_panel::MUTED;

#[derive(Default)]
pub struct Chartroom {
    pub open: bool,
    query: String,
    /// The chosen row.
    at: usize,
    /// The window was just opened: the text field takes the keyboard.
    fresh: bool,
    show_unavailable: bool,
    category: Option<&'static str>,
    #[cfg(test)]
    rows: Vec<(&'static str, egui::Rect)>,
    #[cfg(test)]
    category_rows: Vec<(Option<&'static str>, egui::Rect)>,
    #[cfg(test)]
    run_rect: Option<egui::Rect>,
}

/// Window > Chartroom.
pub fn toggle(c: &mut Chartroom) {
    c.open = !c.open;
    if c.open {
        c.query.clear();
        c.category = None;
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
    available: bool,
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
    rank_with_unavailable(query, entries, can_run, false)
}

fn rank_with_unavailable(
    query: &str,
    entries: &[(&'static str, &'static str)],
    can_run: impl Fn(&str) -> bool,
    show_unavailable: bool,
) -> Vec<Hit> {
    let mut hits: Vec<Hit> = entries
        .iter()
        .filter_map(|&(menu, label)| {
            let available = can_run(label);
            if !available && !show_unavailable {
                return None;
            }
            // The shown text is the translated one; the English one matches too.
            let shown = score(query, tr(label));
            let plain = score(query, label);
            Some(Hit {
                label,
                menu,
                score: shown.max(plain)?,
                available,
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
    out.retain(|(_, label)| !matches!(*label, "Chartroom" | "-" | "Open Recent"));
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
    if let Some(label) = run.filter(|label| menus::enabled(label, p, s)) {
        s.chartroom.open = false;
        menus::apply(label, p, s);
    }
}

/// Keep keyboard navigation on runnable rows; unavailable entries are explanatory only.
fn move_choice(at: usize, delta: isize, hits: &[Hit]) -> usize {
    if hits.is_empty() {
        return 0;
    }
    let at = step(at, 0, hits.len());
    if !hits[at].available {
        return hits.iter().position(|h| h.available).unwrap_or(0);
    }
    let mut i = at;
    loop {
        let next = step(i, delta, hits.len());
        if next == i {
            return at;
        }
        if hits[next].available {
            return next;
        }
        i = next;
    }
}

fn command_path(hit: &Hit) -> String {
    let path = menus::MENUS
        .iter()
        .find(|(menu, _)| *menu == hit.menu)
        .and_then(|(_, items)| {
            items.iter().find(|item| {
                menus::submenu(item).is_some_and(|children| children.contains(&hit.label))
            })
        });
    path.map_or_else(
        || tr(hit.menu).to_owned(),
        |submenu| format!("{}  ›  {}", tr(hit.menu), tr(submenu)),
    )
}

fn category_row(ui: &mut egui::Ui, name: &str, count: usize, active: bool) -> egui::Response {
    let (r, response) = ui.allocate_exact_size(vec2(ui.available_width(), 23.0), Sense::click());
    let g = ui.painter_at(r);
    if active || response.hovered() {
        g.rect_filled(
            r.shrink(1.0),
            3.0,
            if active {
                Color32::from_rgb(0x37, 0x40, 0x4d)
            } else {
                Color32::from_gray(49)
            },
        );
    }
    if active {
        g.rect_filled(
            egui::Rect::from_min_size(r.left_top() + vec2(2.0, 3.0), vec2(2.0, 17.0)),
            1.0,
            ACCENT,
        );
    }
    let count = count.to_string();
    let font = FontId::proportional(12.5);
    let count_font = FontId::monospace(11.0);
    let count_width = g
        .layout_no_wrap(count.clone(), count_font.clone(), MUTED)
        .size()
        .x;
    let label = crate::mixer::elide(&g, name, &font, (r.width() - count_width - 20.0).max(0.0));
    g.text(
        r.left_center() + vec2(9.0, 0.0),
        Align2::LEFT_CENTER,
        label,
        font,
        if active { INK } else { MUTED },
    );
    g.text(
        r.right_center() - vec2(7.0, 0.0),
        Align2::RIGHT_CENTER,
        count,
        count_font,
        if active { ACCENT } else { MUTED },
    );
    response.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, active, name));
    response
}

fn category_filters(ui: &mut egui::Ui, c: &mut Chartroom, hits: &[Hit], wide: bool) -> bool {
    let before = c.category;
    let categories = std::iter::once(None).chain(menus::MENUS.iter().map(|(menu, _)| Some(*menu)));
    let count = |category: Option<&str>| {
        hits.iter()
            .filter(|h| category.is_none_or(|menu| menu == h.menu))
            .count()
    };
    if wide {
        ui.spacing_mut().item_spacing.y = 2.0;
        ui.label(RichText::new(tr("Menu")).small().strong().color(MUTED));
        for category in categories {
            let name = category.map_or_else(|| tr("All"), tr);
            let r = category_row(ui, name, count(category), c.category == category);
            #[cfg(test)]
            c.category_rows.push((category, r.rect));
            if r.clicked() {
                c.category = category;
            }
        }
    } else {
        egui::ComboBox::from_id_salt("chartroom_categories")
            .selected_text(c.category.map_or_else(|| tr("All"), tr))
            .show_ui(ui, |ui| {
                for category in categories {
                    let name = category.map_or_else(|| tr("All"), tr);
                    ui.selectable_value(
                        &mut c.category,
                        category,
                        format!("{name} ({})", count(category)),
                    );
                }
            });
    }
    if before != c.category {
        ui.ctx()
            .memory_mut(|memory| memory.request_focus(egui::Id::unique("chartroom_search")));
        true
    } else {
        false
    }
}

fn command_row(
    ui: &mut egui::Ui,
    hit: &Hit,
    chosen: bool,
    checked: bool,
    shortcut: Option<String>,
    show_menu: bool,
) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(
        vec2(ui.available_width(), ROW_HEIGHT),
        if hit.available {
            Sense::click()
        } else {
            Sense::hover()
        },
    );
    let g = ui.painter_at(rect);
    if chosen || (hit.available && response.hovered()) {
        g.rect_filled(
            rect.shrink(1.0),
            3.0,
            if chosen {
                Color32::from_rgb(0x3b, 0x42, 0x4d)
            } else {
                Color32::from_gray(48)
            },
        );
        if chosen {
            g.rect_filled(
                egui::Rect::from_min_size(
                    rect.left_top() + vec2(2.0, 3.0),
                    vec2(2.0, ROW_HEIGHT - 6.0),
                ),
                1.0,
                ACCENT,
            );
        }
    } else {
        g.line_segment(
            [
                rect.left_bottom() + vec2(8.0, -0.5),
                rect.right_bottom() + vec2(-8.0, -0.5),
            ],
            Stroke::new(1.0, Color32::from_gray(42)),
        );
    }
    if checked && hit.available {
        g.text(
            egui::pos2(rect.left() + 13.0, rect.center().y),
            Align2::CENTER_CENTER,
            "✓",
            FontId::proportional(12.0),
            ACCENT,
        );
    }
    let badge_font = FontId::monospace(11.0);
    let badge = if !hit.available {
        Some(tr("Unavailable").to_owned())
    } else {
        shortcut
    };
    let badge_width = badge
        .as_ref()
        .map_or(0.0, |text| {
            g.layout_no_wrap(text.clone(), badge_font.clone(), MUTED)
                .size()
                .x
                + 14.0
        })
        .min(rect.width() * 0.42);
    if let Some(badge) = badge {
        let r = egui::Rect::from_center_size(
            egui::pos2(rect.right() - 7.0 - badge_width * 0.5, rect.center().y),
            vec2(badge_width, 20.0),
        );
        g.rect_filled(r, 4.0, Color32::from_gray(35));
        g.rect_stroke(
            r,
            4.0,
            Stroke::new(1.0, Color32::from_gray(76)),
            egui::StrokeKind::Inside,
        );
        let text = crate::mixer::elide(&g, &badge, &badge_font, (r.width() - 8.0).max(0.0));
        g.text(r.center(), Align2::CENTER_CENTER, text, badge_font, MUTED);
    }
    let left = rect.left() + 24.0;
    let mut room = (rect.right() - left - badge_width - 15.0).max(0.0);
    if show_menu && room > 195.0 {
        let menu_font = FontId::proportional(11.0);
        let menu_width = g
            .layout_no_wrap(tr(hit.menu).to_owned(), menu_font.clone(), MUTED)
            .size()
            .x
            .min(room * 0.32);
        let menu = crate::mixer::elide(&g, tr(hit.menu), &menu_font, menu_width);
        g.text(
            egui::pos2(left + room, rect.center().y),
            Align2::RIGHT_CENTER,
            menu,
            menu_font,
            MUTED,
        );
        room -= menu_width + 12.0;
    }
    let font = FontId::proportional(13.5);
    let title = crate::mixer::elide(&g, tr(hit.label), &font, room);
    g.text(
        egui::pos2(left, rect.center().y),
        Align2::LEFT_CENTER,
        title,
        font,
        if hit.available { INK } else { MUTED },
    );
    response.widget_info(|| {
        egui::WidgetInfo::selected(egui::Role::Button, hit.available, chosen, tr(hit.label))
    });
    response.on_hover_text(format!("{}  ›  {}", command_path(hit), tr(hit.label)))
}

fn search_box(ui: &mut egui::Ui, c: &mut Chartroom) -> bool {
    let id = egui::Id::unique("chartroom_search");
    let focused = ui.memory(|m| m.has_focus(id)) || c.fresh;
    let mut changed = false;
    egui::Frame::new()
        .fill(crate::studio_panel::WELL)
        .stroke(Stroke::new(
            1.0,
            if focused {
                ACCENT.gamma_multiply(0.8)
            } else {
                crate::studio_panel::EDGE
            },
        ))
        .corner_radius(5)
        .inner_margin(egui::Margin::symmetric(8, 3))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                let (r, icon) = ui.allocate_exact_size(vec2(17.0, 24.0), Sense::click());
                let g = ui.painter_at(r);
                let centre = r.center() - vec2(1.5, 1.5);
                let colour = if focused { ACCENT } else { MUTED };
                g.circle_stroke(centre, 4.8, Stroke::new(1.5, colour));
                g.line_segment(
                    [centre + vec2(3.7, 3.7), centre + vec2(8.0, 8.0)],
                    Stroke::new(1.5, colour),
                );
                let width = (ui.available_width() - 28.0).max(40.0);
                let field = ui.add(
                    TextEdit::singleline(&mut c.query)
                        .id(id)
                        .hint_text(tr("Type a command…"))
                        .desired_width(width)
                        .frame(egui::Frame::NONE)
                        .font(FontId::proportional(15.0)),
                );
                if c.fresh || icon.clicked() {
                    field.request_focus();
                    c.fresh = false;
                }
                changed |= field.changed();
                if !c.query.is_empty() && ui.small_button("×").on_hover_text(tr("Clear")).clicked()
                {
                    c.query.clear();
                    field.request_focus();
                    changed = true;
                }
            });
        });
    changed
}

#[derive(Clone, Copy)]
struct Navigation {
    down: bool,
    up: bool,
    enter: bool,
    moved: bool,
    reset: bool,
    height: f32,
}

fn results_panel(
    ui: &mut egui::Ui,
    c: &mut Chartroom,
    hits: &[Hit],
    p: &Project,
    s: &crate::UiState,
    nav: Navigation,
) -> Option<&'static str> {
    if nav.reset {
        c.at = 0;
    }
    c.at = move_choice(c.at, 0, hits);
    if nav.down {
        c.at = move_choice(c.at, 1, hits);
    }
    if nav.up {
        c.at = move_choice(c.at, -1, hits);
    }
    let mut chosen = if nav.enter {
        hits.get(c.at).filter(|h| h.available).map(|h| h.label)
    } else {
        None
    };
    ui.horizontal(|ui| {
        ui.label(RichText::new(tr("Commands")).strong().color(INK));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label(
                RichText::new(hits.len().to_string())
                    .monospace()
                    .color(MUTED),
            );
        });
    });
    let grouped = c.query.trim().is_empty() && c.category.is_none();
    if hits.is_empty() {
        ui.label(RichText::new(tr("No results")).color(MUTED));
    }
    ui.spacing_mut().item_spacing.y = 0.0;
    ScrollArea::vertical()
        .id_salt("chartroom_results")
        .max_height(nav.height)
        .auto_shrink([false, false])
        .show(ui, |ui| {
            let mut last_menu = None;
            for (i, hit) in hits.iter().enumerate() {
                if grouped && last_menu != Some(hit.menu) {
                    ui.add_space(5.0);
                    ui.label(RichText::new(tr(hit.menu)).small().strong().color(MUTED));
                    last_menu = Some(hit.menu);
                }
                let response = command_row(
                    ui,
                    hit,
                    i == c.at,
                    menus::checked(hit.label, p, s),
                    menus::menu_key_hint(ui.ctx(), hit.label, Some(&s.key_commands)),
                    !grouped && c.category.is_none(),
                );
                #[cfg(test)]
                c.rows.push((hit.label, response.rect));
                if i == c.at && (nav.down || nav.up || nav.reset) {
                    ui.scroll_to_rect(response.rect, None);
                }
                if hit.available && response.hovered() && nav.moved {
                    c.at = i;
                }
                if hit.available && response.clicked() {
                    chosen = Some(hit.label);
                }
            }
        });
    chosen
}

fn selected_detail(
    ui: &mut egui::Ui,
    c: &mut Chartroom,
    hit: Option<&Hit>,
    s: &crate::UiState,
) -> Option<&'static str> {
    let mut chosen = None;
    egui::Frame::new()
        .fill(Color32::from_gray(43))
        .stroke(Stroke::new(1.0, crate::studio_panel::EDGE))
        .corner_radius(4)
        .inner_margin(egui::Margin::symmetric(10, 7))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.horizontal(|ui| {
                let ready = hit.is_some_and(|h| h.available);
                let width = (ui.available_width() - 100.0).max(60.0);
                ui.allocate_ui_with_layout(
                    vec2(width, 45.0),
                    egui::Layout::top_down(egui::Align::Min),
                    |ui| {
                        ui.set_width(width);
                        let font = FontId::proportional(14.0);
                        if let Some(h) = hit {
                            let title = crate::mixer::elide(
                                ui.painter(),
                                tr(h.label),
                                &font,
                                ui.available_width(),
                            );
                            ui.label(RichText::new(title).size(14.0).strong().color(INK));
                            let key =
                                menus::menu_key_hint(ui.ctx(), h.label, Some(&s.key_commands));
                            let info = format!(
                                "{}  ·  {}",
                                command_path(h),
                                if ready {
                                    tr("Available")
                                } else {
                                    tr("Unavailable")
                                }
                            );
                            let detail_font = FontId::proportional(11.5);
                            ui.label(
                                RichText::new(crate::mixer::elide(
                                    ui.painter(),
                                    &info,
                                    &detail_font,
                                    ui.available_width(),
                                ))
                                .small()
                                .color(MUTED),
                            )
                            .on_hover_text(info);
                            if let Some(key) = key {
                                ui.label(RichText::new(key).small().monospace().color(ACCENT));
                            }
                        } else {
                            ui.label(RichText::new(tr("No results")).color(MUTED));
                        }
                    },
                );
                let run = ui.add_enabled(
                    ready,
                    egui::Button::new(RichText::new(tr("Run")).strong())
                        .min_size(vec2(78.0, 31.0))
                        .fill(Color32::from_rgb(0x3b, 0x58, 0x78)),
                );
                #[cfg(test)]
                {
                    c.run_rect = Some(run.rect);
                }
                if run.clicked() {
                    chosen = hit.filter(|h| h.available).map(|h| h.label);
                }
            });
        });
    // The test-only rectangle is collected during real rendering.
    let _ = c;
    chosen
}

/// Draw a compact command console. A category filter restricts the result list, while the
/// selected command's actual menu path, shortcut and run availability stay visible below.
fn draw(
    ctx: &egui::Context,
    c: &mut Chartroom,
    p: &Project,
    s: &crate::UiState,
) -> Option<&'static str> {
    let (down, up, enter, escape) = ctx.input_mut(|i| {
        (
            i.consume_key(Modifiers::NONE, Key::ArrowDown),
            i.consume_key(Modifiers::NONE, Key::ArrowUp),
            i.consume_key(Modifiers::NONE, Key::Enter),
            i.consume_key(Modifiers::NONE, Key::Escape),
        )
    });
    let screen = ctx.content_rect();
    let width = WIDTH.min((screen.width() - 42.0).max(210.0));
    // A compact viewport has an extra category selector above the list. Reserve
    // sufficient room for the header, search, footer and Run button so the window
    // does not move on the pointer's first hover while egui settles its size.
    let overhead = if width >= 470.0 { 245.0 } else { 335.0 };
    let height = (screen.height() - overhead).clamp(85.0, 250.0);
    let mut chosen = None;
    #[cfg(test)]
    {
        c.rows.clear();
        c.category_rows.clear();
        c.run_rect = None;
    }
    let moved = ctx.input(|i| i.pointer.delta() != egui::Vec2::ZERO);
    let window = egui::Window::new("chartroom")
        .title_bar(false)
        .resizable(false)
        .collapsible(false)
        .anchor(Align2::CENTER_TOP, [0.0, 28.0])
        .default_width(width)
        .frame(crate::studio_panel::frame(ACCENT))
        .show(ctx, |ui| {
            crate::studio_panel::style(ui, ACCENT);
            ui.set_width(width);
            ui.spacing_mut().item_spacing = vec2(6.0, 5.0);
            crate::studio_panel::window_header(ui, tr("Chartroom"), tr("Command palette"), ACCENT);
            let query_changed = search_box(ui, c);
            let filter_changed = ui
                .checkbox(&mut c.show_unavailable, tr("Show unavailable"))
                .changed();
            let all = commands();
            let hits = if c.show_unavailable {
                rank_with_unavailable(&c.query, &all, |label| menus::enabled(label, p, s), true)
            } else {
                rank(&c.query, &all, |label| menus::enabled(label, p, s))
            };
            let mut visible = Vec::new();
            let wide = width >= 470.0;
            crate::studio_panel::card().show(ui, |ui| {
                let mut category_changed = false;
                if wide {
                    ui.horizontal_top(|ui| {
                        ui.allocate_ui_with_layout(
                            vec2(SIDEBAR, height + 20.0),
                            egui::Layout::top_down(egui::Align::Min),
                            |ui| {
                                ui.set_width(SIDEBAR);
                                ScrollArea::vertical()
                                    .id_salt("chartroom_menu_filters")
                                    .max_height(height + 20.0)
                                    .auto_shrink([false, false])
                                    .show(ui, |ui| {
                                        category_changed = category_filters(ui, c, &hits, true);
                                    });
                            },
                        );
                        let (divider, _) =
                            ui.allocate_exact_size(vec2(1.0, height + 20.0), Sense::hover());
                        ui.painter().line_segment(
                            [divider.center_top(), divider.center_bottom()],
                            Stroke::new(1.0, crate::studio_panel::EDGE),
                        );
                        visible = hits
                            .iter()
                            .filter(|h| c.category.is_none_or(|menu| menu == h.menu))
                            .cloned()
                            .collect();
                        let available_width = ui.available_width();
                        ui.allocate_ui_with_layout(
                            vec2(available_width, height + 20.0),
                            egui::Layout::top_down(egui::Align::Min),
                            |ui| {
                                ui.set_width(available_width);
                                chosen = results_panel(
                                    ui,
                                    c,
                                    &visible,
                                    p,
                                    s,
                                    Navigation {
                                        down,
                                        up,
                                        enter,
                                        moved,
                                        reset: query_changed || filter_changed || category_changed,
                                        height,
                                    },
                                );
                            },
                        );
                    });
                } else {
                    category_changed = category_filters(ui, c, &hits, false);
                    visible = hits
                        .iter()
                        .filter(|h| c.category.is_none_or(|menu| menu == h.menu))
                        .cloned()
                        .collect();
                    chosen = results_panel(
                        ui,
                        c,
                        &visible,
                        p,
                        s,
                        Navigation {
                            down,
                            up,
                            enter,
                            moved,
                            reset: query_changed || filter_changed || category_changed,
                            height: (height - 24.0).max(80.0),
                        },
                    );
                }
            });
            if let Some(run) = selected_detail(ui, c, visible.get(c.at), s) {
                chosen = Some(run);
            }
            ui.label(
                RichText::new(tr("Arrow keys Navigate · Enter Run · Esc Close"))
                    .small()
                    .color(MUTED),
            );
        });
    let close = window.as_ref().is_some_and(|w| w.response.should_close());
    let outside = window.is_some_and(|w| {
        ctx.input(|i| i.pointer.any_pressed())
            && ctx
                .pointer_interact_pos()
                .is_some_and(|pos| !w.response.rect.contains(pos))
    });
    if escape || outside || close {
        c.open = false;
        return None;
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
    #[test]
    fn actual_console_typing_and_enter_runs_current_search() {
        use crate::ui_test::Harness;
        let mut p = Project::demo();
        let mut s = crate::UiState::new();
        let initial = s.show_library;
        toggle(&mut s.chartroom);
        let mut h = Harness::new(920.0, 750.0);
        h.settle(|ui| show(ui.ctx(), &mut p, &mut s));
        h.frame(vec![egui::Event::Text("show lib".into())], |ui| {
            show(ui.ctx(), &mut p, &mut s)
        });
        assert_eq!(s.chartroom.query, "show lib");
        assert!(s
            .chartroom
            .rows
            .iter()
            .any(|(label, _)| *label == "Show Library"));
        h.frame(
            vec![egui::Event::Key {
                key: Key::Enter,
                physical_key: Some(Key::Enter),
                pressed: true,
                repeat: false,
                modifiers: Modifiers::NONE,
            }],
            |ui| show(ui.ctx(), &mut p, &mut s),
        );
        assert_eq!(s.show_library, !initial);
        assert!(!s.chartroom.open);
    }

    #[test]
    fn actual_disabled_row_does_not_run_on_click_and_keyboard_skips_it() {
        use crate::ui_test::Harness;
        let mut p = Project::empty();
        let mut s = crate::UiState::new();
        toggle(&mut s.chartroom);
        s.chartroom.query = "undo".into();
        s.chartroom.show_unavailable = true;
        let mut h = Harness::new(480.0, 520.0);
        h.settle(|ui| show(ui.ctx(), &mut p, &mut s));
        assert!(!menus::enabled("Undo", &p, &s));
        let rect = s
            .chartroom
            .rows
            .iter()
            .find(|(label, _)| *label == "Undo")
            .unwrap()
            .1;
        h.click(rect.center(), |ui| show(ui.ctx(), &mut p, &mut s));
        assert!(s.chartroom.open);
        assert!(s.undo_cmd.is_none());
        let hits = rank_with_unavailable(
            "",
            &[("File", "Save"), ("Edit", "Undo"), ("View", "Show Mixer")],
            |label| label != "Undo",
            true,
        );
        assert_eq!(move_choice(0, 1, &hits), 2);
        assert_eq!(move_choice(2, -1, &hits), 0);
        h.frame(
            vec![egui::Event::Key {
                key: Key::Escape,
                physical_key: Some(Key::Escape),
                pressed: true,
                repeat: false,
                modifiers: Modifiers::NONE,
            }],
            |ui| show(ui.ctx(), &mut p, &mut s),
        );
        assert!(!s.chartroom.open);
    }
    #[test]
    fn actual_category_filter_and_run_button_execute_the_selected_command() {
        use crate::ui_test::Harness;
        let mut p = Project::demo();
        let mut s = crate::UiState::new();
        let initial = s.show_library;
        toggle(&mut s.chartroom);
        let mut h = Harness::new(920.0, 750.0);
        h.settle(|ui| show(ui.ctx(), &mut p, &mut s));
        let view = s
            .chartroom
            .category_rows
            .iter()
            .find(|(menu, _)| *menu == Some("View"))
            .unwrap()
            .1;
        h.click(view.center(), |ui| show(ui.ctx(), &mut p, &mut s));
        assert_eq!(s.chartroom.category, Some("View"));
        assert!(!s.chartroom.rows.is_empty());
        assert!(s
            .chartroom
            .rows
            .iter()
            .all(|(label, _)| commands().contains(&("View", *label))));
        h.frame(vec![egui::Event::Text("show lib".into())], |ui| {
            show(ui.ctx(), &mut p, &mut s)
        });
        assert_eq!(s.chartroom.query, "show lib");
        assert_eq!(
            s.chartroom.rows.get(s.chartroom.at).unwrap().0,
            "Show Library"
        );
        let run = s.chartroom.run_rect.unwrap();
        h.click(run.center(), |ui| show(ui.ctx(), &mut p, &mut s));
        assert!(!s.chartroom.open);
        assert_ne!(s.show_library, initial);
    }

    #[test]
    fn unavailable_selected_command_cannot_run_from_detail_button() {
        use crate::ui_test::Harness;
        let mut p = Project::empty();
        let mut s = crate::UiState::new();
        toggle(&mut s.chartroom);
        s.chartroom.query = "delete".into();
        s.chartroom.show_unavailable = true;
        s.picker_busy = true;
        let mut h = Harness::new(920.0, 720.0);
        h.settle(|ui| show(ui.ctx(), &mut p, &mut s));
        assert!(s.chartroom.open);
        assert!(!s.chartroom.rows.is_empty());
        assert!(s
            .chartroom
            .rows
            .iter()
            .all(|(label, _)| !menus::enabled(label, &p, &s)));
        let run = s.chartroom.run_rect.unwrap();
        h.click(run.center(), |ui| show(ui.ctx(), &mut p, &mut s));
        assert!(s.chartroom.open && s.file_cmd.is_none());
    }
}
