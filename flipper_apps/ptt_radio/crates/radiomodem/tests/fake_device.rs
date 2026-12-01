//! The client against a fake device on a pty pair.
//!
//! Same shape as `tests/python/test_client.py`: a thread on the master side
//! answers requests and pushes events, so framing, matching by request id and
//! event delivery are exercised without a board.

use std::io::{Read, Write};
use std::os::unix::io::FromRawFd;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use prost::Message;
use radiomodem::framing::{encode_frame, FrameDecoder};
use radiomodem::proto::{
    self, event, response, DeviceInfo, Frame, RadioConfig, RadioStats, Response, SendResponse,
};
use radiomodem::RadioModemClient;

const STATUS_OK: i32 = proto::STATUS_OK;

/// Open a pty pair; returns (master fd, slave path).
fn open_pty() -> (std::fs::File, std::path::PathBuf) {
    const F_GETFL: i32 = 3;
    const F_SETFL: i32 = 4;
    const O_NONBLOCK: i32 = 0o4000;
    extern "C" {
        fn fcntl(fd: i32, cmd: i32, ...) -> i32;
        fn posix_openpt(flags: i32) -> i32;
        fn grantpt(fd: i32) -> i32;
        fn unlockpt(fd: i32) -> i32;
        fn ptsname_r(fd: i32, buf: *mut std::ffi::c_char, len: usize) -> i32;
    }
    const O_RDWR: i32 = 2;
    const O_NOCTTY: i32 = 0o400;
    // SAFETY: the libc calls take plain descriptors and return plain values.
    unsafe {
        let fd = posix_openpt(O_RDWR | O_NOCTTY);
        assert!(fd >= 0, "posix_openpt failed");
        assert_eq!(grantpt(fd), 0, "grantpt failed");
        assert_eq!(unlockpt(fd), 0, "unlockpt failed");
        // `ptsname` hands back a pointer into a static buffer, so two tests opening
        // a pty at once would read each other's name. `ptsname_r` fills ours.
        let mut name = [0 as std::ffi::c_char; 128];
        assert_eq!(
            ptsname_r(fd, name.as_mut_ptr(), name.len()),
            0,
            "ptsname_r failed"
        );
        let name = std::ffi::CStr::from_ptr(name.as_ptr());
        let path = std::path::PathBuf::from(name.to_str().unwrap());
        // Non-blocking: the master must be able to see the stop flag while no
        // client is writing.
        let flags = fcntl(fd, F_GETFL, 0);
        fcntl(fd, F_SETFL, flags | O_NONBLOCK);
        let file = <std::fs::File as FromRawFd>::from_raw_fd(fd);
        (file, path)
    }
}

/// Answers requests and loops sent packets back as events.
struct FakeDevice {
    stop: Arc<AtomicBool>,
    handle: Option<std::thread::JoinHandle<()>>,
}

impl FakeDevice {
    fn start(mut port: std::fs::File) -> Self {
        let stop = Arc::new(AtomicBool::new(false));
        let running = Arc::clone(&stop);
        let config = Arc::new(std::sync::Mutex::new(None));
        let sent = Arc::new(std::sync::Mutex::new(Vec::new()));
        let stats_period = Arc::new(std::sync::atomic::AtomicU32::new(0));
        let (cfg, snt, period) = (
            Arc::clone(&config),
            Arc::clone(&sent),
            Arc::clone(&stats_period),
        );

        let handle = std::thread::spawn(move || {
            let mut decoder = FrameDecoder::new();
            let mut buf = [0u8; 4096];
            let mut rx_active = false;
            while !running.load(Ordering::Relaxed) {
                let n = match port.read(&mut buf) {
                    Ok(0) => continue,
                    Ok(n) => n,
                    // EAGAIN: nothing written yet. EIO: the slave is closed.
                    Err(err)
                        if matches!(err.kind(), std::io::ErrorKind::WouldBlock)
                            || err.raw_os_error() == Some(5) =>
                    {
                        std::thread::sleep(Duration::from_millis(2));
                        continue;
                    }
                    Err(_) => break,
                };
                for payload in decoder.feed(&buf[..n]) {
                    let Ok(frame) = Frame::decode(&payload[..]) else {
                        continue;
                    };
                    let Some(proto::pb::flipperone::radio_modem::frame::Frame::Request(request)) =
                        frame.frame
                    else {
                        continue;
                    };
                    let mut response = Response {
                        id: request.id,
                        status: STATUS_OK,
                        error: String::new(),
                        response: None,
                    };
                    // Events the response is followed by, in the order the device
                    // sends them: the request's answer, then tx_done, then rx.
                    let mut after: Vec<Frame> = Vec::new();
                    match request.request {
                        Some(proto::request::Request::Ping(ping)) => {
                            response.response =
                                Some(response::Response::Ping(proto::PingResponse {
                                    payload: ping.payload,
                                }));
                        }
                        Some(proto::request::Request::GetDeviceInfo(_)) => {
                            response.response = Some(response::Response::DeviceInfo(DeviceInfo {
                                protocol_version: 1,
                                firmware_version: "r5".to_owned(),
                                git_hash: "f1c5f2e".to_owned(),
                                target: 150,
                                uid: b"\x01\x02\x03\x04\x05\x06\x07\x08".to_vec(),
                                max_payload: 255,
                                capabilities: 0x1f,
                                uptime: 1234,
                                freq_min_hz: 150_000_000,
                                freq_max_hz: 960_000_000,
                                power_min_dbm: -9,
                                power_max_dbm: 22,
                            }));
                        }
                        Some(proto::request::Request::GetRadioConfig(_)) => {
                            let cfg = cfg.lock().unwrap().clone();
                            response.response = Some(response::Response::RadioConfig(
                                proto::RadioConfigResponse { config: cfg },
                            ));
                        }
                        Some(proto::request::Request::SetRadioConfig(set)) => {
                            *cfg.lock().unwrap() = set.config.clone();
                            rx_active = false;
                        }
                        Some(proto::request::Request::Send(send)) => {
                            snt.lock().unwrap().push(send.data.clone());
                            response.response =
                                Some(response::Response::Send(SendResponse { queue_depth: 1 }));
                            after.push(Frame {
                                frame: Some(
                                    proto::pb::flipperone::radio_modem::frame::Frame::Event(
                                        proto::Event {
                                            event: Some(event::Event::TxDone(proto::TxDone {
                                                tx_id: send.tx_id,
                                                timestamp: 10,
                                                airtime: 92_000,
                                                status: STATUS_OK,
                                                queue_depth: 0,
                                            })),
                                        },
                                    ),
                                ),
                            });
                            after.push(Frame {
                                frame: Some(
                                    proto::pb::flipperone::radio_modem::frame::Frame::Event(
                                        proto::Event {
                                            event: Some(event::Event::RxPacket(proto::RxPacket {
                                                data: send.data,
                                                rssi: -60.5,
                                                snr: 8.25,
                                                frequency_error: -120,
                                                timestamp: 11,
                                                crc_ok: true,
                                                sequence: 7,
                                                channel: 0xff,
                                                frequency: 868_300_000,
                                            })),
                                        },
                                    ),
                                ),
                            });
                        }
                        Some(proto::request::Request::RxStart(_)) => rx_active = true,
                        Some(proto::request::Request::RxStop(_)) => rx_active = false,
                        Some(proto::request::Request::GetStats(_)) => {
                            response.response = Some(response::Response::Stats(RadioStats {
                                state: if rx_active { 1 } else { 0 },
                                uptime: 999,
                                rssi: -77.5,
                                ..RadioStats::default()
                            }));
                        }
                        Some(proto::request::Request::SetStatsPeriod(set)) => {
                            period.store(set.period_ms, Ordering::Relaxed);
                            response.response = Some(response::Response::StatsPeriod(
                                proto::SetStatsPeriodResponse {
                                    period_ms: set.period_ms,
                                },
                            ));
                        }
                        Some(proto::request::Request::RegisterRead(_)) => {
                            response.status = proto::Status::Unsupported as i32;
                        }
                        Some(_) => {}
                        None => response.status = proto::Status::Unsupported as i32,
                    }
                    let frame = Frame {
                        frame: Some(proto::pb::flipperone::radio_modem::frame::Frame::Response(
                            response,
                        )),
                    };
                    let _ = port.write_all(&encode_frame(&frame.encode_to_vec()).unwrap());
                    for event in after {
                        let _ = port.write_all(&encode_frame(&event.encode_to_vec()).unwrap());
                    }
                }
            }
        });

        Self {
            stop,
            handle: Some(handle),
        }
    }
}

impl Drop for FakeDevice {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }
}

fn device_and_client() -> (FakeDevice, RadioModemClient) {
    let (master, path) = open_pty();
    let device = FakeDevice::start(master);
    let client = RadioModemClient::open(&path).expect("open pty");
    (device, client)
}

#[test]
fn ping_echoes_the_payload() {
    let (_device, client) = device_and_client();
    let pong = client.ping(b"hello", Duration::from_secs(2)).unwrap();
    assert_eq!(pong, b"hello");
}

#[test]
fn device_info_is_decoded() {
    let (_device, client) = device_and_client();
    let info = client.get_device_info(Duration::from_secs(2)).unwrap();
    assert_eq!(info.firmware_version, "r5");
    assert_eq!(info.max_payload, 255);
    assert_eq!(info.uid.len(), 8);
}

#[test]
fn config_roundtrip() {
    let (_device, client) = device_and_client();
    let config = RadioConfig {
        frequency: 433_500_000,
        tx_power: 10,
        modulation: proto::Modulation::Fsk as i32,
        ..RadioConfig::default()
    };
    let applied = client
        .set_radio_config(config, Duration::from_secs(2))
        .unwrap();
    assert_eq!(applied.frequency, 433_500_000);
    assert_eq!(applied.modulation, proto::Modulation::Fsk as i32);
}

#[test]
fn sending_a_packet_delivers_both_events() {
    use std::sync::mpsc;
    let (_device, client) = device_and_client();
    let (tx, rx) = mpsc::channel();
    client.set_listener(Some(Box::new(move |event: &proto::Event| {
        let _ = tx.send(event.clone());
    })));

    let depth = client
        .send_packet(b"hello radio", 42, 0, Duration::from_secs(2))
        .unwrap();
    assert_eq!(depth, 1);

    let first = rx.recv_timeout(Duration::from_secs(2)).expect("tx_done");
    match first.event {
        Some(event::Event::TxDone(done)) => {
            assert_eq!(done.tx_id, 42);
            assert_eq!(done.airtime, 92_000);
        }
        other => panic!("expected tx_done, got {other:?}"),
    }
    let second = rx.recv_timeout(Duration::from_secs(2)).expect("rx_packet");
    match second.event {
        Some(event::Event::RxPacket(rx)) => {
            assert_eq!(rx.data, b"hello radio");
            assert!(rx.crc_ok);
            assert_eq!(rx.rssi, -60.5);
        }
        other => panic!("expected rx_packet, got {other:?}"),
    }
}

#[test]
fn rx_start_and_stop_move_the_device_state() {
    let (_device, client) = device_and_client();
    client.rx_start(0, false, Duration::from_secs(2)).unwrap();
    assert_eq!(client.get_stats(Duration::from_secs(2)).unwrap().state, 1);
    client.rx_stop(Duration::from_secs(2)).unwrap();
    assert_eq!(client.get_stats(Duration::from_secs(2)).unwrap().state, 0);
}

#[test]
fn stats_period_is_echoed() {
    let (_device, client) = device_and_client();
    assert_eq!(
        client
            .set_stats_period(250, Duration::from_secs(2))
            .unwrap(),
        250
    );
}

#[test]
fn a_refused_request_is_a_device_error() {
    let (_device, client) = device_and_client();
    let err = client
        .register_read(0x06c0, 1, Duration::from_secs(2))
        .unwrap_err();
    match err {
        radiomodem::ClientError::Device(device) => {
            assert_eq!(device.status, "STATUS_UNSUPPORTED");
        }
        other => panic!("expected a device error, got {other}"),
    }
}
