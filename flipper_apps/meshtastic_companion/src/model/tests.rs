use super::*;
use prost::Message;
use pb::from_radio::PayloadVariant as F;

const ME: u32 = 0x993e_6b9b;
const PEER: u32 = 0x9254_ffb0;

fn from(v: F) -> pb::FromRadio {
    pb::FromRadio { id: 0, payload_variant: Some(v) }
}

fn user(name: &str) -> pb::User {
    pb::User { long_name: name.into(), short_name: name[..2].into(), ..pb::User::default() }
}

/// A node that has sent its configuration.
fn ready() -> Model {
    let mut m = Model::new();
    m.start(7, 1_000);
    for v in [
        F::MyInfo(pb::MyNodeInfo { my_node_num: ME, ..Default::default() }),
        F::NodeInfo(pb::NodeInfo { num: ME, user: Some(user("Sk5")), ..Default::default() }),
        F::NodeInfo(pb::NodeInfo { num: PEER, user: Some(user("Heltec")), snr: 7.25, hops_away: Some(0), ..Default::default() }),
        F::Channel(pb::Channel { index: 0, role: pb::channel::Role::Primary as i32, settings: Some(pb::ChannelSettings { psk: vec![1], ..Default::default() }) }),
        F::Config(pb::Config {
            payload_variant: Some(pb::config::PayloadVariant::Lora(pb::config::LoRaConfig { use_preset: true, hop_limit: 3, ..Default::default() })),
        }),
        F::ConfigCompleteId(7),
    ] {
        m.on_from_radio(from(v), 0, 1_000);
    }
    // the node's clock is set as the configuration completes
    let out = m.take_outbox();
    assert!(matches!(&out[0].payload_variant, Some(pb::to_radio::PayloadVariant::Packet(p)) if p.to == ME));
    m
}

fn text_packet(from: u32, to: u32, id: u32, text: &str) -> pb::FromRadio {
    from_packet(pb::MeshPacket {
        from,
        to,
        id,
        rx_time: 1_234,
        rx_snr: 6.5,
        hop_start: 3,
        hop_limit: 2,
        payload_variant: Some(pb::mesh_packet::PayloadVariant::Decoded(pb::Data {
            portnum: pb::PortNum::TextMessageApp as i32,
            payload: text.as_bytes().to_vec(),
            ..Default::default()
        })),
        ..Default::default()
    })
}

fn from_packet(p: pb::MeshPacket) -> pb::FromRadio {
    from(F::Packet(p))
}

fn routing(from: u32, request_id: u32, error: i32) -> pb::FromRadio {
    let r = pb::Routing { variant: Some(pb::routing::Variant::ErrorReason(error)) };
    from_packet(pb::MeshPacket {
        from,
        to: ME,
        payload_variant: Some(pb::mesh_packet::PayloadVariant::Decoded(pb::Data {
            portnum: pb::PortNum::RoutingApp as i32,
            payload: r.encode_to_vec(),
            request_id,
            ..Default::default()
        })),
        ..Default::default()
    })
}

#[test]
fn the_configuration_makes_the_link_ready() {
    let m = ready();
    assert_eq!(m.link, Link::Ready);
    assert_eq!(m.my_num, Some(ME));
    assert_eq!(m.node_name(PEER), "Heltec");
    // an unnamed primary channel is named after its preset
    assert_eq!(m.channel_name(0), "LongFast");
    assert_eq!(m.nodes_by_heard().len(), 1);
}

#[test]
fn messages_land_in_their_conversation() {
    let mut m = ready();
    m.on_from_radio(text_packet(PEER, BROADCAST, 1, "привет всем"), 0, 2_000);
    m.on_from_radio(text_packet(PEER, ME, 2, "лично"), 0, 2_000);
    // the same packet heard again is not a second message
    m.on_from_radio(text_packet(PEER, ME, 2, "лично"), 0, 2_000);
    let ch = &m.chats[&ChatId::Channel(0)];
    assert_eq!((ch.msgs[0].text.as_str(), ch.msgs[0].hops, ch.unread), ("привет всем", Some(1), 1));
    assert_eq!(m.chats[&ChatId::Direct(PEER)].msgs.len(), 1);
    assert_eq!(m.nodes[&PEER].snr, 6.5);
}

#[test]
fn a_direct_message_is_delivered_by_its_destination() {
    let mut m = ready();
    assert!(m.send_text(ChatId::Direct(PEER), " hi "));
    let out = m.take_outbox();
    let Some(pb::to_radio::PayloadVariant::Packet(p)) = &out[0].payload_variant else { panic!() };
    assert_eq!((p.to, p.want_ack, p.hop_limit), (PEER, true, 3));
    let id = p.id;
    m.on_from_radio(from(F::QueueStatus(pb::QueueStatus { res: 0, free: 15, maxlen: 16, mesh_packet_id: id })), 10, 2_000);
    assert_eq!(m.chats[&ChatId::Direct(PEER)].msgs[0].status, Status::Sent);
    // a relay's ACK first, then the destination's
    m.on_from_radio(routing(ME, id, 0), 20, 2_000);
    assert_eq!(m.chats[&ChatId::Direct(PEER)].msgs[0].status, Status::Relayed);
    m.on_from_radio(routing(PEER, id, 0), 30, 2_000);
    assert_eq!(m.chats[&ChatId::Direct(PEER)].msgs[0].status, Status::Delivered);
}

#[test]
fn a_nak_or_silence_fails_a_message() {
    let mut m = ready();
    m.send_text(ChatId::Direct(PEER), "lost");
    let id = match &m.take_outbox()[0].payload_variant {
        Some(pb::to_radio::PayloadVariant::Packet(p)) => p.id,
        _ => panic!(),
    };
    // MAX_RETRANSMIT
    m.on_from_radio(routing(ME, id, 5), 10, 2_000);
    assert_eq!(m.chats[&ChatId::Direct(PEER)].msgs[0].status, Status::Failed(5));
    m.send_text(ChatId::Channel(0), "nobody");
    m.take_outbox();
    m.tick(ACK_TIMEOUT_MS + 100);
    assert_eq!(m.chats[&ChatId::Channel(0)].msgs[0].status, Status::Failed(0));
}

#[test]
fn history_round_trip() {
    let mut m = ready();
    m.send_text(ChatId::Channel(0), "kept");
    let json = m.save();
    let mut n = Model::new();
    n.load(&json);
    let msg = &n.chats[&ChatId::Channel(0)].msgs[0];
    assert_eq!((msg.text.as_str(), msg.status), ("kept", Status::Failed(0)));
}

fn sent_id(m: &mut Model) -> u32 {
    match &m.take_outbox()[0].payload_variant {
        Some(pb::to_radio::PayloadVariant::Packet(p)) => p.id,
        _ => panic!(),
    }
}

#[test]
fn a_traceroute_is_waited_for_until_answered_or_refused() {
    let mut m = ready();
    assert!(m.traceroute(PEER));
    let id = sent_id(&mut m);
    assert!(m.waiting(PEER, pb::PortNum::TracerouteApp));
    let r = pb::RouteDiscovery { route: vec![0x1234], snr_towards: vec![26, -128], route_back: vec![], snr_back: vec![-10] };
    m.on_from_radio(
        from_packet(pb::MeshPacket {
            from: PEER,
            to: ME,
            rx_time: 1_500,
            payload_variant: Some(pb::mesh_packet::PayloadVariant::Decoded(pb::Data {
                portnum: pb::PortNum::TracerouteApp as i32,
                payload: r.encode_to_vec(),
                request_id: id,
                ..Default::default()
            })),
            ..Default::default()
        }),
        10,
        2_000,
    );
    assert!(!m.waiting(PEER, pb::PortNum::TracerouteApp));
    let t = &m.traces[&PEER];
    assert_eq!((t.to.clone(), t.snr_to.clone(), t.snr_back.clone(), t.at), (vec![0x1234], vec![Some(6.5), None], vec![Some(-2.5)], 1_500));

    // refused by our node: the reason is told and nothing is waited for
    m.traceroute(PEER);
    let id = sent_id(&mut m);
    m.on_from_radio(routing(PEER, id, 8), 20, 2_000);
    assert!(!m.waiting(PEER, pb::PortNum::TracerouteApp));
    assert_eq!(m.refusal(PEER, pb::PortNum::TracerouteApp), Some(8));
    assert_eq!(m.refusal(PEER, pb::PortNum::PositionApp), None);

    // unanswered, it stops being waited for after a while
    m.traceroute(PEER);
    m.take_outbox();
    m.tick(ASK_TIMEOUT_MS + 100);
    assert!(!m.waiting(PEER, pb::PortNum::TracerouteApp));
    assert_eq!(m.refusal(PEER, pb::PortNum::TracerouteApp), Some(0));
}

#[test]
fn a_traceroute_answer_gets_our_own_snr_for_the_last_hop_back() {
    let mut m = ready();
    m.traceroute(PEER);
    let id = sent_id(&mut m);
    // answered directly by a node with the module; our modem has none to add the last SNR
    let r = pb::RouteDiscovery { route: vec![], snr_towards: vec![30], route_back: vec![], snr_back: vec![] };
    m.on_from_radio(
        from_packet(pb::MeshPacket {
            from: PEER,
            to: ME,
            rx_snr: 5.25,
            payload_variant: Some(pb::mesh_packet::PayloadVariant::Decoded(pb::Data {
                portnum: pb::PortNum::TracerouteApp as i32,
                payload: r.encode_to_vec(),
                request_id: id,
                ..Default::default()
            })),
            ..Default::default()
        }),
        10,
        2_000,
    );
    let t = &m.traces[&PEER];
    assert_eq!((t.snr_to.clone(), t.snr_back.clone()), (vec![Some(7.5)], vec![Some(5.25)]));
}
