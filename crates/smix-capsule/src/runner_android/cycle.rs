use super::*;
use crate::left::Left;
use crate::runner::{CycleError, may_cycle};

/// Restart the runner on `serial`: the instrumentation is stopped and
/// started again on `port`, in a new process on the device, with the app of
/// `opts` in front as it is. Unlike an iOS runner this one restarts no
/// server in place. When it cannot be stopped, or a live session other than
/// the caller's holds the device and `opts` does not take it over, nothing is
/// started.
///
/// # Errors
///
/// It was not stopped, or was stopped and did not come back.
pub fn cycle(root: &Path, serial: &str, port: u16, opts: &UpOptions) -> Result<(), CycleError> {
    let _phone = smix_target::Phone::known(serial).map(smix_target::Phone::guarded);
    smix_lease::reach::behind(port, serial);
    may_cycle(serial, port)?;
    println!(
        "cycling runner: device={serial} port={port} app={:?}",
        opts.app
    );
    down_with(serial, opts.take_over).map_err(CycleError::AndroidDown)?;
    up_with_options(root, serial, port, opts).map_err(|up| {
        // one that was taken back says itself what is left of it
        let taken_back = matches!(up, AndroidUpError::TakenBack { .. });
        let error = CycleError::AndroidUp(Box::new(up));
        if taken_back {
            return error;
        }
        CycleError::Left {
            error: Box::new(error),
            left: Left::PreviousRunnerStopped {
                udid: serial.to_string(),
                port,
            },
        }
    })
}
