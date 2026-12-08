#![allow(dead_code)]

extern crate alloc;

#[path = "../rust/src/canvas_core.rs"]
mod canvas_core;

use canvas_core::{
    classify_byte, parse_chart_args, parse_ppm, ByteClass, CanvasWidget, HitboxRegistry,
    WidgetAction,
};

fn dummy_widget(x: usize, y: isize, w: usize, h: usize, cmd: &str) -> CanvasWidget {
    CanvasWidget {
        x,
        y,
        w,
        h,
        border_color: 0x313244,
        hover_border: 0xF9E2AF,
        left_action: WidgetAction::RunCommand(String::from(cmd)),
        right_action: Some(WidgetAction::RunCommand(format!("hex {}", cmd))),
    }
}

#[test]
fn hitbox_scrolls_evicts_and_hits() {
    let mut reg = HitboxRegistry::new();
    reg.push(dummy_widget(10, 8, 80, 20, "top"));
    reg.push(dummy_widget(10, 40, 80, 20, "mid"));

    assert_eq!(reg.len(), 2);
    assert_eq!(
        reg.action_at(20, 48, false),
        Some(WidgetAction::RunCommand(String::from("mid")))
    );
    assert_eq!(
        reg.action_at(20, 48, true),
        Some(WidgetAction::RunCommand(String::from("hex mid")))
    );

    // Scroll up by 32px -> "top" (y=8, h=20 -> y=-24, y+h=-4 <= 0) gets evicted, "mid" moves to y=8
    reg.scroll_up(32);
    assert_eq!(reg.len(), 1);
    assert_eq!(
        reg.action_at(20, 12, false),
        Some(WidgetAction::RunCommand(String::from("mid")))
    );
    assert_eq!(reg.action_at(20, 48, false), None);
}

#[test]
fn hover_tracks_transitions_only() {
    let mut reg = HitboxRegistry::new();
    reg.push(dummy_widget(10, 10, 50, 20, "a"));
    reg.push(dummy_widget(70, 10, 50, 20, "b"));

    let (prev, next) = reg.update_hover(20, 15);
    assert!(prev.is_none());
    assert_eq!(next.unwrap().left_action, WidgetAction::RunCommand(String::from("a")));

    // Staying on same widget emits no transition
    let (prev2, next2) = reg.update_hover(25, 18);
    assert!(prev2.is_none());
    assert!(next2.is_none());

    // Moving to widget "b" transitions cleanly
    let (prev3, next3) = reg.update_hover(80, 15);
    assert_eq!(prev3.unwrap().left_action, WidgetAction::RunCommand(String::from("a")));
    assert_eq!(next3.unwrap().left_action, WidgetAction::RunCommand(String::from("b")));
}

#[test]
fn parses_p3_and_p6_ppm_images() {
    let p3 = b"P3\n# comment\n2 1\n255\n255 0 0  0 255 128\n";
    let img3 = parse_ppm(p3).unwrap();
    assert_eq!(img3.width, 2);
    assert_eq!(img3.height, 1);
    assert_eq!(img3.pixels, vec![0x00FF0000, 0x0000FF80]);

    let p6 = b"P6\n1 2\n255\n\x10\x20\x30\xFF\x00\xAA";
    let img6 = parse_ppm(p6).unwrap();
    assert_eq!(img6.width, 1);
    assert_eq!(img6.height, 2);
    assert_eq!(img6.pixels, vec![0x00102030, 0x00FF00AA]);

    assert!(parse_ppm(b"P5\n1 1\n255\n\x00").is_err());
}

#[test]
fn parses_chart_args_and_classifies_bytes() {
    let args = vec![
        String::from("Boot:12"),
        String::from("Heap=45"),
        String::from("bad"),
        String::from("Net:64"),
    ];
    let parsed = parse_chart_args(&args);
    assert_eq!(parsed.len(), 3);
    assert_eq!(parsed[0].label, "Boot");
    assert_eq!(parsed[0].value, 12);
    assert_eq!(parsed[1].label, "Heap");
    assert_eq!(parsed[1].value, 45);
    assert_eq!(parsed[2].label, "Net");
    assert_eq!(parsed[2].value, 64);

    assert_eq!(classify_byte(0x00), ByteClass::Null);
    assert_eq!(classify_byte(b'A'), ByteClass::Printable);
    assert_eq!(classify_byte(b'\n'), ByteClass::Whitespace);
    assert_eq!(classify_byte(0xFF), ByteClass::Control);
}
