use crate::world::parse_prestep;

#[test]
fn prestep_reads_seconds_and_is_held_to_an_hour() {
    assert_eq!(parse_prestep(None), 120.0, "unset");
    assert_eq!(parse_prestep(Some(" 300 ")), 300.0, "a number, trimmed");
    assert_eq!(parse_prestep(Some("0")), 0.0);
    assert_eq!(parse_prestep(Some("-5")), 0.0, "below zero is zero");
    assert_eq!(parse_prestep(Some("7200")), 3600.0, "held to an hour");
    assert_eq!(parse_prestep(Some("inf")), 120.0, "not finite is unset");
    assert_eq!(parse_prestep(Some("soon")), 120.0, "not a number is unset");
}
