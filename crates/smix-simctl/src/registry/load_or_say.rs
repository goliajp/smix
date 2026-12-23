//! Opening the machine's registry for a merged view.

use std::path::Path;

use super::SimRegistry;

impl SimRegistry {
    /// [`Self::load`], with the reason it failed on stderr too: a device
    /// registered in a book that will not open resolves as unregistered,
    /// and without this line nothing says why.
    pub(super) fn load_or_say(path: &Path) -> Result<Self, String> {
        Self::load(path).map_err(|e| {
            eprintln!(
                "smix: the registry {} could not be read ({e}); the devices registered \
                 in it are treated as unregistered",
                path.display()
            );
            e.to_string()
        })
    }
}
