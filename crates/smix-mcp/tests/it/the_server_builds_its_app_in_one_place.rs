//! The server has one place that builds an `App`, by the device's kind. A
//! second one, or a control swapped in afterwards, could give a phone a
//! control that does not know it is one, and then nothing is asked.

use super::{source_tree, tool_bodies::code_only};
use std::path::Path;

#[test]
fn an_app_is_built_from_the_kind_and_nowhere_else() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let files = source_tree::files(&dir, "rs");
    assert!(files.len() >= 20, "{} source files read", files.len());
    let code: String = files.iter().map(|(_, text)| code_only(text)).collect();
    for built in [
        "App::connect_to_runner",
        "App::new(",
        "App::new_with(",
        "with_device_control(",
        "AndroidDeviceControl::new",
        "IosDeviceControl::new",
        "DevicectlClient::new",
    ] {
        let times = code.matches(built).count();
        assert!(times == 0, "{built} appears {times} times");
    }
    for (built, wanted) in [
        ("App::lazy_for(", 1),
        ("fn app_for(", 1),
        ("smix_mcp::app_for", 2),
        // the definition, its re-exports from session and the crate, the two uses
        ("app_for", 5),
    ] {
        let times = code.matches(built).count();
        assert!(
            times == wanted,
            "{built} appears {times} times, not {wanted}"
        );
    }
}
