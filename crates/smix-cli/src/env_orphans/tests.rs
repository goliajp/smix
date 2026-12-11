use super::*;

#[test]
fn settings_are_put_back_only_when_the_holder_is_known_to_be_gone() {
    let probe = |alive| {
        Ok(HolderProbe {
            pid_exists: alive,
            identity_matches: alive,
        })
    };
    match restore_verdict(Err(ProcUnreadable("read /proc/7/stat: EIO".into())), true) {
        Restore::Unverifiable(why) => assert!(why.contains("EIO"), "{why}"),
        other => panic!("a holder that could not be read was judged {other:?}"),
    }
    assert_eq!(restore_verdict(probe(false), true), Restore::PutBack);
    assert_eq!(restore_verdict(probe(true), true), Restore::Leave);
    assert_eq!(
        restore_verdict(probe(false), false),
        Restore::Leave,
        "it is off"
    );
}
