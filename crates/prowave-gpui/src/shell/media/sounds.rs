//! File > Open in Sound Library Manager: the drum kits and project templates Pro Wave keeps,
//! with their sizes, to install, show in the file manager or remove.

use std::rc::Rc;

use gpui::{
    div, AnyElement, App, Context, Div, Entity, InteractiveElement, IntoElement, ParentElement,
    SharedString, Styled, Window,
};
use prowave_document::i18n::tr;
use prowave_studio::file_dialog::{FileDialogSpec, Picker};
use prowave_studio::sound_library::{self, Library};
use prowave_ui_kit::{dp, virtual_list, Button, DpStyled, Metrics, Theme};

use crate::shell::choices::say;
use crate::shell::panel_view::ShellPanel;
use crate::shell::{Look, Shell};

/// One line of the list.
enum Line {
    Heading(usize),
    Empty,
    Item {
        group: usize,
        item: usize,
        name: SharedString,
        size: SharedString,
    },
}

fn lines(w: &Library) -> Vec<Line> {
    let mut out = Vec::new();
    for (g, group) in w.groups.iter().enumerate() {
        out.push(Line::Heading(g));
        if group.items.is_empty() {
            out.push(Line::Empty);
        }
        out.extend(group.items.iter().enumerate().map(|(i, item)| {
            let mb = item.bytes as f64 / f64::from(1 << 20);
            Line::Item {
                group: g,
                item: i,
                name: sound_library::name_of(&item.path).into(),
                size: format!("{mb:.1} MB").into(),
            }
        }));
    }
    out
}

impl Shell {
    /// Install Drum Kit…: the archive chosen is unpacked on a thread.
    fn install_kit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let spec = FileDialogSpec::new(Picker::OpenFile)
            .title(tr("Install Drum Kit"))
            .filter(tr("Hydrogen Drum Kit"), &["h2drumkit"]);
        self.pick_then(spec, window, cx, |shell, archive, window, cx| {
            let Some(into) = sound_library::kits_folder(&shell.session.ui) else {
                let why = tr("No settings folder to keep drum kits in.").to_string();
                sound_library::installed(&mut shell.session.ui, Err(why));
                return;
            };
            let unpack = cx.background_executor().spawn(async move {
                prowave_document::hydrogen_archive::unpack(&archive, &into).map(|_| ())
            });
            cx.spawn_in(window, async move |shell, cx| {
                let done = unpack.await;
                // The window may be gone.
                let _ = shell.update_in(cx, |shell, window, cx| {
                    sound_library::installed(&mut shell.session.ui, done);
                    shell.acted(window, cx);
                });
            })
            .detach();
        });
    }

    fn reveal_item(&mut self, group: usize, item: usize, cx: &mut Context<Self>) {
        let ui = &mut self.session.ui;
        let path = ui
            .file_menu
            .library
            .window
            .as_ref()
            .and_then(|w| w.groups.get(group)?.items.get(item))
            .map(|i| i.path.clone());
        if let Some(path) = path {
            if let Err(e) = prowave_studio::file_commands::reveal(&path) {
                ui.status = Some(e.to_string());
            }
        }
        cx.notify();
    }
}

fn line(shell: &Entity<Shell>, i: usize, line: &Line, cx: &App) -> AnyElement {
    let theme = *cx.global::<Theme>();
    let h = cx.global::<Metrics>().browser_row_h + 4.0;
    let row = div()
        .debug_selector(move || format!("sounds:{i}"))
        .flex()
        .w_full()
        .items_center()
        .gap(dp(10.0))
        .h(dp(h))
        .px(dp(8.0))
        .whitespace_nowrap();
    match line {
        Line::Heading(g) => row
            .text_size(dp(13.0))
            .child(SharedString::from(sound_library::title(*g)))
            .into_any_element(),
        Line::Empty => row
            .text_color(theme.text_dim)
            .child(say("Nothing installed."))
            .into_any_element(),
        Line::Item {
            group,
            item,
            name,
            size,
        } => {
            let (group, item) = (*group, *item);
            let (show, ask) = (shell.clone(), shell.clone());
            let reveal = Button::new(SharedString::from(format!("sounds-show:{i}")))
                .text(tr("Show in File Manager"))
                .min_width(130.0)
                .on_click(move |_, cx| {
                    show.update(cx, |shell, cx| shell.reveal_item(group, item, cx));
                });
            let delete = Button::new(SharedString::from(format!("sounds-delete:{i}")))
                .text(tr("Delete…"))
                .min_width(70.0)
                .on_click(move |_, cx| {
                    ask.update(cx, |shell, cx| {
                        if let Some(w) = shell.session.ui.file_menu.library.window.as_mut() {
                            w.removing = Some((group, item));
                        }
                        cx.notify();
                    });
                });
            row.bg(if i.is_multiple_of(2) {
                theme.row
            } else {
                theme.row_alt
            })
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .overflow_hidden()
                    .text_ellipsis()
                    .child(name.clone()),
            )
            .child(div().text_color(theme.text_dim).child(size.clone()))
            .child(reveal)
            .child(delete)
            .into_any_element()
        }
    }
}

/// "Delete "X"?" over the list, with Cancel and Delete.
fn question(look: &Look, text: String) -> Div {
    let t = look.theme;
    let answer = |id: &'static str, label: &str, remove: bool| {
        Button::new(id)
            .text(say(label))
            .width(80.0)
            .on_click(look.act(move |s| sound_library::answer_removal(&mut s.ui, remove)))
    };
    div()
        .flex()
        .flex_col()
        .flex_shrink_0()
        .gap(dp(6.0))
        .p(dp(10.0))
        .bg(t.inspector)
        .border_t_dp(1.0)
        .border_color(t.split)
        .child(SharedString::from(text))
        .child(
            div()
                .text_color(t.text_dim)
                .child(say("Projects that use it will no longer find its sounds.")),
        )
        .child(
            div()
                .flex()
                .justify_end()
                .gap(dp(8.0))
                .child(answer("sounds-cancel", "Cancel", false))
                .child(answer("sounds-remove", "Delete", true)),
        )
}

pub(in crate::shell) fn content(look: &Look, panel: &ShellPanel) -> Div {
    let Some(w) = look.view().file_menu.library.window.as_ref() else {
        return div();
    };
    let lines = Rc::new(lines(w));
    let shell = look.shell.clone();
    let list = virtual_list(
        "sounds-list",
        lines.len(),
        &panel.rows,
        move |range, _, cx| {
            range
                .filter_map(|i| Some(line(&shell, i, lines.get(i)?, cx)))
                .collect()
        },
    );
    let install = Button::new("sounds-install")
        .text(tr("Install Drum Kit…"))
        .min_width(120.0)
        .on_click(look.on_shell(|shell, window, cx| shell.install_kit(window, cx)));
    let rescan = Button::new("sounds-rescan")
        .text(tr("Rescan"))
        .min_width(70.0)
        .on_click(look.act(|s| {
            s.ui.file_menu.library.window = Some(sound_library::read(&s.ui));
        }));
    div()
        .flex()
        .flex_col()
        .size_full()
        .bg(look.theme.row)
        .child(div().flex_1().min_h_0().child(list))
        .children(sound_library::removal_question(w).map(|text| question(look, text)))
        .child(
            div()
                .flex()
                .flex_shrink_0()
                .gap(dp(8.0))
                .p(dp(8.0))
                .border_t_dp(1.0)
                .border_color(look.theme.split)
                .child(install)
                .child(rescan),
        )
}
