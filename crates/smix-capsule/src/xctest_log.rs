//! Keep XCUITest query noise out of the app log when the simulator supports it.

pub(crate) fn quiet(udid: &str) {
    if let Err(why) = smix_simctl::unified_log::quiet_xctest(udid) {
        eprintln!("[runner] warning: XCUITest's query log stays in the app's log: {why}");
    }
}
