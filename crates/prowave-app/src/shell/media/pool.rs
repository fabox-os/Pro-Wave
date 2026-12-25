//! Project Audio, as Logic's Project Audio Browser: its menus, the files of the project by
//! group with their regions under them, and the preview's level.

use std::path::PathBuf;
use std::rc::Rc;

use gpui::{
    div, AnyElement, App, ClickEvent, Context, Div, Entity, IntoElement, ParentElement,
    SharedString, StatefulInteractiveElement, Styled, Window,
};
use prowave_document::i18n::{tr, trf};
use prowave_studio::project_audio::ops::{self, FileRow};
use prowave_studio::project_audio::Request;
use prowave_studio::session::Session;
use prowave_ui_kit::{
    dp, virtual_list, Anchoring, Button, ButtonLook, DpStyled, Icon, MenuButton, MenuEntry,
    MenuSpec, Metrics, Target, Theme,
};

use crate::shell::browse::{footer, pane_row};
use crate::shell::choices::say;
use crate::shell::panel_view::ShellPanel;
use crate::shell::{Look, Shell};

/// One line of the list.
enum Line {
    Group(SharedString),
    File {
        row: FileRow,
        shown: bool,
    },
    Region {
        track: usize,
        region: usize,
        text: SharedString,
    },
}

/// The window's menus, as Logic names them.
#[derive(Clone, Copy)]
enum PoolMenu {
    File,
    Edit,
    View,
}

impl PoolMenu {
    /// The entries, `None` where a line goes.
    fn entries(self) -> &'static [Option<&'static str>] {
        match self {
            PoolMenu::File => &[
                Some("Add Audio File"),
                Some("Add Region"),
                None,
                Some("Backup Files"),
                Some("Copy/Convert Files"),
                Some("Optimize Files"),
                None,
                Some("Delete Files"),
                None,
                Some("Import Region Information"),
                Some("Export Region Information"),
            ],
            PoolMenu::Edit => &[Some("Select Unused"), Some("Create Group")],
            PoolMenu::View => &[Some("Show All Regions"), Some("Hide All Regions")],
        }
    }
}

/// Does the entry `name` of one of the window's menus.
fn run(session: &mut Session, name: &str) {
    let (p, s) = (&mut session.project, &mut session.ui);
    let ask = |s: &mut prowave_studio::ViewState, request| {
        s.browser.project_audio.request = Some(request);
    };
    match name {
        "Add Audio File" => ask(s, Request::Add),
        "Backup Files" => ask(s, Request::Backup),
        "Copy/Convert Files" => ask(s, Request::CopyConvert),
        "Import Region Information" => ask(s, Request::ImportInfo),
        "Export Region Information" => ask(s, Request::ExportInfo),
        "Add Region" => ops::add_region(p, s),
        "Delete Files" => ops::delete(p, s),
        "Optimize Files" => ops::optimize(p, s),
        "Select Unused" => ops::select_unused(p, &mut s.browser.project_audio),
        "Create Group" => ops::create_group(p, s),
        "Show All Regions" => {
            s.browser.project_audio.expanded = ops::files(p).into_iter().map(|f| f.path).collect();
        }
        "Hide All Regions" => s.browser.project_audio.expanded.clear(),
        _ => {}
    }
}

impl Shell {
    fn open_pool_menu(
        &mut self,
        menu: PoolMenu,
        target: Target,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let entries = menu
            .entries()
            .iter()
            .enumerate()
            .map(|(i, entry)| match entry {
                Some(name) => MenuEntry::item(i.to_string(), say(name)),
                None => MenuEntry::Separator,
            })
            .collect();
        let spec = MenuSpec::new(entries, Anchoring::Below(target));
        self.show(
            spec,
            move |shell, id, window, cx| {
                let chosen = id.parse::<usize>().ok();
                if let Some(Some(name)) = chosen.and_then(|i| menu.entries().get(i)) {
                    run(&mut shell.session, name);
                    shell.acted(window, cx);
                }
            },
            window,
            cx,
        );
    }

    /// A click on a file's name; Command or Shift adds to or takes from the selection.
    fn choose_file(&mut self, path: PathBuf, add: bool, cx: &mut Context<Self>) {
        let view = &mut self.session.ui.browser.project_audio;
        if add {
            if view.selected.contains(&path) {
                view.selected.retain(|x| *x != path);
            } else {
                view.selected.push(path);
            }
        } else {
            view.selected = vec![path];
        }
        cx.notify();
    }
}

fn lines(look: &Look) -> Vec<Line> {
    let p = look.project();
    let view = &look.view().browser.project_audio;
    let mut out = Vec::new();
    let mut group = 0;
    for row in ops::files(p) {
        if row.group != group {
            group = row.group;
            let name = usize::from(group)
                .checked_sub(1)
                .and_then(|i| p.extras.audio_pool.groups.get(i));
            out.push(Line::Group(
                name.map_or_else(Default::default, |n| n.clone().into()),
            ));
        }
        let shown = view.expanded.contains(&row.path);
        let regions: Vec<(usize, usize)> = if shown {
            row.regions.clone()
        } else {
            Vec::new()
        };
        out.push(Line::File { row, shown });
        for (track, region) in regions {
            let found = p.tracks.get(track).and_then(|t| t.regions.get(region));
            if let Some(r) = found {
                let text = trf("{} · bar {}", &[&r.name, &r.start_bar.floor()]).into();
                out.push(Line::Region {
                    track,
                    region,
                    text,
                });
            }
        }
    }
    out
}

fn line(shell: &Entity<Shell>, i: usize, line: &Line, cx: &App) -> AnyElement {
    let theme = *cx.global::<Theme>();
    let h = cx.global::<Metrics>().browser_row_h;
    match line {
        Line::Group(name) => pane_row(("group", i), format!("pool:{i}"), h, None, theme)
            .text_color(theme.text_dim)
            .child(name.clone())
            .into_any_element(),
        Line::File { row, shown } => file_line(shell, i, row, *shown, h, theme, cx),
        Line::Region {
            track,
            region,
            text,
        } => {
            let shell = shell.clone();
            let (track, region) = (*track, *region);
            pane_row(("region", i), format!("pool:{i}"), h, None, theme)
                .pl(dp(52.0))
                .text_color(theme.focus_line)
                .child(text.clone())
                .on_click(move |_, _, cx| {
                    shell.update(cx, |shell, cx| {
                        shell.session.ui.tracks.select_only(track, region);
                        cx.notify();
                    });
                })
                .into_any_element()
        }
    }
}

fn file_line(
    shell: &Entity<Shell>,
    i: usize,
    row: &FileRow,
    shown: bool,
    h: f32,
    theme: Theme,
    cx: &App,
) -> AnyElement {
    let view = &shell.read(cx).session().ui.browser.project_audio;
    let selected = view.selected.contains(&row.path);
    let path = row.path.clone();
    let (folded, heard) = (path.clone(), path.clone());
    let (fold_shell, hear_shell, pick_shell) = (shell.clone(), shell.clone(), shell.clone());
    let fold = Button::new(SharedString::from(format!("pool-fold:{i}")))
        .look(ButtonLook::Plain)
        .width(16.0)
        .icon(
            if shown {
                Icon::ChevronDown
            } else {
                Icon::ChevronRight
            },
            9.0,
        )
        .label(say("Show Regions"))
        .on_click(move |_, cx| {
            fold_shell.update(cx, |shell, cx| {
                let view = &mut shell.session.ui.browser.project_audio;
                if !view.expanded.remove(&folded) {
                    view.expanded.insert(folded.clone());
                }
                cx.notify();
            });
        });
    let hear = Button::new(SharedString::from(format!("pool-play:{i}")))
        .look(ButtonLook::Plain)
        .width(18.0)
        .icon(Icon::Speaker, 11.0)
        .label(say("Play"))
        .on_click(move |window, cx| {
            hear_shell.update(cx, |shell, cx| {
                shell.session.ui.browser.preview.toggle_from_editor(&heard);
                shell.tick(window, cx);
            });
        });
    pane_row(
        ("pool-file", i),
        format!("pool:{i}"),
        h,
        selected.then_some(theme.row_selected),
        theme,
    )
    .child(fold)
    .child(hear)
    .child(
        div()
            .flex_1()
            .min_w_0()
            .overflow_hidden()
            .text_ellipsis()
            .child(SharedString::from(row.name.clone())),
    )
    .children(
        row.unused()
            .then(|| div().text_color(theme.text_dim).child(tr("unused"))),
    )
    .on_click(move |event: &ClickEvent, _, cx| {
        let held = event.modifiers();
        let add = held.secondary(cx) || held.shift;
        let path = path.clone();
        pick_shell.update(cx, |shell, cx| shell.choose_file(path, add, cx));
    })
    .into_any_element()
}

fn menus(look: &Look) -> Div {
    let button = |id: &'static str, title: &str, menu: PoolMenu| {
        let shell = look.shell.clone();
        MenuButton::pull_down(id, say(title)).on_open(move |target, window, cx| {
            shell.update(cx, |shell, cx| {
                shell.open_pool_menu(menu, target, window, cx);
            });
        })
    };
    div()
        .flex()
        .flex_shrink_0()
        .gap(dp(4.0))
        .p(dp(8.0))
        .child(button("pool-audio-file", "Audio File", PoolMenu::File))
        .child(button("pool-edit", "Edit", PoolMenu::Edit))
        .child(button("pool-view", "View", PoolMenu::View))
}

pub(in crate::shell) fn content(look: &Look, panel: &ShellPanel) -> Div {
    let t = look.theme;
    let lines = Rc::new(lines(look));
    let count = lines.len();
    let shell = look.shell.clone();
    let list: AnyElement = if count == 0 {
        div()
            .p(dp(12.0))
            .text_color(t.text_dim)
            .child(say("No audio files yet"))
            .into_any_element()
    } else {
        virtual_list("pool-list", count, &panel.rows, move |range, _, cx| {
            range
                .filter_map(|i| Some(line(&shell, i, lines.get(i)?, cx)))
                .collect()
        })
        .into_any_element()
    };
    div()
        .flex()
        .flex_col()
        .size_full()
        .bg(t.browser_head)
        .child(menus(look))
        .child(
            div()
                .flex_1()
                .min_h_0()
                .bg(t.browser_list)
                .border_t_dp(1.0)
                .border_color(t.split)
                .child(list),
        )
        .child(footer(look, SharedString::default()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_entry_of_the_menus_is_carried_out() {
        for menu in [PoolMenu::File, PoolMenu::Edit, PoolMenu::View] {
            for name in menu.entries().iter().flatten() {
                let mut session = crate::scenes::session();
                session.ui.browser.project_audio.expanded = [PathBuf::from("/nowhere.wav")].into();
                let before = format!(
                    "{:?} {:?} {:?}",
                    session.ui.browser.project_audio.request,
                    session.ui.status,
                    session.ui.browser.project_audio.expanded
                );
                run(&mut session, name);
                let after = format!(
                    "{:?} {:?} {:?}",
                    session.ui.browser.project_audio.request,
                    session.ui.status,
                    session.ui.browser.project_audio.expanded
                );
                // Select Unused finds none in a project without sound.
                assert!(before != after || *name == "Select Unused", "{name}");
            }
        }
    }
}
