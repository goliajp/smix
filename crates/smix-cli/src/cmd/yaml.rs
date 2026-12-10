//! The yaml family: annotate a screenshot, migrate flow files.

use crate::CliError;
use crate::annotation_spec;
use std::path::PathBuf;
use std::process::ExitCode;

/// CLI wrapper around `smix_annotate::Annotator`.
pub(crate) async fn cmd_annotate(
    input: PathBuf,
    output: PathBuf,
    annotations: Vec<String>,
    compression: String,
    font: Option<PathBuf>,
) -> Result<ExitCode, CliError> {
    use smix_annotate::{Annotator, Compression};
    use smix_error::Cause;
    let png = std::fs::read(&input)
        .map_err(|e| CliError::host(format!("read {}: {e}", input.display())))?;
    let mut ann = Annotator::new(&png)
        .map_err(|e| CliError::said(Cause::Flow, format!("decode {}: {e}", input.display())))?;
    if let Some(fp) = &font {
        let font_bytes = std::fs::read(fp)
            .map_err(|e| CliError::host(format!("read font {}: {e}", fp.display())))?;
        ann = ann.font(font_bytes);
    }
    for spec in &annotations {
        let a = annotation_spec::parse_annotation_spec(spec)
            .map_err(|e| CliError::said(Cause::Flow, format!("annotation `{spec}`: {e}")))?;
        ann = ann.add(a);
    }
    let comp = match compression.to_lowercase().as_str() {
        "fast" => Compression::Fast,
        "balanced" => Compression::Balanced,
        "aggressive" => Compression::Aggressive,
        other => {
            return Err(CliError::said(
                Cause::Flow,
                format!("unknown compression preset `{other}`"),
            ));
        }
    };
    ann = ann.compression(comp);
    let bytes = ann
        .render()
        // the image was read and every annotation parsed: drawing them is smix's own work
        .map_err(|e| CliError::said(Cause::Smix, format!("render: {e}")))?;
    std::fs::write(&output, bytes)
        .map_err(|e| CliError::host(format!("write {}: {e}", output.display())))?;
    eprintln!("smix annotate: wrote {}", output.display());
    crate::outcome::changes::ANNOTATE.done(None).print();
    Ok(ExitCode::SUCCESS)
}
