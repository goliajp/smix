//! Opening the machine's registry for a merged view.

use std::path::Path;

use super::SimRegistry;

impl SimRegistry {
    /// [`Self::load`], or `None` with the reason on stderr: a device
    /// registered in a book that will not open resolves as unregistered,
    /// and without this line nothing says why.
    pub(super) fn load_or_say(path: &Path) -> Option<Self> {
        match Self::load(path) {
            Ok(r) => Some(r),
            Err(e) => {
                eprintln!(
                    "smix: the registry {} could not be read ({e}); the devices registered \
                     in it are treated as unregistered",
                    path.display()
                );
                None
            }
        }
    }
}
