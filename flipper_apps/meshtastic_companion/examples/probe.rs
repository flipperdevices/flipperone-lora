//! Ask a Meshtastic node on the bench for its whole configuration and print what comes back.
//!
//!     cargo run --example probe
//!     cargo run --example probe -- trace 69a732b5    # then a traceroute, and a minute of what comes
use meshtastic_companion::proto::{self, pb, Deframer};
use meshtastic_companion::serial::{self, Port};
use pb::from_radio::PayloadVariant as F;
use std::time::{Duration, Instant};

fn main() {
    let ports = serial::find().expect("no radio modem on USB");
    let mut port = Port::open(&ports.mesh).expect("open the mesh console");
    port.write_all(&proto::wake()).unwrap();
    std::thread::sleep(Duration::from_millis(100));
    let nonce = 0x1234_5678;
    port.write_all(&proto::frame(&pb::ToRadio { payload_variant: Some(pb::to_radio::PayloadVariant::WantConfigId(nonce)) }))
        .unwrap();
    let args: Vec<String> = std::env::args().skip(1).collect();
    let trace = match args.as_slice() {
        [cmd, hex] if cmd == "trace" => Some(u32::from_str_radix(hex.trim_start_matches('!'), 16).expect("node number in hex")),
        _ => None,
    };
    let mut d = Deframer::default();
    let mut buf = [0u8; 1024];
    let begun = Instant::now();
    let until = Duration::from_secs(if trace.is_some() { 75 } else { 15 });
    while begun.elapsed() < until {
        let n = port.read(&mut buf, Duration::from_millis(100)).unwrap();
        for msg in d.push(&buf[..n]) {
            let t = format!("{:6.2}s", begun.elapsed().as_secs_f32());
            match msg.payload_variant {
                Some(F::MyInfo(m)) => println!("{t} my_info node {:08x} reboots {}", m.my_node_num, m.reboot_count),
                Some(F::Metadata(m)) => println!("{t} metadata fw {} hw {} role {}", m.firmware_version, m.hw_model, m.role),
                Some(F::NodeInfo(n)) => println!(
                    "{t} node {:08x} {:?} snr {} heard {} hops {:?} fav {}",
                    n.num,
                    n.user.as_ref().map(|u| (u.long_name.clone(), u.short_name.clone())),
                    n.snr,
                    n.last_heard,
                    n.hops_away,
                    n.is_favorite
                ),
                Some(F::Channel(c)) => println!(
                    "{t} channel {} role {} {:?}",
                    c.index,
                    c.role,
                    c.settings.as_ref().map(|s| (s.name.clone(), s.psk.len()))
                ),
                Some(F::Config(c)) => println!("{t} config {:?}", c.payload_variant.map(|v| format!("{v:?}").chars().take(160).collect::<String>())),
                Some(F::ModuleConfig(c)) => println!("{t} module {}", format!("{:?}", c.payload_variant).chars().take(100).collect::<String>()),
                Some(F::ConfigCompleteId(id)) => {
                    println!("{t} config complete {id:#x}");
                    if let Some(to) = trace {
                        let p = pb::MeshPacket {
                            to,
                            id: 0x5eed_0001,
                            want_ack: true,
                            hop_limit: 3,
                            payload_variant: Some(pb::mesh_packet::PayloadVariant::Decoded(pb::Data {
                                portnum: pb::PortNum::TracerouteApp as i32,
                                want_response: true,
                                ..Default::default()
                            })),
                            ..Default::default()
                        };
                        port.write_all(&proto::frame(&pb::ToRadio { payload_variant: Some(pb::to_radio::PayloadVariant::Packet(p)) })).unwrap();
                        println!("{t} traceroute to {to:08x} sent, id 0x5eed0001");
                    }
                }
                Some(F::QueueStatus(q)) => println!("{t} queue {q:?}"),
                Some(F::Packet(p)) => println!(
                    "{t} packet from {:08x} to {:08x} ch {} hops {}/{} {:?}",
                    p.from,
                    p.to,
                    p.channel,
                    p.hop_limit,
                    p.hop_start,
                    p.payload_variant.map(|v| format!("{v:?}").chars().take(220).collect::<String>())
                ),
                Some(other) => println!("{t} {}", format!("{other:?}").chars().take(120).collect::<String>()),
                None => println!("{t} empty"),
            }
        }
    }
}
