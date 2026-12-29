use std::fs;

use gpui::{
    Modifiers, ScrollDelta, ScrollEvent, TestAppContext, VisualTestContext, point, px, size,
};

use super::{Fixture, open_window, settle};

const ASCII: u16 = 2;
const SHORT: u16 = 3;
const LONG: u16 = 4;
const RATIONAL: u16 = 5;

type Entry = (u16, u16, u32, Vec<u8>);

fn ascii(tag: u16, text: &str) -> Entry {
    let mut payload = text.as_bytes().to_vec();
    payload.push(0);
    (tag, ASCII, payload.len() as u32, payload)
}

fn rationals(tag: u16, parts: &[(u32, u32)]) -> Entry {
    let payload = parts
        .iter()
        .flat_map(|(n, d)| n.to_le_bytes().into_iter().chain(d.to_le_bytes()))
        .collect();
    (tag, RATIONAL, parts.len() as u32, payload)
}

fn pointer(tag: u16, offset: usize) -> Entry {
    (tag, LONG, 1, (offset as u32).to_le_bytes().to_vec())
}

fn table_size(entries: usize) -> usize {
    2 + 12 * entries + 4
}

fn table(entries: &[Entry], data_start: usize, data: &mut Vec<u8>) -> Vec<u8> {
    let mut out = (entries.len() as u16).to_le_bytes().to_vec();
    for (tag, kind, count, payload) in entries {
        out.extend(tag.to_le_bytes());
        out.extend(kind.to_le_bytes());
        out.extend(count.to_le_bytes());
        if payload.len() <= 4 {
            let mut inline = payload.clone();
            inline.resize(4, 0);
            out.extend(inline);
        } else {
            out.extend(((data_start + data.len()) as u32).to_le_bytes());
            data.extend(payload);
            data.resize(data.len().next_multiple_of(2), 0);
        }
    }
    out.extend(0u32.to_le_bytes());
    out
}

struct Settings {
    focal_length: u32,
    shutter_denominator: u32,
    f_number_tenths: u32,
    iso: u16,
}

const LONG_SETTINGS: Settings = Settings {
    focal_length: 105,
    shutter_denominator: 8000,
    f_number_tenths: 56,
    iso: 12800,
};

const SHORT_SETTINGS: Settings = Settings {
    focal_length: 50,
    shutter_denominator: 60,
    f_number_tenths: 20,
    iso: 100,
};

fn photo_with_every_field(settings: &Settings) -> Vec<u8> {
    let exif_ifd = [
        rationals(0x829A, &[(1, settings.shutter_denominator)]),
        rationals(0x829D, &[(settings.f_number_tenths, 10)]),
        (0x8827, SHORT, 1, settings.iso.to_le_bytes().to_vec()),
        rationals(0x920A, &[(settings.focal_length, 1)]),
        ascii(0x9003, "2026:12:09 14:30:00"),
        ascii(0xA434, "XF100-400mmF4.5-5.6 R LM OIS WR"),
    ];
    let gps_ifd = [
        ascii(0x0001, "S"),
        rationals(0x0002, &[(33, 1), (52, 1), (0, 1)]),
        ascii(0x0003, "E"),
        rationals(0x0004, &[(151, 1), (12, 1), (30, 1)]),
    ];
    let exif_start = 8 + table_size(4);
    let gps_start = exif_start + table_size(exif_ifd.len());
    let data_start = gps_start + table_size(gps_ifd.len());
    let ifd0 = [
        ascii(0x010F, "FUJIFILM"),
        ascii(0x0110, "FUJIFILM X-T5"),
        pointer(0x8769, exif_start),
        pointer(0x8825, gps_start),
    ];
    let mut data = Vec::new();
    let mut out = b"II*\0".to_vec();
    out.extend(8u32.to_le_bytes());
    out.extend(table(&ifd0, data_start, &mut data));
    out.extend(table(&exif_ifd, data_start, &mut data));
    out.extend(table(&gps_ifd, data_start, &mut data));
    out.extend(data);
    out
}

fn camera_fixture(names: &[&str], settings: &Settings) -> Fixture {
    let fx = Fixture::new(names);
    for name in names {
        fs::write(fx.photos.join(name), photo_with_every_field(settings)).expect("write photo");
    }
    fx
}

fn open_details<'a>(cx: &'a mut TestAppContext, fx: &Fixture) -> &'a mut VisualTestContext {
    let (_view, vcx) = open_window(cx, fx);
    vcx.simulate_resize(size(px(1200.), px(780.)));
    settle(vcx);
    let toggle = vcx.debug_bounds("toggle-details").expect("details toggle");
    vcx.simulate_click(toggle.center(), Modifiers::none());
    settle(vcx);
    vcx
}

fn scroll_panel_to_end(vcx: &mut VisualTestContext) {
    let panel = vcx.debug_bounds("file-info").expect("file info");
    vcx.simulate_event(ScrollEvent {
        position: panel.center(),
        delta: ScrollDelta::Pixels(point(px(0.), px(-5000.))),
        ..Default::default()
    });
    settle(vcx);
}

fn add_tags(vcx: &mut VisualTestContext, count: usize) {
    for index in 0..count {
        vcx.simulate_keystrokes("t");
        vcx.simulate_input(&format!("holiday-in-the-mountains-{index}"));
        vcx.simulate_keystrokes("enter escape");
        settle(vcx);
    }
}

#[gpui::test]
fn last_field_scrolls_into_view_below_the_tag_box(cx: &mut TestAppContext) {
    let fx = camera_fixture(&["a.jpg"], &LONG_SETTINGS);
    let vcx = open_details(cx, &fx);
    add_tags(vcx, 20);
    let panel = vcx.debug_bounds("file-info").expect("file info");
    let before = vcx.debug_bounds("info-GPS").expect("last field");
    assert!(before.bottom() > panel.bottom(), "nothing to scroll");

    scroll_panel_to_end(vcx);

    let head = vcx.debug_bounds("panel-head").expect("tag box area");
    let panel = vcx.debug_bounds("file-info").expect("file info");
    let last = vcx.debug_bounds("info-GPS").expect("last field");
    assert!(panel.bottom() <= px(780.));
    assert!(last.bottom() <= panel.bottom());
    assert!(last.top() >= panel.top());
    assert!(panel.top() >= head.bottom());
}

#[gpui::test]
fn selecting_another_file_scrolls_the_panel_back_to_the_top(cx: &mut TestAppContext) {
    let fx = camera_fixture(&["a.jpg", "b.jpg"], &LONG_SETTINGS);
    let vcx = open_details(cx, &fx);
    vcx.simulate_keystrokes("secondary-a");
    add_tags(vcx, 20);
    vcx.simulate_keystrokes("right left");
    settle(vcx);
    let top = vcx.debug_bounds("info-Path").expect("first detail").top();

    scroll_panel_to_end(vcx);
    let scrolled = vcx.debug_bounds("info-Path").expect("first detail").top();
    assert!(scrolled < top, "panel did not scroll");

    vcx.simulate_keystrokes("right");
    settle(vcx);
    vcx.simulate_keystrokes("left");
    settle(vcx);
    let after = vcx.debug_bounds("info-Path").expect("first detail").top();
    assert_eq!(after, top);
}

#[gpui::test]
fn camera_settings_stay_on_one_line(cx: &mut TestAppContext) {
    let fx = camera_fixture(&["a.jpg"], &SHORT_SETTINGS);
    let vcx = open_details(cx, &fx);
    let settings = vcx.debug_bounds("camera-settings").expect("settings line");
    let one_line = vcx.debug_bounds("camera-name").expect("camera line");
    assert!(settings.size.height <= one_line.size.height);
}
