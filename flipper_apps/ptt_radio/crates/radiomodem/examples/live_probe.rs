//! Probe: the Rust client against a live board.

use std::time::Duration;

use radiomodem::{ports, RadioModemClient};

fn main() -> anyhow::Result<()> {
    for port in ports::discover_ports() {
        println!(
            "{:?} interface={:?} serial={:?} vid={:04x?} pid={:04x?}",
            port.device, port.interface, port.serial, port.vid, port.pid
        );
    }
    let path = ports::find_port(ports::PortKind::Rpc).expect("an RPC port");
    println!("rpc port: {}", path.display());
    let client = RadioModemClient::open(&path)?;
    let info = client.get_device_info(Duration::from_secs(2))?;
    println!(
        "firmware {} hash {} proto {} uid {:02x?} uptime {} ms",
        info.firmware_version, info.git_hash, info.protocol_version, info.uid, info.uptime
    );
    let config = client.get_radio_config(Duration::from_secs(2))?;
    println!(
        "config: freq {} Hz power {} dBm modulation {}",
        config.frequency, config.tx_power, config.modulation
    );
    println!("ping: {:?}", client.ping(b"rust", Duration::from_secs(1))?);
    let pong = client.get_stats(Duration::from_secs(2))?;
    println!(
        "stats: state {} rx {} tx {} rssi {:.1}",
        pong.state, pong.rx_packets, pong.tx_packets, pong.rssi
    );
    let (tx, rx, crc) = client.counters();
    println!("transport: tx {tx} frames rx {rx} frames crc errors {crc}");
    Ok(())
}
