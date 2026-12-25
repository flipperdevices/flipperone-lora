//! Changing the node: admin messages to it, as the official clients send them.
//!
//! Settings go in a transaction (`begin_edit_settings`, the changes, `commit_edit_settings`),
//! and the node reboots when it commits; channel, node-list, position and time changes apply
//! without one and without a reboot.

use super::*;
use pb::admin_message::PayloadVariant as A;
use prost::Message;

impl Model {
    /// An admin message to our own node.
    fn admin(&mut self, v: A) -> bool {
        let Some(me) = self.my_num else { return false };
        if !self.ready() {
            return false;
        }
        let msg = pb::AdminMessage { session_passkey: Vec::new(), payload_variant: Some(v) };
        self.send_packet(pb::MeshPacket {
            to: me,
            id: random_id(),
            want_ack: true,
            payload_variant: Some(pb::mesh_packet::PayloadVariant::Decoded(pb::Data {
                portnum: pb::PortNum::AdminApp as i32,
                payload: msg.encode_to_vec(),
                want_response: true,
                ..pb::Data::default()
            })),
            ..pb::MeshPacket::default()
        });
        true
    }

    /// Settings that need the node to restart, in one transaction; the node reboots a few
    /// seconds after and the link starts again.
    fn transaction(&mut self, changes: Vec<A>) -> bool {
        if !self.admin(A::BeginEditSettings(true)) {
            return false;
        }
        for c in changes {
            self.admin(c);
        }
        self.admin(A::CommitEditSettings(true));
        self.note("Saved; the node restarts");
        true
    }

    /// Shown as saved at once; the node sends it back the same after its restart.
    pub fn save_config(&mut self, v: pb::config::PayloadVariant) -> bool {
        let ok = self.transaction(vec![A::SetConfig(pb::Config { payload_variant: Some(v.clone()) })]);
        if ok {
            self.put_config(v);
        }
        ok
    }

    pub fn save_module(&mut self, v: pb::module_config::PayloadVariant) -> bool {
        let ok = self.transaction(vec![A::SetModuleConfig(pb::ModuleConfig { payload_variant: Some(v.clone()) })]);
        if ok {
            self.put_module(v);
        }
        ok
    }

    pub(super) fn put_config(&mut self, v: pb::config::PayloadVariant) {
        let kind = std::mem::discriminant(&v);
        self.config.retain(|old| std::mem::discriminant(old) != kind);
        self.config.push(v);
    }

    pub(super) fn put_module(&mut self, v: pb::module_config::PayloadVariant) {
        let kind = std::mem::discriminant(&v);
        self.modules.retain(|old| std::mem::discriminant(old) != kind);
        self.modules.push(v);
    }

    pub fn save_owner(&mut self, long_name: &str, short_name: &str, unmessagable: bool) -> bool {
        let Some(me) = self.me().cloned() else { return false };
        let user = pb::User {
            id: format!("!{:08x}", me.num),
            long_name: clip(long_name.trim(), 39).to_string(),
            short_name: clip(short_name.trim(), 4).to_string(),
            hw_model: me.hw_model,
            role: me.role,
            is_unmessagable: Some(unmessagable),
            ..pb::User::default()
        };
        self.transaction(vec![A::SetOwner(user)])
    }

    /// A channel slot, changed at once and without a reboot.
    pub fn save_channel(&mut self, c: pb::Channel) -> bool {
        let ok = self.admin(A::SetChannel(c.clone()));
        if ok {
            self.channels.retain(|old| old.index != c.index);
            self.channels.push(c);
            self.channels.sort_by_key(|c| c.index);
            self.changed();
        }
        ok
    }

    /// The node's clock, from ours: it has no clock of its own.
    pub fn set_time(&mut self, unix: u32) -> bool {
        self.admin(A::SetTimeOnly(unix))
    }

    /// Degrees; the node also turns fixed position on and tells the mesh.
    pub fn set_fixed_position(&mut self, lat: f64, lon: f64, alt: i32) -> bool {
        let pos = pb::Position {
            latitude_i: Some((lat * 1e7).round() as i32),
            longitude_i: Some((lon * 1e7).round() as i32),
            altitude: Some(alt),
            time: self.now_unix,
            ..pb::Position::default()
        };
        self.admin(A::SetFixedPosition(pos))
    }

    pub fn reboot(&mut self) -> bool {
        let ok = self.admin(A::RebootSeconds(2));
        if ok {
            self.note("The node restarts");
        }
        ok
    }

    /// `keep_favourites` keeps the favourite nodes, as the web client always does.
    pub fn reset_nodedb(&mut self, keep_favourites: bool) -> bool {
        self.admin(A::NodedbReset(keep_favourites))
    }

    pub fn factory_reset_config(&mut self) -> bool {
        self.admin(A::FactoryResetConfig(1))
    }

    pub fn factory_reset_device(&mut self) -> bool {
        self.admin(A::FactoryResetDevice(1))
    }

    pub fn set_favourite(&mut self, num: u32, on: bool) -> bool {
        let ok = self.admin(if on { A::SetFavoriteNode(num) } else { A::RemoveFavoriteNode(num) });
        if ok {
            self.node_mut(num).favorite = on;
            self.changed();
        }
        ok
    }

    pub fn set_ignored(&mut self, num: u32, on: bool) -> bool {
        let ok = self.admin(if on { A::SetIgnoredNode(num) } else { A::RemoveIgnoredNode(num) });
        if ok {
            self.node_mut(num).ignored = on;
            self.changed();
        }
        ok
    }

    pub fn remove_node(&mut self, num: u32) -> bool {
        let ok = self.admin(A::RemoveByNodenum(num));
        if ok {
            self.nodes.remove(&num);
            self.changed();
        }
        ok
    }

    /// Tell the mesh who we are now, without waiting for the node's own schedule: the
    /// heartbeat with nonce 1 is the firmware's "nodeinfo ping".
    pub fn broadcast_node_info(&mut self) -> bool {
        if !self.ready() {
            return false;
        }
        self.outbox.push(pb::ToRadio { payload_variant: Some(pb::to_radio::PayloadVariant::Heartbeat(pb::Heartbeat { nonce: 1 })) });
        self.note("Node info sent");
        true
    }
}
