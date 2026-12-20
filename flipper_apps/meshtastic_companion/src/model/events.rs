//! What the node says, as it changes the model.

use super::*;
use pb::from_radio::PayloadVariant as F;

impl Model {
    pub fn on_from_radio(&mut self, msg: pb::FromRadio, now_ms: u64, now_unix: u32) {
        self.now = now_ms;
        self.now_unix = now_unix;
        match msg.payload_variant {
            Some(F::MyInfo(m)) => self.my_num = Some(m.my_node_num),
            Some(F::Metadata(m)) => self.metadata = Some(m),
            Some(F::NodeInfo(n)) if Some(n.num) == self.my_num && n.user.is_some() => {
                self.my_user = n.user.clone();
                match self.nodes.get_mut(&n.num) {
                    Some(node) => node.update_info(&n),
                    None => {
                        self.nodes.insert(n.num, Node::from_info(&n));
                    }
                }
            }
            Some(F::NodeInfo(n)) => match self.nodes.get_mut(&n.num) {
                Some(node) => node.update_info(&n),
                None => {
                    self.nodes.insert(n.num, Node::from_info(&n));
                }
            },
            Some(F::Channel(c)) => {
                self.channels.retain(|old| old.index != c.index);
                self.channels.push(c);
                self.channels.sort_by_key(|c| c.index);
            }
            Some(F::Config(c)) => {
                if let Some(v) = c.payload_variant {
                    self.put_config(v);
                }
            }
            Some(F::ModuleConfig(c)) => {
                if let Some(v) = c.payload_variant {
                    self.put_module(v);
                }
            }
            Some(F::ConfigCompleteId(id)) => {
                if id == self.nonce {
                    self.set_link(Link::Ready);
                    // the modem has no clock: ours, so packets and nodes get their times
                    let now = self.now_unix;
                    self.set_time(now);
                }
            }
            Some(F::Rebooted(_)) => self.restart = true,
            Some(F::ClientNotification(n)) => {
                // one about a request of ours means the node did not send it
                if let Some(id) = n.reply_id {
                    self.asked.retain(|a| a.0 != id);
                }
                self.note(&n.message);
            }
            Some(F::QueueStatus(q)) => self.on_queue_status(&q),
            Some(F::Packet(p)) => self.on_packet(p),
            _ => return,
        }
        self.changed();
    }

    fn on_packet(&mut self, p: pb::MeshPacket) {
        let Some(pb::mesh_packet::PayloadVariant::Decoded(data)) = p.payload_variant.clone() else { return };
        // what being heard says of the sender
        if p.from != 0 && Some(p.from) != self.my_num {
            let hops = (p.hop_start >= p.hop_limit && p.hop_start > 0).then(|| p.hop_start - p.hop_limit);
            let node = self.node_mut(p.from);
            if p.rx_time != 0 {
                node.last_heard = p.rx_time;
            }
            if p.rx_snr != 0.0 {
                node.snr = p.rx_snr;
            }
            if hops.is_some() {
                node.hops = hops;
            }
            node.via_mqtt = p.via_mqtt;
        }
        use prost::Message;
        match pb::PortNum::try_from(data.portnum) {
            Ok(pb::PortNum::TextMessageApp) => self.on_text(&p, &data),
            Ok(pb::PortNum::RoutingApp) => {
                if let Ok(r) = pb::Routing::decode(data.payload.as_slice()) {
                    self.on_routing(&p, &data, &r);
                }
            }
            Ok(pb::PortNum::NodeinfoApp) => {
                if let Ok(u) = pb::User::decode(data.payload.as_slice()) {
                    self.node_mut(p.from).update_user(&u);
                    if data.request_id != 0 {
                        self.answered(data.request_id, p.from);
                    }
                }
            }
            Ok(pb::PortNum::PositionApp) => {
                if let Ok(pos) = pb::Position::decode(data.payload.as_slice()) {
                    self.node_mut(p.from).update_position(&pos);
                    if data.request_id != 0 && self.answered(data.request_id, p.from) {
                        self.note("Position received");
                    }
                }
            }
            Ok(pb::PortNum::TelemetryApp) => match pb::Telemetry::decode(data.payload.as_slice()).map(|t| t.variant) {
                Ok(Some(pb::telemetry::Variant::DeviceMetrics(m))) => self.node_mut(p.from).update_metrics(&m),
                Ok(Some(pb::telemetry::Variant::LocalStats(s))) if Some(p.from) == self.my_num || p.from == 0 => {
                    self.stats = Some(s)
                }
                _ => {}
            },
            Ok(pb::PortNum::TracerouteApp) if data.request_id != 0 && self.answered(data.request_id, p.from) => {
                if let Ok(mut r) = pb::RouteDiscovery::decode(data.payload.as_slice()) {
                    // the last hop's SNR, which a node with the traceroute module adds as the
                    // answer reaches it: the modem's build leaves the module out
                    if r.snr_back.len() <= r.route_back.len() {
                        r.snr_back.push((p.rx_snr * 4.0).round() as i32);
                    }
                    let trace = Trace::from(&r, if p.rx_time != 0 { p.rx_time } else { self.now_unix });
                    self.traces.insert(p.from, trace);
                    self.note("Traceroute answered");
                }
            }
            _ => {}
        }
    }
}
