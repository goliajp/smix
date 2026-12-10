//! The bench family: compare a benchmark run with the recorded baseline.

use crate::CliError;
use crate::bench;
use std::process::ExitCode;
pub(crate) async fn bench(
    update_baseline: bool,
    current_file: Option<std::path::PathBuf>,
    baseline_file: Option<std::path::PathBuf>,
) -> Result<ExitCode, CliError> {
    let default_baseline = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("bench")
        .join("baseline.json");
    let named = baseline_file.is_some();
    let baseline_path = baseline_file.unwrap_or(default_baseline);
    bench::run(
        update_baseline,
        current_file.as_deref(),
        &baseline_path,
        named,
    )?;
    Ok(ExitCode::SUCCESS)
}
