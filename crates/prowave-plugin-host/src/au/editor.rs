//! The unit's own view (or the system's generic one) in the plug-in's window.

use super::ffi::*;
use super::AuBackend;
use std::ffi::c_void;
use std::sync::atomic::Ordering;

impl AuBackend {
    pub(super) fn editor_open(&self, parent: crate::EditorParent) -> Option<(u32, u32)> {
        // macOS has one kind of parent, so this always matches.
        let crate::EditorParent::Cocoa(parent) = parent;
        use crate::mac::{class, frame, msg, Id, Rect, Size};
        // SAFETY: AppKit and AudioToolbox calls on the main thread, each with its own argument
        // types. The Cocoa UI property is a bundle URL followed by class names, all owned by
        // the caller; the first class makes the view.
        unsafe {
            let mut view: Id = self.view.load(Ordering::Relaxed);
            if view.is_null() {
                let mut size = 0u32;
                let listed = AudioUnitGetPropertyInfo(
                    self.unit,
                    PROP_COCOA_UI,
                    SCOPE_GLOBAL,
                    0,
                    &mut size,
                    std::ptr::null_mut(),
                ) == 0;
                let pointers = size as usize / std::mem::size_of::<CfRef>();
                if listed && (2..=64).contains(&pointers) {
                    let mut info: Vec<CfRef> = vec![std::ptr::null(); pointers];
                    if AudioUnitGetProperty(
                        self.unit,
                        PROP_COCOA_UI,
                        SCOPE_GLOBAL,
                        0,
                        info.as_mut_ptr().cast(),
                        &mut size,
                    ) == 0
                    {
                        let bundle = msg!(Id, class("NSBundle"), "bundleWithURL:",
                            Id: info[0].cast_mut());
                        if !bundle.is_null() {
                            let made = msg!(Id, bundle, "classNamed:", Id: info[1].cast_mut());
                            if !made.is_null() {
                                let factory = msg!(Id, msg!(Id, made, "alloc"), "init");
                                view = msg!(Id, factory, "uiViewForAudioUnit:withSize:",
                                    *mut c_void: self.unit, Size: Size { w: 0.0, h: 0.0 });
                            }
                        }
                        for object in info.into_iter().filter(|o| !o.is_null()) {
                            CFRelease(object);
                        }
                    }
                }
                if view.is_null() {
                    let generic = class("AUGenericView");
                    if generic.is_null() {
                        return None;
                    }
                    view = msg!(Id, msg!(Id, generic, "alloc"), "initWithAudioUnit:",
                        *mut c_void: self.unit);
                }
                if view.is_null() {
                    return None;
                }
                let at = frame(view);
                msg!((), view, "setFrame:",
                    Rect: Rect { x: 0.0, y: 0.0, w: at.w, h: at.h });
                msg!((), parent.cast::<c_void>(), "addSubview:", Id: view);
                self.view.store(view, Ordering::Relaxed);
            }
            let at = frame(view);
            let (width, height) = (at.w.max(1.0) as u32, at.h.max(1.0) as u32);
            self.view_size.store(
                (u64::from(width) << 32) | u64::from(height),
                Ordering::Relaxed,
            );
            Some((width, height))
        }
    }

    pub(super) fn editor_close(&self) {
        let view = self.view.swap(std::ptr::null_mut(), Ordering::Relaxed);
        if !view.is_null() {
            // SAFETY: `view` is the live NSView made in `main_editor_open`.
            unsafe { crate::mac::msg!((), view, "removeFromSuperview") };
        }
    }

    /// An Audio Unit's view sizes itself; the window follows when its size has changed.
    pub(super) fn editor_resized(&self) -> Option<(u32, u32)> {
        let view = self.view.load(Ordering::Relaxed);
        if view.is_null() {
            return None;
        }
        // SAFETY: `view` is the live NSView made in `main_editor_open`.
        let at = unsafe { crate::mac::frame(view) };
        let (width, height) = (at.w.max(1.0) as u32, at.h.max(1.0) as u32);
        let size = (u64::from(width) << 32) | u64::from(height);
        (self.view_size.swap(size, Ordering::Relaxed) != size).then_some((width, height))
    }
}
