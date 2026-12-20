use super::*;

#[test]
fn frames_round_trip() {
    assert_eq!(frame(&[1, 2]), vec![b'<', 2, 0, 1, 2]);
    let mut d = Deframer::default();
    assert!(d.push(b"junk>\x02").is_empty());
    let got = d.push(b"\x00\x0a\x00>\x01\x00\x83");
    assert_eq!(got, vec![vec![0x0a, 0x00], vec![0x83]]);
}

#[test]
fn channel_message_v3() {
    // snr 11.0, channel 1, flood 1 hop, plain, ts 0x6789abcd, "Sk5: hi"
    let mut b = vec![17, 44, 0, 0, 1, 1, 0, 0xcd, 0xab, 0x89, 0x67];
    b.extend_from_slice(b"Sk5: hi");
    assert_eq!(
        parse(&b),
        Some(Event::ChannelMsg { snr: Some(11.0), channel: 1, path_len: 1, ts: 0x6789abcd, text: "Sk5: hi".into() })
    );
}

#[test]
fn contact_message_v3() {
    let mut b = vec![16, 0xf8, 0, 0, 1, 2, 3, 4, 5, 6, 0xff, 0, 1, 0, 0, 0];
    b.extend_from_slice("тест".as_bytes());
    assert_eq!(
        parse(&b),
        Some(Event::ContactMsg { snr: Some(-2.0), from: [1, 2, 3, 4, 5, 6], path_len: 0xff, ts: 1, kind: 0, author: None, text: "тест".into() })
    );
}

#[test]
fn self_info() {
    // the reply module №5 gave on the bench: tx 10, 868.731 MHz, 62.5 kHz, SF9, CR5, "Sk5"
    let mut b = vec![5, 1, 10, 22];
    b.extend_from_slice(&[0xAA; 32]);
    b.extend_from_slice(&[0; 12]);
    b.extend_from_slice(&868_731u32.to_le_bytes());
    b.extend_from_slice(&62_500u32.to_le_bytes());
    b.extend_from_slice(&[9, 5]);
    b.extend_from_slice(b"Sk5");
    let Some(Event::SelfInfo(s)) = parse(&b) else { panic!() };
    assert_eq!((s.lat, s.multi_acks, s.manual_add), (0, 0, 0));
    assert_eq!((s.tx_power, s.max_tx_power, s.freq_khz, s.bw_hz, s.sf, s.cr), (10, 22, 868_731, 62_500, 9, 5));
    assert_eq!(s.name, "Sk5");
}

#[test]
fn contact_record() {
    let mut b = vec![3];
    b.extend_from_slice(&[7; 32]);
    b.extend_from_slice(&[adv::REPEATER, 0, 2]);
    b.extend_from_slice(&[0; 64]);
    let mut name = [0u8; 32];
    name[..2].copy_from_slice(b"D9");
    b.extend_from_slice(&name);
    for v in [100u32, 0, 0, 200] {
        b.extend_from_slice(&v.to_le_bytes());
    }
    let Some(Event::Contact(c)) = parse(&b) else { panic!() };
    assert_eq!((c.name.as_str(), c.kind, c.hops(), c.last_advert, c.lastmod), ("D9", adv::REPEATER, Some(2), 100, 200));
}

#[test]
fn commands() {
    assert_eq!(send_channel_text(1, 1, "a"), vec![3, 0, 1, 1, 0, 0, 0, b'a']);
    assert_eq!(send_text(&[1, 2, 3, 4, 5, 6], 2, 0, "b"), vec![2, 0, 0, 2, 0, 0, 0, 1, 2, 3, 4, 5, 6, b'b']);
    assert_eq!(app_start("F1")[..8], [1, 0, 0, 0, 0, 0, 0, 0]);
    assert_eq!(set_radio(868_731, 62_500, 9, 5), vec![11, 0x7b, 0x41, 0x0d, 0, 0x24, 0xf4, 0, 0, 9, 5]);
    assert_eq!(set_tx_power(-2), vec![12, 0xfe]);
    let ch = set_channel(2, "#test", &[9; 16]);
    assert_eq!((ch.len(), &ch[..7], ch[34]), (50, &[32, 2, b'#', b't', b'e', b's', b't'][..], 9));
    assert_eq!(clip("тест", 3), "т");
    assert_eq!(reboot(), b"\x13reboot".to_vec());
}

#[test]
fn channel_secrets() {
    // the hashes the bench sniffer decrypted #test and #mcb with
    assert_eq!(sha2_first(&hashtag_secret("#test")), 0xD9);
    assert_eq!(sha2_first(&hashtag_secret("#mcb")), 0x97);
    assert_eq!(parse_secret("8b3387e9c5cdea6ac9e5edbaa115cd72"), Some(PUBLIC_SECRET));
    assert_eq!(parse_secret("8b33"), None);
    assert_ne!(random_secret(), random_secret());
}

fn sha2_first(secret: &[u8; 16]) -> u8 {
    use sha2::{Digest, Sha256};
    Sha256::digest(secret)[0]
}

#[test]
fn pushes() {
    let mut b = vec![0x85, 1, 1, 2, 3, 4, 5, 6, 0, 0, 0, 0];
    assert_eq!(parse(&b), Some(Event::LoginOk { from: [1, 2, 3, 4, 5, 6], admin: true }));
    b[0] = 0x86;
    assert_eq!(parse(&b[..8]), Some(Event::LoginFailed { from: [1, 2, 3, 4, 5, 6] }));
    let mut st = vec![0x87, 0, 1, 2, 3, 4, 5, 6];
    st.extend_from_slice(&4100u16.to_le_bytes());
    st.extend_from_slice(&[0; 2]);
    st.extend_from_slice(&(-110i16).to_le_bytes());
    st.extend_from_slice(&[0; 36]);
    st.extend_from_slice(&(-26i16).to_le_bytes());
    let Some(Event::Status { stats, .. }) = parse(&st) else { panic!() };
    assert_eq!((stats.batt_mv, stats.noise_floor, stats.last_snr), (4100, -110, -6.5));
    assert!(!Event::ContactsFull.is_reply());
    let mut nb = vec![0x8C, 0, 7, 0, 0, 0, 2, 0, 1, 0];
    nb.extend_from_slice(&[0xd9, 0xb1, 0xd8, 0x09, 30, 0, 0, 0, 0xf8]);
    let Some(Event::Binary { tag: 7, data }) = parse(&nb) else { panic!() };
    let (total, list) = parse_neighbours(&data).unwrap();
    assert_eq!((total, list[0].prefix, list[0].heard_ago_s, list[0].snr), (2, [0xd9, 0xb1, 0xd8, 0x09], 30, -2.0));
    assert_eq!(neighbours_request(&[1; 32], 14)[33..], [6, 0, 14, 14, 0, 0, 4]);
}
