
use super::*;
use std::io::Write;
use tempfile::TempDir;

fn write_ts(tmp: &TempDir, name: &str, content: &str) -> std::path::PathBuf {
    let p = tmp.path().join(name);
    std::fs::File::create(&p)
        .unwrap()
        .write_all(content.as_bytes())
        .unwrap();
    p
}

#[test]
fn ts_registry_basic() {
    let tmp = TempDir::new().unwrap();
    let path = write_ts(
        &tmp,
        "registry.ts",
        r#"
export const FIXTURES: Record<string, any> = {
  'prime-search-history': {
    testID: 'qa-chip-prime-search-history',
    signal: { regex: /\[fixture\] prime-search-history: seeded (\d+) rows/, level: 'log' },
    timeoutMs: 8000,
  },
};
"#,
    );
    let reg = FixtureRegistry::load(&path).unwrap();
    let f = reg.get("prime-search-history").unwrap();
    assert_eq!(f.test_id, "qa-chip-prime-search-history");
    assert_eq!(f.timeout_ms, 8000);
    assert!(f.signal.regex.contains("fixture"));
}

#[test]
fn ts_registry_multi_fixtures() {
    let tmp = TempDir::new().unwrap();
    let path = write_ts(
        &tmp,
        "registry.ts",
        r#"
export const FIXTURES = {
  'foo': { testID: 't-foo', signal: { regex: 'foo-ready' }, timeoutMs: 5000 },
  'bar': { testID: 't-bar', signal: { regex: 'bar-ready' }, timeoutMs: 3000 },
};
"#,
    );
    let reg = FixtureRegistry::load(&path).unwrap();
    assert!(reg.get("foo").is_some());
    assert!(reg.get("bar").is_some());
}
