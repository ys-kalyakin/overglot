use overglot_core::{OverlayError, OverlayStyle, PanelContent, PanelEntry, PlaceholderMode, Rgba};
use overglot_overlay::layout::{
    PanelLayout, RenderedOverlay, TextRenderer, font_families, render_panel, render_text,
};

fn style() -> OverlayStyle {
    OverlayStyle {
        font_size: 24.0,
        max_width_px: 400,
        history_slots: 2,
        slot_lines: 2,
        previous_alpha: 0.5,
        padding: 10.0,
        corner_radius: 6.0,
        text_color: Rgba([255, 255, 255, 255]),
        background: Rgba([0, 0, 0, 180]),
        ..OverlayStyle::default()
    }
}

fn layout(style: &OverlayStyle, lines_per_slot: &[usize]) -> PanelLayout {
    PanelLayout::with_slot_lines(style, 1920, lines_per_slot).unwrap()
}

fn one_line_slots(style: &OverlayStyle, slots: usize) -> PanelLayout {
    layout(style, &vec![1; slots])
}

fn current(text: &str) -> PanelContent {
    PanelContent::new(vec![PanelEntry::current(text)])
}

fn panel(entries: Vec<PanelEntry>) -> PanelContent {
    PanelContent::new(entries)
}

fn text_pixels(out: &RenderedOverlay) -> usize {
    let (pixels, _) = out.pixels.as_chunks::<4>();
    pixels
        .iter()
        .filter(|pixel| pixel[0] > 0 || pixel[1] > 0 || pixel[2] > 0)
        .count()
}

fn alpha_in_slot(out: &RenderedOverlay, layout: &PanelLayout, slot: u32) -> u8 {
    let top = layout.slot_top(slot).round() as u32;
    let bottom = (top + layout.slot_height(slot).round() as u32).min(out.height);
    let mut max = 0;
    for y in top..bottom {
        for x in 0..out.width {
            let index = ((y * out.width + x) * 4 + 3) as usize;
            max = max.max(out.pixels[index]);
        }
    }
    max
}

#[test]
fn selected_font_family_changes_shaping() {
    let Some(mono) = font_families()
        .iter()
        .find(|name| name.to_lowercase().contains("mono"))
        .cloned()
    else {
        return;
    };
    let default = OverlayStyle {
        font_family: None,
        slot_lines: 1,
        ..style()
    };
    let selected = OverlayStyle {
        font_family: Some(mono),
        ..default.clone()
    };
    let default_out = render_text("WWWWWWWWWW", &default, 1920).unwrap();
    let selected_out = render_text("WWWWWWWWWW", &selected, 1920).unwrap();
    assert!(text_pixels(&selected_out) > 0);
    assert_ne!(default_out.text_width, selected_out.text_width);
}

#[test]
fn unknown_font_family_falls_back_to_readable_text() {
    let default = OverlayStyle {
        font_family: None,
        ..style()
    };
    let fallback = OverlayStyle {
        font_family: Some("Overglot Missing Font".into()),
        ..default.clone()
    };
    let default_out = render_text("Привет, мир!", &default, 1920).unwrap();
    let fallback_out = render_text("Привет, мир!", &fallback, 1920).unwrap();
    assert!(text_pixels(&fallback_out) > 0);
    assert_eq!(fallback_out.width, default_out.width);
    assert_eq!(fallback_out.height, default_out.height);
}

#[test]
fn panel_height_uses_only_rendered_lines() {
    let style = style();
    let maximum = PanelLayout::new(&style, 1920).unwrap();
    assert_eq!(maximum.slots, 3);

    let one = render_panel(&current("Привет"), &style, 1920).unwrap();
    let two = render_panel(
        &panel(vec![
            PanelEntry::previous("Старая строка"),
            PanelEntry::current("Привет"),
        ]),
        &style,
        1920,
    )
    .unwrap();
    let three = render_panel(
        &panel(vec![
            PanelEntry::previous("Первая строка"),
            PanelEntry::previous("Вторая строка"),
            PanelEntry::current("Привет"),
        ]),
        &style,
        1920,
    )
    .unwrap();

    assert_eq!(
        (one.width, one.height),
        (maximum.width, one_line_slots(&style, 1).height)
    );
    assert_eq!(
        (two.width, two.height),
        (maximum.width, one_line_slots(&style, 2).height)
    );
    assert_eq!(
        (three.width, three.height),
        (maximum.width, one_line_slots(&style, 3).height)
    );
    assert!(one.height < two.height);
    assert!(two.height < three.height);
    assert!(
        one.height < PanelLayout::with_slots(&style, 1920, 1).unwrap().height,
        "unused per-slot line capacity must not be reserved"
    );
}

#[test]
fn a_long_current_line_grows_its_slot_without_adding_a_dialogue_slot() {
    let style = style();
    let text = "Слово ".repeat(40);
    let out = render_panel(&current(&text), &style, 1920).unwrap();
    let wrapped = layout(&style, &[out.lines as usize]);
    let single_line = one_line_slots(&style, 1);

    assert_eq!(out.height, wrapped.height);
    assert!(out.height > single_line.height);
    assert!(out.lines > style.slot_lines);
}

#[test]
fn panel_height_uses_only_visible_slots_when_history_is_full() {
    let style = style();
    let out = render_panel(
        &panel(vec![
            PanelEntry::previous("Самая старая"),
            PanelEntry::previous("Первая видимая"),
            PanelEntry::previous("Вторая видимая"),
            PanelEntry::current("Текущая"),
        ]),
        &style,
        1920,
    )
    .unwrap();
    let visible = one_line_slots(&style, 3);

    assert_eq!((out.width, out.height), (visible.width, visible.height));
    let top = alpha_in_slot(&out, &visible, 0);
    let bottom = alpha_in_slot(&out, &visible, visible.slots - 1);
    assert!(top > 190);
    assert!(bottom > 190);
}

#[test]
fn the_current_entry_stays_in_the_bottom_slot() {
    let style = style();
    let out = render_panel(&current("Привет"), &style, 1920).unwrap();
    let single = one_line_slots(&style, 1);
    let bottom = single.slots - 1;
    let bottom_alpha = alpha_in_slot(&out, &single, bottom);
    assert!(bottom_alpha > 190, "no text in the bottom slot");
    assert_eq!(out.height, single.height);
}

#[test]
fn older_entries_fill_slots_upward() {
    let style = style();
    let out = render_panel(
        &panel(vec![
            PanelEntry::previous("Старая строка"),
            PanelEntry::current("Новая строка"),
        ]),
        &style,
        1920,
    )
    .unwrap();
    let two = one_line_slots(&style, 2);
    let top_alpha = alpha_in_slot(&out, &two, 0);
    let bottom_alpha = alpha_in_slot(&out, &two, two.slots - 1);
    assert!(top_alpha > 190, "the previous entry is missing");
    assert!(bottom_alpha > 190, "the current entry is missing");
}

#[test]
fn previous_entries_are_dimmed() {
    let style = style();
    let out = render_panel(
        &panel(vec![
            PanelEntry::previous("Привет"),
            PanelEntry::current("Привет"),
        ]),
        &style,
        1920,
    )
    .unwrap();
    let two = one_line_slots(&style, 2);
    let previous = alpha_in_slot(&out, &two, 0);
    let current = alpha_in_slot(&out, &two, 1);
    assert!(previous > 190, "previous entry is invisible");
    assert!(
        previous < current,
        "previous alpha {previous} is not below current {current}"
    );
}

#[test]
fn placeholder_modes_render_in_reserved_slots() {
    let style = style();
    let source = render_panel(&panel(vec![PanelEntry::pending("Привет")]), &style, 1920).unwrap();
    assert!(text_pixels(&source) > 0);

    let mut dots_style = style.clone();
    dots_style.placeholder = PlaceholderMode::Dots;
    let dots = render_panel(
        &panel(vec![PanelEntry::pending("Привет")]),
        &dots_style,
        1920,
    )
    .unwrap();
    assert!(text_pixels(&dots) > 0);
    assert_eq!((source.width, source.height), (dots.width, dots.height));

    let mut none_style = style;
    none_style.placeholder = PlaceholderMode::None;
    let none = render_panel(
        &panel(vec![PanelEntry::pending("Привет")]),
        &none_style,
        1920,
    )
    .unwrap();
    assert_eq!(text_pixels(&none), 0);
    assert_eq!((source.width, source.height), (none.width, none.height));
}

#[test]
fn provisional_text_renders_in_every_placeholder_mode() {
    for placeholder in [
        PlaceholderMode::Source,
        PlaceholderMode::Dots,
        PlaceholderMode::None,
    ] {
        let mut style = style();
        style.placeholder = placeholder;
        let out = render_panel(
            &panel(vec![PanelEntry::provisional("Привет")]),
            &style,
            1920,
        )
        .unwrap();
        assert!(
            text_pixels(&out) > 0,
            "provisional text disappeared with placeholder {placeholder:?}"
        );
    }
}

#[test]
fn long_text_is_truncated_within_the_slot() {
    let text = "Слово ".repeat(120);
    let out = render_text(&text, &style(), 1920).unwrap();
    let wrapped = layout(&style(), &[out.lines as usize]);
    assert_eq!((out.width, out.height), (wrapped.width, wrapped.height));
    assert!(out.lines <= 2, "lines {}", out.lines);
    assert!(text_pixels(&out) > 0);
}

#[test]
fn output_width_caps_the_panel() {
    let mut style = style();
    style.max_width_px = 900;
    let out = render_text("короткая строка", &style, 300).unwrap();
    let single = PanelLayout::with_slot_lines(&style, 300, &[1]).unwrap();
    assert_eq!(out.width, single.width);
    assert!(out.width <= 300, "width {}", out.width);
}

#[test]
fn intentional_line_breaks_are_preserved() {
    let out = render_text("Первая строка\nВторая строка", &style(), 1920).unwrap();
    assert!(out.lines >= 2, "lines {}", out.lines);
}

#[test]
fn rounded_corners_are_transparent() {
    let out = render_text("Привет", &style(), 1920).unwrap();
    let corner_alpha = out.pixels[3];
    let center_index = (((out.height / 2) * out.width + out.width / 2) * 4 + 3) as usize;
    let center_alpha = out.pixels[center_index];
    assert!(corner_alpha < 100, "corner alpha {corner_alpha}");
    assert!(center_alpha > 100, "center alpha {center_alpha}");
}

#[test]
fn empty_text_is_rejected() {
    let error = render_text("   ", &style(), 1920).unwrap_err();
    assert!(matches!(error, OverlayError::Render(_)), "{error:?}");
    let error = render_panel(&PanelContent::default(), &style(), 1920).unwrap_err();
    assert!(matches!(error, OverlayError::Render(_)), "{error:?}");
}

#[test]
fn renderer_reuses_its_font_system() {
    let mut renderer = TextRenderer::new();
    let first = renderer.render("Привет", &style(), 1920).unwrap();
    let second = renderer.render("Мир", &style(), 1920).unwrap();
    assert!(first.width > 0 && second.width > 0);
}

#[test]
fn invalid_panel_shape_is_rejected() {
    let mut style = style();
    style.slot_lines = 0;
    assert!(PanelLayout::new(&style, 1920).is_err());
    style.slot_lines = 2;
    style.history_slots = 5;
    assert!(PanelLayout::new(&style, 1920).is_err());
}

#[test]
fn slot_count_is_bounded_by_the_configured_maximum() {
    let style = style();
    assert!(PanelLayout::with_slots(&style, 1920, 0).is_err());
    assert!(PanelLayout::with_slots(&style, 1920, 4).is_err());
    assert!(PanelLayout::with_slots(&style, 1920, 3).is_ok());
    assert!(PanelLayout::with_slot_lines(&style, 1920, &[]).is_err());
    assert!(PanelLayout::with_slot_lines(&style, 1920, &[1, 1, 1, 1]).is_err());
    assert!(PanelLayout::with_slot_lines(&style, 1920, &[3, 1]).is_err());

    let current = PanelLayout::with_slot_lines(&style, 1920, &[3]).unwrap();
    assert_eq!(current.slot_height(0), style.font_size * 1.25 * 3.0);
    assert!(current.height > PanelLayout::with_slots(&style, 1920, 1).unwrap().height);
}
