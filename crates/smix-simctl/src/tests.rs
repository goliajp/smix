use super::*;

#[test]
fn compose_child_env_adds_prefix() {
    let composed = compose_child_env(&[
        ("SMIX_PERF_RECEIVER_URL", "http://127.0.0.1:9999"),
        ("LAUNCH_FORCE_PUSH", "true"),
    ]);
    assert_eq!(
        composed,
        vec![
            (
                "SIMCTL_CHILD_SMIX_PERF_RECEIVER_URL".to_string(),
                "http://127.0.0.1:9999".to_string(),
            ),
            (
                "SIMCTL_CHILD_LAUNCH_FORCE_PUSH".to_string(),
                "true".to_string(),
            ),
        ]
    );
}

#[test]
fn compose_child_env_already_prefixed_passes_through() {
    // Defensive: caller may pre-prefix; we must not double-prefix.
    let composed = compose_child_env(&[("SIMCTL_CHILD_FOO", "bar")]);
    assert_eq!(
        composed,
        vec![("SIMCTL_CHILD_FOO".to_string(), "bar".to_string())]
    );
}

#[test]
fn compose_child_env_empty_input_is_empty_output() {
    assert!(compose_child_env(&[]).is_empty());
}

// -- clearing an app's sandbox --------------------------------------

/// The three directories `clearState` empties, as host paths.
///
/// Host paths, because that is what they are: `get_app_container`
/// answers with a directory on this Mac, and the only reason a
/// process was ever started inside the simulator to delete them was
/// that nobody looked. On Xcode 27 nothing can be started there —
/// the runtime root carries `df` and `launchctl` and no `rm` — so
/// `clearState: true` failed with `Invalid or missing Program` and
/// took the whole `launchApp` with it.
#[test]
fn the_three_directories_cleared_are_under_the_container() {
    let c = "/Users/x/Library/Developer/CoreSimulator/Devices/UD-ID/data/\
                 Containers/Data/Application/GUID";
    let paths = sandbox_paths(c);
    assert_eq!(
        paths,
        [
            format!("{c}/Documents"),
            format!("{c}/Library"),
            format!("{c}/tmp"),
        ],
    );
}

#[test]
fn a_container_path_is_not_joined_with_a_stray_separator() {
    // `get_app_container` answers without a trailing slash and the
    // paths are joined by hand. A double slash still resolves, so
    // this would never fail on a device — it would only make the
    // failure message name a path no reader can find.
    let paths = sandbox_paths("/tmp/container/");
    assert_eq!(paths[0], "/tmp/container/Documents");
}

// -- openurl URL preservation ---------------------------------------

#[test]
fn openurl_argv_preserves_url_verbatim() {
    let udid = "12345678-1234-5678-1234-567812345678";
    let url = "exp+focus-ai-app://expo-development-client/?url=http%3A%2F%2Flocalhost%3A8081";
    let argv = super::openurl_argv(udid, url);
    assert_eq!(argv[0], "openurl");
    assert_eq!(argv[1], udid);
    // Byte-identical URL — no percent-decoding, no query-strip.
    assert_eq!(argv[2], url);
    assert!(argv[2].contains("?url="));
    assert!(argv[2].contains("%3A"));
    assert!(argv[2].contains("%2F"));
}

#[test]
fn openurl_argv_preserves_ampersand_and_hash() {
    let udid = "12345678-1234-5678-1234-567812345678";
    let url = "myapp://dev-mutate?action=env&value=staging#anchor";
    let argv = super::openurl_argv(udid, url);
    assert_eq!(argv[2], url);
    assert!(argv[2].contains('&'));
    assert!(argv[2].contains('#'));
}

#[test]
fn openurl_argv_preserves_unicode() {
    let udid = "12345678-1234-5678-1234-567812345678";
    let url = "myapp://route?name=%E7%94%B0%E4%B8%AD";
    let argv = super::openurl_argv(udid, url);
    assert_eq!(argv[2], url);
}

// -- sRGB chunk normalization ---------------------------------------

/// Build a minimal PNG: 1×1 8-bit RGBA, one IDAT (zlib-empty-safe),
/// with or without an sRGB chunk. Returns synthetic bytes suitable
/// for exercising the chunk-walking logic; no rendering intent.
fn synth_png(with_srgb: bool) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(super::PNG_MAGIC);
    // IHDR: 1x1, bit_depth=8, color_type=6 (RGBA), rest=0
    let ihdr_data: [u8; 13] = [
        0, 0, 0, 1, // width = 1
        0, 0, 0, 1, // height = 1
        8, // bit depth
        6, // color type = RGBA
        0, 0, 0,
    ];
    emit_chunk(&mut out, b"IHDR", &ihdr_data);
    if with_srgb {
        emit_chunk(&mut out, b"sRGB", &[0]);
    }
    // Placeholder IDAT — content doesn't matter for chunk-walking tests
    emit_chunk(&mut out, b"IDAT", &[0x78, 0x01, 0x00, 0x00]);
    emit_chunk(&mut out, b"IEND", &[]);
    out
}

fn emit_chunk(out: &mut Vec<u8>, ctype: &[u8; 4], data: &[u8]) {
    out.extend_from_slice(&(data.len() as u32).to_be_bytes());
    out.extend_from_slice(ctype);
    out.extend_from_slice(data);
    let mut crc_in = Vec::with_capacity(4 + data.len());
    crc_in.extend_from_slice(ctype);
    crc_in.extend_from_slice(data);
    out.extend_from_slice(&super::crc32_ieee(&crc_in).to_be_bytes());
}

#[test]
fn ensure_srgb_passthrough_when_chunk_present() {
    let png = synth_png(true);
    let original_len = png.len();
    let out = super::ensure_srgb_chunk(png.clone());
    assert_eq!(out.len(), original_len);
    assert_eq!(out, png);
}

#[test]
fn ensure_srgb_inserts_chunk_when_absent() {
    let png = synth_png(false);
    let original_len = png.len();
    let out = super::ensure_srgb_chunk(png);
    assert_eq!(out.len(), original_len + 13);
    // First 8 bytes = PNG magic
    assert_eq!(&out[..8], super::PNG_MAGIC);
    // Search for the injected sRGB chunk
    let mut found = false;
    for w in out.windows(4) {
        if w == b"sRGB" {
            found = true;
            break;
        }
    }
    assert!(found, "sRGB chunk should have been spliced in");
}

#[test]
fn ensure_srgb_preserves_idat_bytes_verbatim() {
    // Any pixel corruption at the IDAT level would break the
    // pixel-preservation invariant. Extract IDAT payload from
    // input and output, assert byte-identical.
    let png = synth_png(false);
    let out = super::ensure_srgb_chunk(png.clone());
    assert_eq!(extract_idat_data(&png), extract_idat_data(&out));
}

fn extract_idat_data(bytes: &[u8]) -> Vec<u8> {
    let mut i = 8;
    while i + 8 <= bytes.len() {
        let length =
            u32::from_be_bytes([bytes[i], bytes[i + 1], bytes[i + 2], bytes[i + 3]]) as usize;
        let ctype = &bytes[i + 4..i + 8];
        if ctype == b"IDAT" {
            return bytes[i + 8..i + 8 + length].to_vec();
        }
        i += 12 + length;
    }
    vec![]
}

#[test]
fn ensure_srgb_passthrough_on_bad_magic() {
    // Corrupted / non-PNG input must not be modified.
    let bytes = vec![0u8; 32];
    let out = super::ensure_srgb_chunk(bytes.clone());
    assert_eq!(out, bytes);
}

#[test]
fn crc32_matches_known_iend() {
    // The empty-data IEND CRC is a well-known constant.
    // CRC over "IEND" alone: 0xAE_42_60_82.
    assert_eq!(super::crc32_ieee(b"IEND"), 0xAE42_6082);
}

#[test]
fn diagnostic_stderr_keeps_whole_characters_within_the_byte_limit() {
    use crate::child_env::stderr_head;
    let prefix = "x".repeat(255);
    assert_eq!(stderr_head(&format!("{prefix}雪")), prefix);
    let exact = format!("{}雪", "x".repeat(253));
    assert_eq!(stderr_head(&format!("{exact}!")), exact);
    assert_eq!(stderr_head("短"), "短");
}
