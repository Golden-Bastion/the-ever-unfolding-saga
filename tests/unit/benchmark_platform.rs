use super::*;

#[test]
fn parses_linux_and_android_resident_set_size_without_guessing() {
    let status = "Name:\tteus\nVmPeak:\t  9000 kB\nVmRSS:\t  1234 kB\n";
    assert_eq!(parse_resident_bytes(status), Some(1_263_616));
}

#[test]
fn missing_or_malformed_resident_set_size_is_unavailable() {
    assert_eq!(
        parse_resident_bytes("Name:\tteus\nVmPeak:\t9000 kB\n"),
        None
    );
    assert_eq!(parse_resident_bytes("VmRSS:\tunknown kB\n"), None);
}
