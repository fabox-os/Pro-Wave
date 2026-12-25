//! Listing the Audio Units the system knows (no plug-in code runs).

use super::ffi::*;
use crate::{Format, PluginInfo};
use std::path::PathBuf;

/// The text of a CFString (empty for null or text that does not fit).
///
/// # Safety
/// `string` is null or a valid CFString.
pub(super) unsafe fn cf_text(string: CfRef) -> String {
    if string.is_null() {
        return String::new();
    }
    let mut buffer = [0u8; 512];
    // SAFETY: `buffer` is writable for the size given; the call NUL-terminates on success.
    if unsafe { CFStringGetCString(string, buffer.as_mut_ptr(), buffer.len() as isize, CF_UTF8) }
        == 0
    {
        return String::new();
    }
    crate::buffer_text(&buffer)
}

fn code_text(code: u32) -> String {
    code.to_be_bytes()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// The three codes of an id written by [`scan`] (`type:subtype:manufacturer`, in hexadecimal).
pub(super) fn parse_id(id: &str) -> Option<Description> {
    let mut codes = id.split(':').map(|c| u32::from_str_radix(c, 16).ok());
    let desc = Description {
        kind: codes.next()??,
        sub_kind: codes.next()??,
        manufacturer: codes.next()??,
        flags: 0,
        flags_mask: 0,
    };
    codes.next().is_none().then_some(desc)
}

pub(crate) fn scan() -> Vec<PluginInfo> {
    let mut out = Vec::new();
    for kind in [TYPE_EFFECT, TYPE_MUSIC_EFFECT, TYPE_INSTRUMENT] {
        let wanted = Description {
            kind,
            ..Description::default()
        };
        let mut component: Component = std::ptr::null_mut();
        // The system's list is finite; the cap only guards against a broken one.
        for _ in 0..10_000 {
            // SAFETY: `component` is null or the previous result; `wanted` lives for the call.
            component = unsafe { AudioComponentFindNext(component, &wanted) };
            if component.is_null() {
                break;
            }
            let mut desc = Description::default();
            let mut name: CfRef = std::ptr::null();
            // SAFETY: `component` is a valid component; both out pointers are writable. The
            // copied name is released below.
            let full = unsafe {
                if AudioComponentGetDescription(component, &mut desc) != 0 {
                    continue;
                }
                AudioComponentCopyName(component, &mut name);
                let text = cf_text(name);
                if !name.is_null() {
                    CFRelease(name);
                }
                text
            };
            // The system writes "Vendor: Name".
            let (vendor, name) = match full.split_once(": ") {
                Some((vendor, name)) => (vendor.to_string(), name.to_string()),
                None => (String::new(), full),
            };
            if name.is_empty() {
                continue;
            }
            out.push(PluginInfo {
                format: Format::AudioUnit,
                id: format!(
                    "{}:{}:{}",
                    code_text(desc.kind),
                    code_text(desc.sub_kind),
                    code_text(desc.manufacturer)
                ),
                name,
                vendor,
                path: PathBuf::new(),
                instrument: desc.kind == TYPE_INSTRUMENT,
            });
        }
    }
    out
}
