use super::AdbClient;

#[test]
fn a_taken_port_and_the_port_below_its_adb_partner_are_skipped() {
    // 5554 is taken; 5557 is taken, which is 5556's adb partner.
    let c = AdbClient::console_port_candidates(&[5554, 5557]);
    assert_eq!(c.first(), Some(&5558));
    assert!(!c.contains(&5554));
    assert!(!c.contains(&5556));
}

#[test]
fn every_candidate_is_an_even_console_port_in_the_range_adb_scans() {
    let c = AdbClient::console_port_candidates(&[]);
    assert_eq!(c.first(), Some(&5554));
    assert_eq!(c.last(), Some(&5682));
    // Exact: 5554..=5682 in steps of two. A candidate outside the
    // scanned range is a device adb would never list.
    assert_eq!(c.len(), 65);
    assert!(c.iter().all(|p| p % 2 == 0));
}
