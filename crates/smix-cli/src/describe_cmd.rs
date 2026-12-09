//! `smix describe`: the screen as the elements a reader could name.

use smix_driver::SimctlDriver;

use crate::act::ActError;
use crate::runner_target::runner_client;

/// What `smix describe` was given.
#[derive(clap::Args, Debug)]
pub struct DescribeArgs {
    /// Emit machine-readable JSON instead of the human outline.
    #[arg(long)]
    pub json: bool,
    /// One line per element — role, name, id — without bounds.
    #[arg(long)]
    pub compact: bool,
    #[command(flatten)]
    pub target: crate::runner_target::RunnerTarget,
}

impl crate::outcome::Fields for smix_screen::ScreenDescription {}

pub async fn cmd_describe(json: bool, compact: bool, port: u16) -> Result<(), ActError> {
    let d = SimctlDriver::new(runner_client(port));
    let desc = d
        .describe()
        .await
        .map_err(|e| ActError::Transport(format!("{e}")))?;
    if json {
        crate::outcome::print_read(true, &desc);
    } else if compact {
        print!("{}", desc.compact());
    } else {
        println!("{desc:#?}");
    }
    Ok(())
}
