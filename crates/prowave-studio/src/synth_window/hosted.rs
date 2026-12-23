use crate::hosted_plugins as plugins;

/// Closes the plug-in's own window of `plugin`, if it has one open.
pub fn close_editor(plugin: u32) {
    if let Some(instance) = plugins::instance(plugin) {
        instance.close_editor();
    }
}
