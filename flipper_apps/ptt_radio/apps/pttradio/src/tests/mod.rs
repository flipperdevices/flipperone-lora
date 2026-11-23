//! Panel test helpers and behaviour suites.

use super::*;
use crate::render::apply;
use crate::view::{self, CHIP_H, CHIP_W, SETTINGS_Y};
use flipctl_app::portrait::{H, TOP, W};
use flipctl_app::render::{portrait_frame, portrait_panel};
use flipctl_app::theme::{self, metric};
use flipctl_app::Rotate;
use std::sync::atomic::Ordering;

/// The manifest's `rotate`, which is what the device turns the page with. The test uses the
/// same value rather than assuming the direction.
const TURN: Rotate = Rotate::Left;

/// The page as the panel gets it, as bytes.
fn shot(name: &str, state: &RadioApp) -> Vec<u8> {
    let window = portrait_panel();
    let ui = AppWindow::new().expect("create AppWindow");
    apply(&ui, state);
    ui.show().expect("show");
    let frame = portrait_frame(&window, TURN);
    drop(ui);
    if std::env::var_os("PTTRADIO_RENDER").is_some() {
        save(name, &frame);
    }
    frame
}

fn save(name: &str, frame: &[u8]) {
    let dir = std::path::Path::new("target/render");
    std::fs::create_dir_all(dir).expect("create target/render");
    let file = std::fs::File::create(dir.join(format!("{name}.png"))).expect("create png");
    let mut encoder = png::Encoder::new(
        std::io::BufWriter::new(file),
        u32::from(theme::PANEL_W),
        u32::from(theme::PANEL_H),
    );
    encoder.set_color(png::ColorType::Grayscale);
    encoder.set_depth(png::BitDepth::Eight);
    encoder
        .write_header()
        .expect("png header")
        .write_image_data(frame)
        .expect("png data");
}

/// The page in its own frame, without the turn: for reading a layout as it was laid out
/// rather than as the panel holds it.
fn page_of(state: &RadioApp) -> Vec<u8> {
    let window = portrait_panel();
    let ui = AppWindow::new().expect("create AppWindow");
    apply(&ui, state);
    ui.show().expect("show");
    slint::platform::update_timers_and_animations();
    let frame: Vec<u8> = flipper_ui::slint_render::render_frame(&window)
        .expect("a portrait frame")
        .iter()
        .map(|px| px.0)
        .collect();
    drop(ui);
    frame
}

const PW: usize = 144;

fn at(page: &[u8], x: i32, y: i32) -> u8 {
    page[(y as usize) * PW + x as usize]
}

/// Ink in a rectangle of the portrait page.
///
/// "Ink" is anything that is not bare paper: the design's dim grey is 153 and its chip fill
/// 229, and a check that only counted black would call a dim label missing while it sat right
/// there. A test that wants only the darkest ink compares the value itself.
fn ink(page: &[u8], x0: i32, y0: i32, w: i32, h: i32) -> usize {
    (y0..y0 + h)
        .flat_map(|y| (x0..x0 + w).map(move |x| (x, y)))
        .filter(|&(x, y)| at(page, x, y) < 250)
        .count()
}

/// Ink dark enough to read as a glyph, as opposed to a chip's grey ground.
fn black_ink(page: &[u8], x0: i32, y0: i32, w: i32, h: i32) -> usize {
    (y0..y0 + h)
        .flat_map(|y| (x0..x0 + w).map(move |x| (x, y)))
        .filter(|&(x, y)| at(page, x, y) < 128)
        .count()
}

/// A snapshot as a running radio would produce it.
pub(crate) fn live() -> LinkStats {
    LinkStats {
        connected: true,
        mode_index: 1,
        mode_name: "Low".to_owned(),
        mode_description: "LoRa SF7/62.5k CR4/8 + Codec2 1200".to_owned(),
        frequency_hz: 868_300_000,
        power_dbm: 22,
        tx_queue_max: 8,
        rx_audio_packets: 41,
        tx_audio_packets: 12,
        rx_lost: 1,
        rssi: -72.0,
        snr: 7.5,
        codec_name: "codec2".to_owned(),
        dsp_enabled: true,
        volume: 50,
        ..Default::default()
    }
}

fn app() -> RadioApp {
    RadioApp::headless(live(), "")
}

mod device;
mod history;
mod input;
mod layout;
mod render;
mod settings;

/// A tone under the picker's wash: white at `alpha::OVERLAY` over it.
///
/// The picker does not paint its own background, it lightens the page with a translucent
/// white, and the renderer composites that into greys of its own. They are the design tones
/// seen through the wash, not new ones, so the palette test has to know both. The rounding is
/// the renderer's: it scales by an 8-bit alpha and truncates, which is why 229 under the wash
/// comes out 248 and not the 249 a round-half-up sum would give.
fn washed(grey: u8) -> u8 {
    let alpha = (f64::from(theme::alpha::OVERLAY) * 255.0).round() as u32;
    ((u32::from(grey) * (255 - alpha) + 255 * alpha) / 255) as u8
}

/// A mode table of the given names, for tests that walk it without a radio.
fn table_with(names: &[&str]) -> ModeTable {
    let base = load_table();
    let template = base.modes.first().cloned();
    let modes = names
        .iter()
        .enumerate()
        .filter_map(|(i, name)| {
            let mut mode = template.clone()?;
            mode.index = i as u8;
            mode.key = name.to_lowercase();
            mode.name = (*name).to_owned();
            Some(mode)
        })
        .collect();
    ModeTable {
        modes,
        default_index: 0,
    }
}

/// The frame's own height and the chip's offset inside it, named for the test above.
const CHIP_H_ROW: i32 = 2;

/// The row bands, between two page rows, that carry ink in the page's left part.
///
/// The scan stops well short of the chip: the picker's frame and options are in the right
/// column, and counting their ink would read as a second band of the title.
fn title_bands(frame: &[u8], from: i32, to: i32) -> Vec<(usize, usize)> {
    // The frame is the panel, 256x144; the page is 144x256. Turn it back:
    // page(x, y) is panel(y, 143 - x), which is `turn_from_xrgb`'s left rule.
    let w = usize::from(theme::PANEL_W);
    let page_px = |x: usize, y: usize| -> Option<u8> {
        let (px, py) = (y, 143usize.checked_sub(x)?);
        frame.get(py * w + px).copied()
    };
    let mut bands = Vec::new();
    let mut run: Option<usize> = None;
    for row in (from as usize)..((to as usize).min(256)) {
        let inked = (0..(W / 3) as usize).any(|x| page_px(x, row).is_some_and(|v| v < 200));
        match (inked, run) {
            (true, None) => run = Some(row),
            (false, Some(start)) => {
                bands.push((start, row - 1));
                run = None;
            }
            _ => {}
        }
    }
    if let Some(start) = run {
        bands.push((start, to as usize));
    }
    bands
}
