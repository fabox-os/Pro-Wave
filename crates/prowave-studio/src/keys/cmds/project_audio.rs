//! Project Audio commands.
use super::naming::ask;
use super::naming::What;
use super::Reg;
use crate::keys::command::Command;
use crate::keys::command::Scope;
pub use crate::model::Project;
use crate::project_audio::ops;
use crate::project_audio::Request;
use crate::ViewState;

const GROUP: &str = "Project Audio";

pub fn add(out: &mut Vec<Command>) {
    let mut reg = Reg::new(out, GROUP, Scope::Global);
    reg.cmd("pool.previous", "Select Previous Audio File", |p, s| {
        step(p, s, false);
    });
    reg.cmd("pool.next", "Select Next Audio File", |p, s| {
        step(p, s, true)
    });
    reg.cmd("pool.rename", "Rename Audio File", |p, s| {
        let name = ops::selected(p, &s.browser.project_audio)
            .into_iter()
            .next()
            .map(|f| f.name);
        if let Some(name) = name {
            ask(s, What::AudioFileName, &name);
        }
    });
    reg.cmd("pool.add_file", "Add Audio File", |_, s| {
        request(s, Request::Add);
    });
    reg.cmd(
        "pool.add_region",
        "Add Region from Project Audio",
        ops::add_region,
    );
    reg.cmd(
        "pool.delete",
        "Delete Audio Files from Project",
        ops::delete,
    );
    reg.cmd("pool.optimize", "Optimize Files", ops::optimize);
    reg.cmd("pool.backup", "Backup Files", |_, s| {
        request(s, Request::Backup);
    });
    reg.cmd("pool.convert", "Copy/Convert Files", |_, s| {
        request(s, Request::CopyConvert);
    });
    reg.cmd("pool.select_unused", "Select Unused Audio Files", |p, s| {
        s.browser.project_audio.open = true;
        ops::select_unused(p, &mut s.browser.project_audio);
    });
    reg.cmd(
        "pool.show_all",
        "Show All Regions of Audio Files",
        |p, s| {
            let view = &mut s.browser.project_audio;
            view.open = true;
            view.expanded = ops::files(p).into_iter().map(|f| f.path).collect();
        },
    );
    reg.cmd(
        "pool.hide_all",
        "Hide All Regions of Audio Files",
        |_, s| {
            s.browser.project_audio.expanded.clear();
        },
    );
    reg.cmd("pool.import_info", "Import Region Information", |_, s| {
        request(s, Request::ImportInfo);
    });
    reg.cmd("pool.export_info", "Export Region Information", |_, s| {
        request(s, Request::ExportInfo);
    });
    reg.cmd("pool.group", "Create Audio File Group", ops::create_group);
}

fn step(p: &mut Project, s: &mut ViewState, forward: bool) {
    s.browser.project_audio.open = true;
    ops::select_step(p, &mut s.browser.project_audio, forward);
}

/// The window asks for the file or folder on the next frame.
fn request(s: &mut ViewState, request: Request) {
    s.browser.project_audio.request = Some(request);
}
