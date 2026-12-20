//! The app commands a plugin may run from its cards, menu items and buttons. A plugin names the
//! ones it needs in its manifest's `commandAllowlist`, and the person agrees to them when
//! installing it. None of them reads or writes a file, changes the person's preferences or
//! touches another plugin.

/// Every command a plugin may ask for.
pub const ALLOWED: &[&str] = &["setting.set", "plugin.params.set", "object.add", "object.select", "plate.arrange", "slice.start", "toast", "ui.open"];
