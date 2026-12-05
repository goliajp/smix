
use super::*;

const UDID: &str = "00000000-0000000000000000";
const COORDINATE: &str =
    include_str!("../../tests/fixtures/devicectl/location-coordinate.sim.json");
const ROUTE: &str = include_str!("../../tests/fixtures/devicectl/location-route.sim.json");

#[test]
fn a_negative_coordinate_is_attached_to_its_flag() {
    // `--longitude -122.4194` is refused: devicectl reads the value
    // as another option. Only a device could say so; this holds the
    // form that device accepted.
    let c = DevicectlClient::new(UDID);
    assert_eq!(
        c.argv(DevicectlVerb::LocationCoordinate {
            latitude: 37.7749,
            longitude: -122.4194,
            json_output: "/tmp/a.json"
        }),
        [
            "device",
            "simulate",
            "location",
            "coordinate",
            "--device",
            UDID,
            "--latitude=37.7749",
            "--longitude=-122.4194",
            "--json-output",
            "/tmp/a.json"
        ]
    );
    assert_eq!(
        c.argv(DevicectlVerb::LocationRoute {
            route_file: "/tmp/r.json",
            json_output: "/tmp/a.json"
        }),
        [
            "device",
            "simulate",
            "location",
            "route",
            "--device",
            UDID,
            "--route-file",
            "/tmp/r.json",
            "--json-output",
            "/tmp/a.json"
        ]
    );
}

#[test]
fn clearing_a_location_names_the_device_and_asks_for_the_answer() {
    let c = DevicectlClient::new(UDID);
    assert_eq!(
        c.argv(DevicectlVerb::LocationClear {
            json_output: "/tmp/a.json"
        }),
        [
            "device",
            "simulate",
            "location",
            "clear",
            "--device",
            UDID,
            "--json-output",
            "/tmp/a.json"
        ]
    );
}

#[test]
fn a_clear_that_the_device_did_not_accept_is_not_a_clear() {
    // `cleared: true` is devicectl saying it carried the instruction
    // out — it answers that with nothing being simulated too, so it
    // is not a reading of the device. What it can still catch is the
    // shape changing under us, which is why the field is read rather
    // than the exit code trusted.
    let ok = r#"{"info":{"outcome":"success"},"result":{"cleared":true}}"#;
    assert!(clear_echo_agrees(ok).is_ok());

    let refused = r#"{"info":{"outcome":"success"},"result":{"cleared":false}}"#;
    let said = format!("{:?}", clear_echo_agrees(refused).unwrap_err());
    assert!(
        said.contains("cleared"),
        "the failure does not say what devicectl answered: {said}"
    );

    let shapeless = r#"{"info":{"outcome":"success"},"result":{}}"#;
    assert!(
        clear_echo_agrees(shapeless).is_err(),
        "a result with no `cleared` field was read as a successful clear"
    );
}

#[test]
fn a_route_is_written_the_way_devicectl_reads_one() {
    let points = [(-33.8688, 151.2093), (-33.9, 151.3)];
    let doc: serde_json::Value =
        serde_json::from_str(&route_file_json(&points, Some(5.0)).expect("two points"))
            .expect("it is JSON");
    assert_eq!(doc["mode"], "interval");
    assert_eq!(doc["interval"], 1.0);
    assert_eq!(doc["speed"], 5.0);
    assert_eq!(doc["waypoints"][0]["latitude"], -33.8688);
    assert_eq!(doc["waypoints"][1]["longitude"], 151.3);
    assert_eq!(doc["waypoints"].as_array().map(Vec::len), Some(2));

    let unhurried: serde_json::Value =
        serde_json::from_str(&route_file_json(&points, None).expect("two points"))
            .expect("it is JSON");
    assert_eq!(unhurried["speed"], 20.0);

    let one = route_file_json(&points[..1], None).expect_err("one point is not a route");
    assert!(one.to_string().contains("waypoints"), "{one}");
}

#[test]
fn what_devicectl_says_it_set_is_held_against_what_was_sent() {
    assert!(location_echo_agrees(COORDINATE, 37.7749, -122.4194).is_ok());
    let swapped =
        location_echo_agrees(COORDINATE, -122.4194, 37.7749).expect_err("the other way round");
    let msg = swapped.to_string();
    assert!(
        msg.contains("37.7749") && msg.contains("-122.4194"),
        "{msg}"
    );

    assert!(route_echo_agrees(ROUTE, 2, 20.0).is_ok());
    assert!(route_echo_agrees(ROUTE, 3, 20.0).is_err());
    assert!(route_echo_agrees(ROUTE, 2, 5.0).is_err());
}
