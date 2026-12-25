//! The Slint side: one frame's state copied onto the page, and the event loop.

use std::cell::RefCell;
use std::rc::Rc;

use slint::{ComponentHandle, ModelRc, VecModel};

use crate::model::TICK;
use crate::*;

/// Put one frame of the app's state onto the Slint page.
///
/// Everything is worked out in [`view`] first and copied across as plain lists, which is
/// what keeps this function the only place that knows the generated types.
pub(crate) fn apply(ui: &AppWindow, state: &RadioApp) {
    let v = state.view();
    ui.set_chip_w(v.chip_w as f32);
    ui.set_selected(v.selected);

    ui.set_rows(ModelRc::new(VecModel::from(
        v.rows.iter().map(drop_row).collect::<Vec<_>>(),
    )));
    ui.set_has_selector(v.selector.is_some());
    ui.set_sel_y(v.selector.map(|f| f.y as f32).unwrap_or(0.0));

    ui.set_frames(ModelRc::new(VecModel::from(
        v.frames.iter().map(frame).collect::<Vec<_>>(),
    )));
    ui.set_labels(ModelRc::new(VecModel::from(
        v.labels.iter().map(label).collect::<Vec<_>>(),
    )));
    ui.set_glyphs(ModelRc::new(VecModel::from(
        v.glyphs.iter().map(glyph).collect::<Vec<_>>(),
    )));
    ui.set_scales(ModelRc::new(VecModel::from(
        v.scales.iter().map(scale).collect::<Vec<_>>(),
    )));
    ui.set_bars(ModelRc::new(VecModel::from(
        v.bars.iter().map(bar).collect::<Vec<_>>(),
    )));
    ui.set_stats(ModelRc::new(VecModel::from(
        v.stats.iter().map(stat).collect::<Vec<_>>(),
    )));

    // The picker, when one is open. Its geometry is `dropdown`'s, so nothing here computes.
    match &v.picker {
        Some(p) => {
            ui.set_picking(true);
            ui.set_view(DropView {
                x: p.x as f32,
                y: p.y as f32,
                h: p.h as f32,
                title: p.title.as_str().into(),
                title_y: p.title_y as f32,
                sel_y: p.sel_y as f32,
                sel_w: p.sel_w as f32,
                sel_h: p.sel_h as f32,
            });
            ui.set_items(ModelRc::new(VecModel::from(
                p.items.iter().map(item).collect::<Vec<_>>(),
            )));
        }
        None => ui.set_picking(false),
    }
    ui.set_menu_hint(v.menu_hint);
    ui.set_dialog_x(v.dialog_x as f32);
    ui.set_dialog_y(v.dialog_y as f32);
    ui.set_dialog_w(v.dialog_w as f32);
    ui.set_dialog(ModelRc::new(VecModel::from(
        v.dialog
            .iter()
            .map(|l| l.as_str().into())
            .collect::<Vec<slint::SharedString>>(),
    )));
}

fn frame(f: &view::Frame) -> Frame {
    Frame {
        x: f.x as f32,
        y: f.y as f32,
        w: f.w as f32,
        h: f.h as f32,
        radius: f.radius as f32,
        fill: f.fill,
        stroke: f.stroke,
        shadow: f.shadow,
    }
}

fn label(l: &view::Label) -> Label {
    Label {
        x: l.x as f32,
        y: l.y as f32,
        text: l.text.as_str().into(),
        face: l.face,
        size: l.size,
        ink: l.ink,
    }
}

fn glyph(g: &view::Glyph) -> Glyph {
    Glyph {
        x: g.x as f32,
        y: g.y as f32,
        text: g.text.as_str().into(),
        ink: g.ink,
    }
}

fn scale(s: &view::Scale) -> Scale {
    Scale {
        x: s.x as f32,
        y: s.y as f32,
        w: s.w as f32,
        ink: s.ink,
        filled: s.filled as f32,
    }
}

fn bar(b: &view::Bar) -> Bar {
    Bar {
        x: b.x as f32,
        y: b.y as f32,
        h: b.h as f32,
        ink: b.ink,
    }
}

fn stat(s: &view::Stat) -> Stat {
    Stat {
        x: s.x as f32,
        y: s.y as f32,
        w: s.w as f32,
        name: s.name.as_str().into(),
        value: s.value.as_str().into(),
    }
}

/// One of the framework's dropdown rows, from a `Line`.
fn drop_row(line: &flipctl_app::dropdown::Line) -> DropRow {
    DropRow {
        y: line.y as f32,
        title: line.title.as_str().into(),
        value: line.value.as_str().into(),
        value_x: line.value_x as f32,
        kind: line.kind,
        fill_w: line.fill_w as f32,
        selected: line.selected,
    }
}

fn item(i: &flipctl_app::dropdown::Item) -> DropItem {
    DropItem {
        y: i.y as f32,
        text: i.text.as_str().into(),
        text_x: i.text_x as f32,
        rule: i.rule,
    }
}

pub(crate) fn run() -> Result<(), slint::PlatformError> {
    // Before anything reads the audio tools: a hosted app gets its own `XDG_RUNTIME_DIR` with
    // no Pulse socket in it, so `pactl` cannot see the session's server and every device list
    // comes back empty but the default.
    audio::ensure_pulse_env();
    // the modem's other apps ask this one to close with SIGTERM: closed as Escape would
    radio_apps::watch_close_requests();
    let ui = AppWindow::new()?;
    let state = Rc::new(RefCell::new(RadioApp::new()));

    apply(&ui, &state.borrow());

    let tick = slint::Timer::default();
    let ticking = ui.as_weak();
    let ticked = Rc::clone(&state);
    tick.start(slint::TimerMode::Repeated, TICK, move || {
        let Some(ui) = ticking.upgrade() else {
            return;
        };
        if radio_apps::close_requested() {
            let _ = slint::quit_event_loop();
            return;
        }
        let mut state = ticked.borrow_mut();
        state.tick();
        apply(&ui, &state);
    });

    // The keys, wired by the framework: a soft key is shown pressed for the flash's worth of
    // time before the handler sees it, Escape closes when the handler leaves it, and Left
    // and Right light their chevron while held.
    let keys = ui.as_weak();
    let keyed = Rc::clone(&state);
    let unkeys = ui.as_weak();
    let ups = Rc::clone(&state);
    let _keys = flipctl_app::attach!(
        &ui,
        PanelStatus,
        AppKeys,
        move |key| {
            let Some(ui) = keys.upgrade() else {
                return false;
            };
            let mut state = keyed.borrow_mut();
            if !state.key(key) {
                // Hand the key back rather than quitting here. `attach!` runs its own
                // defaults for a key the app did not use, and those are the ones that
                // match the panel: Escape closes the app, Back sends it to the background
                // and puts back the screen it was started from.
                return false;
            }
            apply(&ui, &state);
            true
        },
        move |key| {
            // The only key whose meaning is its release: let go of PTT and the link goes back
            // to receiving. Every other key finished its work when it went down.
            if key != Key::Ptt {
                return;
            }
            let Some(ui) = unkeys.upgrade() else { return };
            let mut state = ups.borrow_mut();
            state.key_up(key);
            apply(&ui, &state);
        }
    );

    let result = ui.run();
    state.borrow_mut().close();
    result
}
