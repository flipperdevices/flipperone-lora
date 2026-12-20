//! Radio presets, as meshcore-open lists them (lib/models/radio_settings.dart).

pub struct Preset {
    pub name: &'static str,
    pub freq_khz: u32,
    pub bw_hz: u32,
    pub sf: u8,
    pub cr: u8,
    pub tx_dbm: i8,
}

const fn p(name: &'static str, freq_khz: u32, bw_hz: u32, sf: u8, cr: u8, tx_dbm: i8) -> Preset {
    Preset { name, freq_khz, bw_hz, sf, cr, tx_dbm }
}

pub const PRESETS: &[Preset] = &[
    p("Australia", 915_800, 250_000, 10, 5, 20),
    p("Australia (Narrow)", 916_575, 62_500, 7, 5, 20),
    p("Australia (Mid)", 915_075, 125_000, 9, 5, 20),
    p("Australia SA, WA, QLD", 923_125, 62_500, 8, 5, 20),
    p("Czech Republic", 869_432, 62_500, 7, 5, 14),
    p("EU 433MHz", 433_650, 250_000, 11, 5, 20),
    p("EU/UK (Long Range)", 869_525, 250_000, 11, 5, 14),
    p("EU/UK (Medium Range)", 869_525, 250_000, 10, 5, 14),
    p("EU/UK (Narrow)", 869_618, 62_500, 8, 5, 14),
    p("India", 867_200, 62_500, 7, 5, 22),
    p("New Zealand", 917_375, 250_000, 11, 5, 20),
    p("New Zealand (Narrow)", 917_375, 62_500, 7, 5, 20),
    p("Portugal 433", 433_375, 62_500, 9, 5, 20),
    p("Portugal 869", 869_618, 62_500, 7, 5, 14),
    p("Russia Artyom (VVO)", 864_281, 62_500, 8, 6, 20),
    p("Russia Biysk (BSK)", 869_000, 62_500, 8, 5, 20),
    p("Russia Chelyabinsk (CEK)", 868_731, 62_500, 8, 6, 20),
    p("Russia Cherepovets (CEE)", 868_570, 62_500, 7, 8, 20),
    p("Russia Irkutsk (IKT)", 868_731, 62_500, 7, 7, 20),
    p("Russia Ivanovo (IWA)", 868_731, 62_500, 8, 8, 20),
    p("Russia Izhevsk (IJK)", 868_732, 62_500, 8, 8, 20),
    p("Russia Kaluga (KLF)", 868_731, 62_500, 7, 7, 20),
    p("Russia Kazan (KZN)", 868_731, 62_500, 8, 6, 20),
    p("Russia Khabarovsk (KHV)", 864_281, 62_500, 8, 6, 20),
    p("Russia Kirov (KVX)", 868_731, 62_500, 8, 8, 20),
    p("Russia Lipetsk (LPK)", 868_950, 62_500, 9, 7, 20),
    p("Russia Moscow (MOW)", 868_731, 62_500, 7, 7, 20),
    p("Russia Nizhny Novgorod (GOJ)", 868_731, 62_500, 8, 6, 20),
    p("Russia Novosibirsk (OVB)", 869_000, 62_500, 9, 8, 20),
    p("Russia Rostov-on-Don (ROV)", 868_731, 62_500, 9, 7, 20),
    p("Russia Ryazan (RZN)", 868_880, 62_500, 9, 5, 20),
    p("Russia Samara (KUF)", 864_281, 62_500, 8, 7, 20),
    p("Russia Saratov (GSV)", 864_281, 62_500, 8, 7, 20),
    p("Russia St. Petersburg (LED)", 868_856, 62_500, 7, 7, 20),
    p("Russia Tambov (TBW)", 868_950, 62_500, 10, 5, 20),
    p("Russia Tula (TYA)", 868_731, 62_500, 8, 7, 20),
    p("Russia Tver (KLD)", 869_169, 62_500, 8, 8, 20),
    p("Russia Ufa (UFA)", 868_732, 62_500, 8, 8, 20),
    p("Russia Volgograd (VOG)", 869_525, 62_500, 7, 7, 20),
    p("Russia Voronezh (VOZ)", 868_731, 62_500, 8, 6, 20),
    p("Russia Yekaterinburg (SVX)", 869_046, 62_500, 7, 7, 20),
    p("Slovakia", 869_618, 62_500, 7, 5, 14),
    p("Switzerland", 869_618, 62_500, 8, 5, 14),
    p("USA Arizona", 908_205, 62_500, 9, 8, 22),
    p("USA Philly", 902_250, 500_000, 11, 5, 22),
    p("USA Sacramento-Foothills", 909_875, 62_500, 9, 5, 22),
    p("USA Southern California", 927_875, 62_500, 7, 5, 22),
    p("USA/Canada", 910_525, 62_500, 7, 5, 22),
    p("Vietnam", 920_250, 250_000, 11, 5, 20),
];

/// The preset these settings are, if any; TX power is not compared, as meshcore-open does.
pub fn matching(freq_khz: u32, bw_hz: u32, sf: u8, cr: u8) -> Option<usize> {
    PRESETS.iter().position(|p| p.freq_khz == freq_khz && p.bw_hz == bw_hz && p.sf == sf && p.cr == cr)
}

/// LoRa bandwidths the radio takes, in Hz.
pub const BANDWIDTHS: [u32; 10] = [7_800, 10_400, 15_600, 20_800, 31_250, 41_700, 62_500, 125_000, 250_000, 500_000];
