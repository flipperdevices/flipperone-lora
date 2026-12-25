//! The mesh's nodes: what the node's database says of them, kept up to date from what is
//! heard.

use super::*;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Node {
    pub num: u32,
    pub long_name: String,
    pub short_name: String,
    pub hw_model: i32,
    pub role: i32,
    pub has_key: bool,
    pub last_heard: u32,
    pub snr: f32,
    pub hops: Option<u32>,
    pub via_mqtt: bool,
    /// Position in Meshtastic's units, 1e-7 of a degree.
    pub lat_i: Option<i32>,
    pub lon_i: Option<i32>,
    pub alt: Option<i32>,
    pub battery: Option<u32>,
    pub voltage: Option<f32>,
    pub ch_util: Option<f32>,
    pub air_util: Option<f32>,
    pub uptime: Option<u32>,
    pub favorite: bool,
    pub ignored: bool,
}

impl Node {
    pub fn from_info(n: &pb::NodeInfo) -> Self {
        let mut node = Node { num: n.num, ..Node::default() };
        node.update_info(n);
        node
    }

    pub fn update_info(&mut self, n: &pb::NodeInfo) {
        if let Some(u) = n.user.as_ref() {
            self.update_user(u);
        }
        if let Some(p) = n.position.as_ref() {
            self.update_position(p);
        }
        if let Some(m) = n.device_metrics.as_ref() {
            self.update_metrics(m);
        }
        self.last_heard = n.last_heard;
        self.snr = n.snr;
        self.hops = n.hops_away;
        self.via_mqtt = n.via_mqtt;
        self.favorite = n.is_favorite;
        self.ignored = n.is_ignored;
    }

    pub fn update_user(&mut self, u: &pb::User) {
        self.long_name = u.long_name.clone();
        self.short_name = u.short_name.clone();
        self.hw_model = u.hw_model;
        self.role = u.role;
        self.has_key = u.public_key.len() == 32;
    }

    pub fn update_position(&mut self, p: &pb::Position) {
        if p.latitude_i.is_some() || p.longitude_i.is_some() {
            (self.lat_i, self.lon_i) = (p.latitude_i, p.longitude_i);
        }
        if p.altitude.is_some() {
            self.alt = p.altitude;
        }
    }

    pub fn update_metrics(&mut self, m: &pb::DeviceMetrics) {
        self.battery = m.battery_level.or(self.battery);
        self.voltage = m.voltage.or(self.voltage);
        self.ch_util = m.channel_utilization.or(self.ch_util);
        self.air_util = m.air_util_tx.or(self.air_util);
        self.uptime = m.uptime_seconds.or(self.uptime);
    }

    /// Latitude and longitude in degrees, when the node has told its position.
    pub fn position(&self) -> Option<(f64, f64)> {
        Some((f64::from(self.lat_i?) * 1e-7, f64::from(self.lon_i?) * 1e-7))
    }
}

/// A traceroute's answer: the nodes on the way there and back, with the SNR each hop was
/// heard at (dB; None where it was not measured).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Trace {
    pub to: Vec<u32>,
    pub snr_to: Vec<Option<f32>>,
    pub back: Vec<u32>,
    pub snr_back: Vec<Option<f32>>,
    pub at: u32,
}

impl Trace {
    pub fn from(r: &pb::RouteDiscovery, at: u32) -> Self {
        let snr = |v: &Vec<i32>| v.iter().map(|s| (*s != -128).then_some(*s as f32 / 4.0)).collect();
        Trace { to: r.route.clone(), snr_to: snr(&r.snr_towards), back: r.route_back.clone(), snr_back: snr(&r.snr_back), at }
    }
}

impl Model {
    pub(super) fn node_mut(&mut self, num: u32) -> &mut Node {
        self.nodes.entry(num).or_insert_with(|| Node { num, ..Node::default() })
    }

    /// A request to a node, answered on the same port.
    fn ask(&mut self, num: u32, port: pb::PortNum, payload: Vec<u8>) -> bool {
        if !self.ready() || num == 0 {
            return false;
        }
        let id = random_id();
        let hop_limit = self.lora().map_or(3, |l| l.hop_limit).max(1);
        self.send_packet(pb::MeshPacket {
            to: num,
            id,
            want_ack: true,
            hop_limit,
            payload_variant: Some(pb::mesh_packet::PayloadVariant::Decoded(pb::Data {
                portnum: port as i32,
                payload,
                want_response: true,
                ..pb::Data::default()
            })),
            ..pb::MeshPacket::default()
        });
        self.asked.push((id, num, port as i32, self.now));
        if self.asked.len() > 32 {
            self.asked.remove(0);
        }
        true
    }

    /// The firmware allows one every 30 s; it says so when asked sooner.
    pub fn traceroute(&mut self, num: u32) -> bool {
        use prost::Message;
        let ok = self.ask(num, pb::PortNum::TracerouteApp, pb::RouteDiscovery::default().encode_to_vec());
        if ok {
            self.note("Traceroute sent");
        }
        ok
    }

    pub fn request_position(&mut self, num: u32) -> bool {
        let ok = self.ask(num, pb::PortNum::PositionApp, Vec::new());
        if ok {
            self.note("Position request sent");
        }
        ok
    }

    /// Send our user record and ask for theirs: how two nodes learn each other's keys, which
    /// direct messages need.
    pub fn exchange_user_info(&mut self, num: u32) -> bool {
        use prost::Message;
        let Some(user) = self.my_user.clone() else { return false };
        let ok = self.ask(num, pb::PortNum::NodeinfoApp, user.encode_to_vec());
        if ok {
            self.note("User info sent");
        }
        ok
    }

    /// Whether a `port` request to `num` is still waiting for its answer.
    pub fn waiting(&self, num: u32, port: pb::PortNum) -> bool {
        self.asked.iter().any(|a| a.1 == num && a.2 == port as i32 && self.now.saturating_sub(a.3) < ASK_TIMEOUT_MS)
    }

    /// A request the mesh or our node turned down: nothing will answer it. The reason is
    /// kept for a notice's while, for the row the request was made from.
    pub(super) fn refused(&mut self, id: u32, error: i32) {
        let Some(i) = self.asked.iter().position(|a| a.0 == id) else { return };
        let (_, num, port, _) = self.asked.remove(i);
        self.refusals.retain(|r| (r.0, r.1) != (num, port));
        self.refusals.push((num, port, error, self.now));
        if self.refusals.len() > 8 {
            self.refusals.remove(0);
        }
        self.changed();
    }

    /// The routing error the last `port` request to `num` was turned down with, while that
    /// is fresh.
    pub fn refusal(&self, num: u32, port: pb::PortNum) -> Option<i32> {
        self.refusals
            .iter()
            .find(|r| r.0 == num && r.1 == port as i32 && self.now.saturating_sub(r.3) < NOTICE_MS)
            .map(|r| r.2)
    }

    /// Whether `id` answers something we asked `from`, which is then forgotten.
    pub(super) fn answered(&mut self, id: u32, from: u32) -> bool {
        let found = self.asked.iter().position(|a| a.0 == id && a.1 == from);
        if let Some(i) = found {
            self.asked.remove(i);
        }
        found.is_some()
    }

    /// The nodes in the order the list shows them: favourites first, then by when they were
    /// last heard.
    pub fn nodes_by_heard(&self) -> Vec<&Node> {
        let mut list: Vec<&Node> = self.nodes.values().filter(|n| Some(n.num) != self.my_num).collect();
        list.sort_by(|a, b| b.favorite.cmp(&a.favorite).then(b.last_heard.cmp(&a.last_heard)));
        list
    }
}
