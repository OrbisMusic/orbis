use super::net::is_public_ip;

#[test]
fn public_ip_filter_rejects_local_and_private_ranges() {
    let blocked = "127.0.0.1 10.1.2.3 172.16.0.1 172.31.255.255 192.168.1.1 169.254.169.254 \
        100.64.0.1 0.0.0.0 255.255.255.255 224.0.0.1 ::1 :: fc00::1 fd12::1 fe80::1 \
        ::ffff:127.0.0.1 ::ffff:192.168.0.1 ff02::1";
    for ip in blocked.split_whitespace() {
        assert!(!is_public_ip(ip.parse().unwrap()), "{ip}");
    }
    for ip in ["1.1.1.1", "93.184.216.34", "172.32.0.1", "100.128.0.1", "2606:4700::1111"] {
        assert!(is_public_ip(ip.parse().unwrap()), "{ip}");
    }
}
