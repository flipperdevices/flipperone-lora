//! The node's own command line, and the list of its commands.

use super::*;

/// The node's own command line, as companion_radio's `handleCommand` takes it: the command,
/// what it is followed by (empty when nothing), and what it does.
pub(super) const NODE_COMMANDS: &[(&str, &str, &str)] = &[
    ("ver", "", "Firmware version and build date of the node."),
    ("board", "", "The board the node's firmware runs on."),
    ("get name", "", "The node's name, as its adverts carry it."),
    ("set name", "<name>", "Renames the node. Others see the new name with its next advert."),
    ("get radio", "", "Frequency in MHz, bandwidth in kHz, spreading factor and coding rate."),
    ("set radio", "<MHz>,<kHz>,<SF>,<CR>", "Radio settings, e.g. 868.731,62.5,9,5. They take effect after a reboot; Radio Settings applies them at once."),
    ("get freq", "", "The frequency, in MHz."),
    ("get tx", "", "Transmit power, in dBm."),
    ("set tx", "<dBm>", "Transmit power in dBm, -9 and up. These modules are not run above 14."),
    ("get radio.rxgain", "", "Whether the receiver's boosted gain is on."),
    ("set radio.rxgain", "on|off", "Boosted receiver gain: hears weaker signals for a little more current."),
    ("get cad", "", "Whether the node listens for a busy channel before it sends."),
    ("set cad", "on|off", "Listen before talk: hold a transmission while another node is on the air."),
    ("get int.thresh", "", "The interference threshold the noise floor calibration uses."),
    ("set int.thresh", "<n>", "Interference threshold for the noise floor calibration; 0 turns it off."),
    ("get agc.reset.interval", "", "How often the receiver's gain control is reset, in seconds."),
    ("set agc.reset.interval", "<s>", "Reset the receiver's gain control every so many seconds, 0 to 1020 in steps of 4; 0 never."),
    ("get dutycycle", "", "The share of time the node may transmit, in percent."),
    ("set dutycycle", "<1-100>", "Limit transmitting to this share of the time, in percent. The same setting as af."),
    ("get af", "", "Airtime factor: the node transmits at most 1/(1+af) of the time."),
    ("set af", "<0-9>", "Airtime factor, 0 to 9: 1 lets it transmit half the time, 0 without limit."),
    ("get rxdelay", "", "Base of the delay before passing on a heard flood, weighted by its signal."),
    ("set rxdelay", "<0-20>", "Base of the delay before passing on a heard flood: stronger signals wait longer, so distant nodes go first. 0 off."),
    ("get txdelay", "", "Random delay before resending a flood, in packet airtimes."),
    ("set txdelay", "<0-2>", "Random delay before resending a flood, in packet airtimes; 0.5 by default."),
    ("get direct.txdelay", "", "Random delay before resending a direct packet, in packet airtimes."),
    ("set direct.txdelay", "<0-2>", "Random delay before resending a direct packet, in packet airtimes; 0.2 by default."),
    ("get path.hash.mode", "", "How many bytes of each node's key a path records: mode 0, 1, 2 for 1, 2, 3."),
    ("set path.hash.mode", "0|1|2", "Path hashes of 1, 2 or 3 bytes. Longer ones tell nodes apart in big meshes but fit fewer hops."),
    ("get multi.acks", "", "Whether a direct message's ACK is sent twice."),
    ("set multi.acks", "0|1", "Send each ACK for a direct message twice, so it is lost less often."),
    ("get tz.offset", "", "The time zone offset the node shows times in, in hours."),
    ("set tz.offset", "<hours>", "The node's time zone offset from UTC, in hours, e.g. 3."),
    ("get adc.multiplier", "", "The scale the battery voltage reading is multiplied by."),
    ("set adc.multiplier", "<k>", "Calibrate the battery voltage reading by this factor."),
    ("reboot", "", "Restart the radio module. The app reconnects by itself."),
];

/// A repeater's command line, as a logged-in admin sends it (CommonCLI's `handleCommand`,
/// docs/cli_commands.md): the command, what it takes, what it does. Commands only its
/// serial console takes are left out.
pub(super) const REPEATER_COMMANDS: &[(&str, &str, &str)] = &[
    ("ver", "", "Firmware version and build date of the repeater."),
    ("board", "", "The board the repeater's firmware runs on."),
    ("clock", "", "The repeater's clock, in UTC."),
    ("clock sync", "", "Set the repeater's clock from this node's. A repeater counts from 1970 after a restart until it is set."),
    ("get name", "", "The repeater's name, as its adverts carry it."),
    ("set name", "<name>", "Renames the repeater. Others see the new name with its next advert."),
    ("get radio", "", "Frequency in MHz, bandwidth in kHz, spreading factor and coding rate."),
    ("set radio", "<MHz>,<kHz>,<SF>,<CR>", "Radio settings, e.g. 868.731,62.5,9,5, after a reboot. A repeater on other settings than the mesh is lost to it."),
    ("tempradio", "<MHz>,<kHz>,<SF>,<CR>,<min>", "Use these radio settings for so many minutes, then go back."),
    ("get tx", "", "Transmit power, in dBm."),
    ("set tx", "<dBm>", "Transmit power in dBm, 1 to 22 on most boards."),
    ("get repeat", "", "Whether the repeater passes packets on."),
    ("set repeat", "on|off", "Pass packets on, or off: answer only for itself."),
    ("neighbors", "", "The repeaters it hears directly, with their SNR."),
    ("discover.neighbors", "", "Ask the repeaters in range to make themselves known."),
    ("advert.zerohop", "", "Send a zero-hop advert now: only the nodes in range hear it."),
    ("advert", "", "Flood an advert over the whole mesh now. Every repeater sends it again: use it sparingly."),
    ("get advert.interval", "", "How often it sends a zero-hop advert, in minutes."),
    ("set advert.interval", "<60-240>", "Zero-hop advert interval, 60 to 240 minutes."),
    ("get flood.advert.interval", "", "How often it floods its advert, in hours."),
    ("set flood.advert.interval", "<3-168>", "Flood advert interval, 3 to 168 hours."),
    ("get flood.max", "", "The most hops a flood packet may travel."),
    ("set flood.max", "<0-64>", "The most hops a flood packet may travel."),
    ("get txdelay", "", "Random delay before resending a flood, in packet airtimes."),
    ("set txdelay", "<0-2>", "Random delay before resending a flood, in packet airtimes; 0.5 by default."),
    ("get direct.txdelay", "", "Random delay before resending a direct packet, in packet airtimes."),
    ("set direct.txdelay", "<0-2>", "Random delay before resending a direct packet, in packet airtimes; 0.2 by default."),
    ("get rxdelay", "", "Base of the delay before passing on a heard flood, weighted by its signal."),
    ("set rxdelay", "<0-20>", "Base of the delay before passing on a heard flood: stronger signals wait longer, so distant nodes go first. 0 off."),
    ("get af", "", "Airtime factor: it transmits at most 1/(1+af) of the time."),
    ("set af", "<0-9>", "Airtime factor, 0 to 9: 1 lets it transmit half the time, 0 without limit."),
    ("get dutycycle", "", "The share of time it may transmit, in percent."),
    ("set dutycycle", "<1-100>", "Limit transmitting to this share of the time, in percent."),
    ("get path.hash.mode", "", "How many bytes of each node's key a path records: mode 0, 1, 2 for 1, 2, 3."),
    ("set path.hash.mode", "0|1|2", "Path hashes of 1, 2 or 3 bytes. Longer ones tell nodes apart in big meshes but fit fewer hops."),
    ("get loop.detect", "", "How strictly it drops packets that come round again."),
    ("set loop.detect", "off|minimal|moderate|strict", "How strictly to drop packets that come round again."),
    ("get radio.rxgain", "", "Whether the receiver's boosted gain is on."),
    ("set radio.rxgain", "on|off", "Boosted receiver gain: hears weaker signals for a little more current."),
    ("get agc.reset.interval", "", "How often the receiver's gain control is reset, in seconds."),
    ("set agc.reset.interval", "<s>", "Reset the receiver's gain control every so many seconds, 0 to 1020 in steps of 4; 0 never."),
    ("get lat", "", "The latitude its adverts carry."),
    ("set lat", "<degrees>", "The latitude its adverts carry, in degrees."),
    ("get lon", "", "The longitude its adverts carry."),
    ("set lon", "<degrees>", "The longitude its adverts carry, in degrees."),
    ("get advert.loc", "", "Whether its adverts carry its position, and which."),
    ("set advert.loc", "none|share|prefs", "Position in adverts: none, from its GPS (share), or the lat and lon set here (prefs)."),
    ("get owner.info", "", "The owner text it gives out."),
    ("set owner.info", "<text>", "Owner information, such as how to reach whoever looks after it."),
    ("get guest.password", "", "The guest password."),
    ("set guest.password", "<password>", "Guest password: a guest may read its status but change nothing."),
    ("password", "<new password>", "Change the admin password. Log in with the new one next time."),
    ("get acl", "", "Who may log in, and with what rights."),
    ("get public.key", "", "The repeater's public key."),
    ("get role", "", "The role its firmware has."),
    ("powersaving", "", "Whether power saving is on."),
    ("powersaving", "on|off", "Power saving: sleeps between packets, for a battery or solar repeater."),
    ("region", "", "Its regions and their flood permissions."),
    ("clear stats", "", "Reset its packet and airtime counters."),
    ("reboot", "", "Restart the repeater. Log in again afterwards."),
];

/// Commands that change something at once: the keyboard comes up with them typed, and
/// Done sends them, rather than Ok on the list.
pub(super) fn confirm_first(cmd: &str) -> bool {
    matches!(cmd, "reboot" | "advert" | "clear stats")
}

/// A command list, in two panes: what the one under the cursor does at the top, and
/// four rows of the list at the bottom, which Up and Down move through. A row shows what
/// the command takes, so the top pane is all description.
pub(super) fn cli_commands_page(list: &[(&str, &str, &str)], sel: usize) -> Page {
    const ROW: i32 = 16;
    const ROWS: usize = 4;
    let n = list.len();
    let mut surface = Surface::panel();
    let mut texts = Vec::new();

    let mut y = metric::STATUS_BAR_H + 2;
    for line in txt::wrap(list[sel].2, 240).into_iter().take(4) {
        texts.push(Text { x: 8.0, y: y as f32, text: line.trim().to_string(), align: -1, ..Text::default() });
        y += 12;
    }

    // the list sits on the soft keys
    let top = CHAT_BOTTOM - ROWS as i32 * ROW - 1;
    surface.rect(0, top - 3, i32::from(PANEL_W), 2, color::BLACK);
    // the cursor keeps a row above it in view where there is one
    let first = sel.saturating_sub(1).min(n.saturating_sub(ROWS));
    for (k, (cmd, arg, _)) in list.iter().enumerate().skip(first).take(ROWS) {
        let y = top + (k - first) as i32 * ROW;
        let selected = k == sel;
        if selected {
            surface.round_frame(2, y, 246, ROW, 3, color::BLACK);
        }
        let label = if arg.is_empty() { cmd.to_string() } else { format!("{cmd} {arg}") };
        texts.push(Text { x: 10.0, y: (y + 1) as f32, text: txt::fit(&label, 200), font: if selected { 2 } else { 1 }, align: -1, ..Text::default() });
    }
    // where the cursor is in the list
    let track = ROWS as i32 * ROW;
    surface.dotted_vline(253, top, track, color::BLACK);
    let thumb = (track * 2 / n as i32).max(5);
    surface.rect(252, top + (track - thumb) * sel as i32 / (n as i32 - 1).max(1), 3, thumb, color::BLACK);
    Page::canvas(flipctl_app::picture(&surface), texts)
}

impl Companion {
    pub(super) fn log_lines(&self, m: &Model) -> Vec<String> {
        match self.view() {
            View::Chat(chat) => {
                let offset = utc_offset();
                txt::conversation(m, chat, &move |ts: u32| txt::hh_mm(ts, offset))
            }
            View::NodeCli => {
                if m.node_cli.is_empty() {
                    return vec!["Commands for the node itself.".into(), "Cmds lists them; Write types one.".into()];
                }
                m.node_cli.iter().flat_map(|(out, t)| txt::wrap(&format!("{}{}", if *out { "$ " } else { "" }, t), txt::LOG_WIDTH)).collect()
            }
            _ => Vec::new(),
        }
    }
}
