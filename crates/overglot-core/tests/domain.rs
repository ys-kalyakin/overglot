use std::sync::{Arc, Mutex};

use overglot_core::{
    CaptureBackend, CaptureError, CaptureInfo, CaptureRequest, ColorError, ContextLine, Cutout,
    CutoutError, EngineKind, Frame, FrameError, FrameSource, GeometryError, InPlaceBlock,
    InPlaceContent, Language, OcrBlock, OcrEngine, OcrError, OcrOutcome, OutputInfo,
    OverlayBackend, OverlayError, OverlayEvent, OverlayHandle, OverlayMode, OverlayPlacement,
    OverlayPosition, OverlayRequest, OverlayStyle, PanelContent, PanelEntry, PanelEntryKind,
    PixelRect, Region, Rgba, SourceLanguage, Stage, StatusEvent, TranslationContext,
    TranslationError, TranslationRequest, TranslationStyle, Translator,
};

#[test]
fn region_accepts_design_default_and_maps_to_pixels() {
    let region = Region::default();
    assert!((region.x() - 0.15).abs() < 1e-9);
    assert!((region.y() - 0.78).abs() < 1e-9);
    assert!((region.width() - 0.70).abs() < 1e-9);
    assert!((region.height() - 0.16).abs() < 1e-9);

    let rect = region.to_pixel_rect(2560, 1440).unwrap();
    assert_eq!(rect, PixelRect::new(384, 1123, 1792, 230).unwrap());
}

#[test]
fn region_rejects_non_finite_and_out_of_bounds_values() {
    assert_eq!(
        Region::new(f64::NAN, 0.0, 0.1, 0.1),
        Err(GeometryError::NotFinite)
    );
    assert_eq!(
        Region::new(0.0, 0.0, f64::INFINITY, 0.1),
        Err(GeometryError::NotFinite)
    );
    assert_eq!(
        Region::new(-0.01, 0.0, 0.1, 0.1),
        Err(GeometryError::OutOfBounds)
    );
    assert_eq!(
        Region::new(0.0, 0.0, 1.01, 0.1),
        Err(GeometryError::OutOfBounds)
    );
    assert_eq!(
        Region::new(0.95, 0.0, 0.10, 0.1),
        Err(GeometryError::OutOfBounds)
    );
    assert_eq!(
        Region::new(0.0, 0.95, 0.1, 0.10),
        Err(GeometryError::OutOfBounds)
    );
}

#[test]
fn region_rejects_empty_sizes() {
    assert_eq!(Region::new(0.0, 0.0, 0.0, 0.1), Err(GeometryError::Empty));
    assert_eq!(Region::new(0.0, 0.0, 0.1, 0.0), Err(GeometryError::Empty));
}

#[test]
fn region_rejects_crops_below_the_pixel_minimum() {
    let tiny = Region::new(0.0, 0.0, 0.001, 0.001).unwrap();
    assert_eq!(
        tiny.to_pixel_rect(2560, 1440),
        Err(GeometryError::TooSmall {
            min_width: 32,
            min_height: 16
        })
    );
}

#[test]
fn cutouts_accept_edge_and_corner_attachments() {
    let base = Region::new(0.1, 0.1, 0.8, 0.6).unwrap();
    let edge = Cutout::new(0.1, 0.2, 0.2, 0.2).unwrap();
    let region = base.clone().with_cutouts(vec![edge]).unwrap();
    assert_eq!(region.cutouts(), &[edge]);

    let corner = Cutout::new(0.7, 0.5, 0.2, 0.2).unwrap();
    let region = base.with_cutouts(vec![corner]).unwrap();
    assert_eq!(region.cutouts(), &[corner]);
}

#[test]
fn cutouts_reject_interior_and_outside_rectangles_and_allow_overlap() {
    let base = Region::new(0.1, 0.1, 0.8, 0.6).unwrap();
    assert_eq!(
        base.clone()
            .with_cutouts(vec![Cutout::new(0.3, 0.3, 0.2, 0.2).unwrap()]),
        Err(CutoutError::DetachedFromEdge)
    );
    assert_eq!(
        base.clone()
            .with_cutouts(vec![Cutout::new(0.05, 0.3, 0.2, 0.2).unwrap()]),
        Err(CutoutError::OutsideRegion)
    );

    let first = Cutout::new(0.1, 0.1, 0.3, 0.3).unwrap();
    let overlapping = Cutout::new(0.1, 0.2, 0.3, 0.3).unwrap();
    let region = base.clone().with_cutouts(vec![first, overlapping]).unwrap();
    assert_eq!(region.cutouts(), &[first, overlapping]);

    let larger = Cutout::new(0.1, 0.1, 0.4, 0.4).unwrap();
    let region = region.with_cutouts(vec![larger]).unwrap();
    assert_eq!(region.cutouts(), &[larger]);
}

#[test]
fn cutouts_reject_covering_the_whole_region() {
    let base = Region::new(0.2, 0.2, 0.6, 0.4).unwrap();
    assert_eq!(
        base.clone()
            .with_cutouts(vec![Cutout::new(0.2, 0.2, 0.6, 0.4).unwrap()]),
        Err(CutoutError::CoversRegion)
    );

    let left = Cutout::new(0.2, 0.2, 0.3, 0.4).unwrap();
    let right = Cutout::new(0.5, 0.2, 0.3, 0.4).unwrap();
    assert_eq!(
        base.clone().with_cutouts(vec![left, right]),
        Err(CutoutError::CoversRegion)
    );

    let overlap_left = Cutout::new(0.2, 0.2, 0.4, 0.4).unwrap();
    let overlap_right = Cutout::new(0.4, 0.2, 0.4, 0.4).unwrap();
    assert_eq!(
        base.with_cutouts(vec![overlap_left, overlap_right]),
        Err(CutoutError::CoversRegion)
    );
}

#[test]
fn cutout_geometry_rejects_invalid_values() {
    assert_eq!(
        Cutout::new(f64::NAN, 0.0, 0.1, 0.1),
        Err(GeometryError::NotFinite)
    );
    assert_eq!(Cutout::new(0.0, 0.0, 0.0, 0.1), Err(GeometryError::Empty));
    assert_eq!(
        Cutout::new(0.95, 0.0, 0.1, 0.1),
        Err(GeometryError::OutOfBounds)
    );
}

#[test]
fn region_serde_accepts_old_files_and_omits_empty_cutouts() {
    let region: Region = serde_json::from_str(r#"{"x":0.1,"y":0.2,"w":0.3,"h":0.4}"#).unwrap();
    assert!(region.cutouts().is_empty());
    let encoded = serde_json::to_string(&region).unwrap();
    assert!(!encoded.contains("cutouts"));
}

#[test]
fn region_serde_round_trips_cutouts() {
    let region = Region::new(0.1, 0.1, 0.8, 0.6)
        .unwrap()
        .with_cutouts(vec![Cutout::new(0.1, 0.2, 0.2, 0.2).unwrap()])
        .unwrap();
    let encoded = serde_json::to_string(&region).unwrap();
    assert!(encoded.contains("\"cutouts\""));
    let decoded: Region = serde_json::from_str(&encoded).unwrap();
    assert_eq!(decoded, region);
}

#[test]
fn pixel_rect_intersection_and_edges() {
    let a = PixelRect::new(10, 10, 100, 50).unwrap();
    let b = PixelRect::new(50, 30, 100, 50).unwrap();
    assert_eq!(a.right(), 110);
    assert_eq!(a.bottom(), 60);
    assert_eq!(a.area(), 5000);
    assert!(a.intersects(&b));
    assert!(a.contains_point(10, 10));
    assert!(!a.contains_point(110, 60));
    assert_eq!(
        a.intersection(&b),
        Some(PixelRect::new(50, 30, 60, 30).unwrap())
    );

    let outside = PixelRect::new(500, 500, 10, 10).unwrap();
    assert!(!a.intersects(&outside));
    assert_eq!(a.intersection(&outside), None);
}

#[test]
fn pixel_rect_rejects_zero_dimensions() {
    assert_eq!(PixelRect::new(0, 0, 0, 10), Err(GeometryError::Empty));
    assert_eq!(PixelRect::new(0, 0, 10, 0), Err(GeometryError::Empty));
}

#[test]
fn frame_validates_buffer_length_and_dimensions() {
    let frame = Frame::new(7, 3, 2, 2, vec![0u8; 2 * 2 * 4]).unwrap();
    assert_eq!(frame.generation(), 7);
    assert_eq!(frame.seq(), 3);
    assert_eq!(frame.width(), 2);
    assert_eq!(frame.height(), 2);
    assert_eq!(frame.rgba().len(), 16);

    assert_eq!(
        Frame::new(1, 1, 2, 2, vec![0u8; 15]),
        Err(FrameError::BufferLength {
            expected: 16,
            actual: 15
        })
    );
    assert_eq!(
        Frame::new(1, 1, 0, 2, vec![]),
        Err(FrameError::EmptyDimensions)
    );
    assert_eq!(
        Frame::new(1, 1, 2, 0, vec![]),
        Err(FrameError::EmptyDimensions)
    );
}

#[test]
fn frame_shares_buffer_without_copying() {
    let buffer = Arc::new(vec![0u8; 2 * 2 * 4]);
    let frame = Frame::new(1, 1, 2, 2, buffer.clone()).unwrap();
    assert_eq!(Arc::strong_count(&buffer), 2);
    assert!(std::ptr::eq(frame.rgba().as_ptr(), buffer.as_ptr()));
}

#[test]
fn rgba_parses_hex_with_and_without_alpha() {
    assert_eq!(
        Rgba::from_hex("#FFFFFFFF").unwrap(),
        Rgba([255, 255, 255, 255])
    );
    assert_eq!(Rgba::from_hex("#000000B0").unwrap(), Rgba([0, 0, 0, 176]));
    assert_eq!(
        Rgba::from_hex("#112233").unwrap(),
        Rgba([0x11, 0x22, 0x33, 255])
    );
    assert_eq!(
        Rgba::from_hex("11223344").unwrap(),
        Rgba([0x11, 0x22, 0x33, 0x44])
    );
    assert_eq!(Rgba::from_hex("#GGGGGGGG"), Err(ColorError::InvalidChar));
    assert_eq!(Rgba::from_hex("#FFF"), Err(ColorError::InvalidLength));
    assert_eq!(Rgba([0x11, 0x22, 0x33, 0x44]).to_hex(), "#11223344");
}

#[test]
fn ocr_text_outcome_trims_and_validates() {
    let outcome = OcrOutcome::from_text(" こんにちは ", 0.91, Language::Ja).unwrap();
    assert!(outcome.is_text());
    assert_eq!(outcome.text(), Some("こんにちは"));
    assert_eq!(outcome.confidence(), Some(0.91));
    assert_eq!(outcome.language(), Some(Language::Ja));

    assert_eq!(
        OcrOutcome::from_text("   ", 0.9, Language::Ja),
        Err(OcrError::EmptyText)
    );
    assert_eq!(
        OcrOutcome::from_text("text", 1.5, Language::En),
        Err(OcrError::InvalidConfidence)
    );
    assert_eq!(
        OcrOutcome::from_text("text", f32::NAN, Language::En),
        Err(OcrError::InvalidConfidence)
    );
    assert!(!OcrOutcome::NoText.is_text());
    assert_eq!(OcrOutcome::NoText.text(), None);
}

#[test]
fn ocr_blocks_expose_geometry_and_attach_to_text_outcome() {
    let rect = PixelRect::new(120, 40, 300, 48).unwrap();
    let block = OcrBlock::new("Name", 0.9, rect).unwrap();
    assert_eq!(block.text(), "Name");
    assert_eq!(block.confidence(), 0.9);
    assert_eq!(block.rect(), rect);

    let outcome = OcrOutcome::from_text("Name", 0.9, Language::En)
        .unwrap()
        .with_blocks(vec![block.clone()]);
    assert_eq!(outcome.blocks(), Some(&[block][..]));

    assert_eq!(OcrBlock::new("   ", 0.9, rect), Err(OcrError::EmptyText));
    assert_eq!(
        OcrBlock::new("Name", 1.5, rect),
        Err(OcrError::InvalidConfidence)
    );
}

#[test]
fn overlay_mode_defaults_to_panel_and_serializes_in_place() {
    assert_eq!(OverlayMode::default(), OverlayMode::Panel);
    assert_eq!(OverlayMode::Panel.as_str(), "panel");
    assert_eq!(OverlayMode::InPlace.as_str(), "in_place");

    let json = serde_json::to_value(OverlayMode::InPlace).unwrap();
    assert_eq!(json, "in_place");
    let parsed: OverlayMode = serde_json::from_value(json).unwrap();
    assert_eq!(parsed, OverlayMode::InPlace);
}

#[test]
fn in_place_content_preserves_order_and_rejects_empty_text() {
    let first = InPlaceBlock::new("Name", PixelRect::new(10, 20, 100, 30).unwrap()).unwrap();
    let second = InPlaceBlock::new("Dialogue", PixelRect::new(10, 60, 300, 40).unwrap()).unwrap();
    let content = InPlaceContent::new(vec![first.clone(), second.clone()]);
    assert_eq!(content.blocks(), &[first, second]);
    assert!(!content.is_empty());
    assert_eq!(content.len(), 2);

    assert!(InPlaceContent::default().is_empty());
    assert!(InPlaceBlock::new("   ", PixelRect::new(0, 0, 1, 1).unwrap()).is_err());
}

#[test]
fn in_place_previous_alpha_is_optional_and_clamped() {
    let block = InPlaceBlock::new("Old", PixelRect::new(10, 20, 100, 30).unwrap()).unwrap();
    let content = InPlaceContent::new(vec![block.clone()]);
    assert_eq!(content.previous_alpha(), None);

    let content = content.with_previous(block.clone());
    assert_eq!(content.previous(), Some(&block));
    assert_eq!(content.previous_alpha(), None);

    assert_eq!(
        content.clone().with_previous_alpha(0.4).previous_alpha(),
        Some(0.4)
    );
    assert_eq!(
        content.clone().with_previous_alpha(2.0).previous_alpha(),
        Some(1.0)
    );
    assert_eq!(
        content.clone().with_previous_alpha(-1.0).previous_alpha(),
        Some(0.0)
    );
    assert_eq!(
        content.with_previous_alpha(f32::NAN).previous_alpha(),
        Some(0.0)
    );
}

#[test]
fn source_language_parses_and_formats() {
    assert_eq!(
        "auto".parse::<SourceLanguage>().unwrap(),
        SourceLanguage::Auto
    );
    assert_eq!("ja".parse::<SourceLanguage>().unwrap(), SourceLanguage::Ja);
    assert_eq!("en".parse::<SourceLanguage>().unwrap(), SourceLanguage::En);
    assert!("fr".parse::<SourceLanguage>().is_err());
    assert_eq!(SourceLanguage::Auto.to_string(), "auto");
}

#[test]
fn translation_context_and_request_validate_text() {
    let line = ContextLine::new(" おはよう ", " Good morning ").unwrap();
    assert_eq!(line.source(), "おはよう");
    assert_eq!(line.translation(), "Good morning");
    assert_eq!(ContextLine::new("", "x"), Err(TranslationError::EmptyText));
    assert_eq!(ContextLine::new("x", ""), Err(TranslationError::EmptyText));

    let context = TranslationContext::new(vec![line], " game notes ", "ru").unwrap();
    assert_eq!(context.previous_lines().len(), 1);
    assert_eq!(context.game_notes(), "game notes");
    assert_eq!(context.target_language(), "ru");
    assert_eq!(
        TranslationContext::new(vec![], "", " "),
        Err(TranslationError::EmptyTargetLanguage)
    );

    let request = TranslationRequest::new(" hello ", context.clone(), 42).unwrap();
    assert_eq!(request.source_text(), "hello");
    assert_eq!(request.generation(), 42);
    assert_eq!(request.context(), &context);
    assert_eq!(
        TranslationRequest::new("  ", context, 1),
        Err(TranslationError::EmptyText)
    );
}

#[test]
fn capture_request_rejects_invalid_fps() {
    let region = Region::default();
    assert!(CaptureRequest::new(4, region.clone()).is_ok());
    assert_eq!(
        CaptureRequest::new(0, region.clone()),
        Err(CaptureError::InvalidFps(0))
    );
    assert_eq!(
        CaptureRequest::new(11, region),
        Err(CaptureError::InvalidFps(11))
    );
}

#[test]
fn output_and_overlay_request_validate_geometry() {
    let output = OutputInfo::new("HDMI-A-1", 2560, 1440, 1.0).unwrap();
    assert_eq!(output.name(), "HDMI-A-1");
    assert_eq!(output.logical_width(), 2560);
    assert!(OutputInfo::new("", 2560, 1440, 1.0).is_err());
    assert!(OutputInfo::new("x", 0, 1440, 1.0).is_err());
    assert!(OutputInfo::new("x", 2560, 1440, 0.0).is_err());

    let style = OverlayStyle::default();
    let position = OverlayPosition::default();
    assert_eq!(position.placement, OverlayPlacement::Below);
    assert!(style.font_size > 0.0);
    assert!(style.slot_lines >= 1);
    assert_eq!(style.history_slots, 2);
    assert_eq!(style.placeholder, overglot_core::PlaceholderMode::Source);

    let avoid = PixelRect::new(384, 1123, 1792, 230).unwrap();
    let request = OverlayRequest::new(output.clone(), avoid, style.clone(), position).unwrap();
    assert_eq!(request.output(), &output);
    assert_eq!(request.avoid_region(), avoid);
    assert_eq!(request.position(), position);

    let outside = PixelRect::new(2500, 1400, 200, 200).unwrap();
    assert_eq!(
        OverlayRequest::new(output, outside, style, position),
        Err(OverlayError::InvalidRegion)
    );
}

#[test]
fn overlay_style_validates_optional_font_family() {
    let mut style = OverlayStyle::default();
    assert_eq!(style.font_family, None);

    style.font_family = Some("Noto Sans".into());
    assert_eq!(style.validate(), Ok(()));

    for invalid in [
        String::new(),
        "   ".into(),
        "Bad\nFont".into(),
        "x".repeat(129),
    ] {
        style.font_family = Some(invalid);
        assert_eq!(
            style.validate(),
            Err(OverlayError::InvalidStyle {
                field: "font_family"
            })
        );
    }
}

#[test]
fn capture_backend_and_frame_source_are_trait_objects() {
    struct FakeSource {
        info: CaptureInfo,
        frame: Option<Frame>,
    }
    impl FrameSource for FakeSource {
        fn info(&self) -> &CaptureInfo {
            &self.info
        }
        fn latest(&mut self) -> Option<Frame> {
            self.frame.take()
        }
        fn is_ended(&self) -> bool {
            self.frame.is_none()
        }
    }

    struct FakeCapture;
    impl CaptureBackend for FakeCapture {
        fn name(&self) -> &'static str {
            "fake"
        }
        fn start(
            &mut self,
            _request: CaptureRequest,
        ) -> Result<Box<dyn FrameSource>, CaptureError> {
            Ok(Box::new(FakeSource {
                info: CaptureInfo::new(2, 2, Some("HDMI-A-1".into()), None),
                frame: Some(Frame::new(1, 1, 2, 2, vec![0u8; 16]).unwrap()),
            }))
        }
        fn stop(&mut self) {}
    }

    let mut backend: Box<dyn CaptureBackend> = Box::new(FakeCapture);
    assert_eq!(backend.name(), "fake");
    let mut source = backend
        .start(CaptureRequest::new(4, Region::default()).unwrap())
        .unwrap();
    assert_eq!(source.info().stream_width(), 2);
    assert_eq!(source.latest().unwrap().generation(), 1);
    assert!(source.latest().is_none());
    assert!(source.is_ended());
    backend.stop();
}

#[test]
fn ocr_engine_is_a_trait_object() {
    struct FakeOcr;
    impl OcrEngine for FakeOcr {
        fn name(&self) -> &str {
            "fake-ocr"
        }
        fn warmup(&self, _width: u32, _height: u32) -> Result<(), OcrError> {
            Ok(())
        }
        fn recognize(&self, _frame: &Frame) -> Result<OcrOutcome, OcrError> {
            OcrOutcome::from_text("テスト", 0.9, Language::Ja)
        }
    }

    let engine: Box<dyn OcrEngine> = Box::new(FakeOcr);
    engine.warmup(100, 50).unwrap();
    let frame = Frame::new(1, 1, 100, 50, vec![0u8; 100 * 50 * 4]).unwrap();
    assert_eq!(engine.recognize(&frame).unwrap().text(), Some("テスト"));
}

#[tokio::test]
async fn translator_is_usable_as_a_trait_object() {
    struct FakeTranslator;
    #[async_trait::async_trait]
    impl Translator for FakeTranslator {
        fn name(&self) -> &str {
            "fake-translator"
        }
        fn kind(&self) -> EngineKind {
            EngineKind::OpenAi
        }
        async fn translate(
            &self,
            request: &TranslationRequest,
        ) -> Result<String, TranslationError> {
            Ok(format!("перевод: {}", request.source_text()))
        }
    }

    let translator: Box<dyn Translator> = Box::new(FakeTranslator);
    let context = TranslationContext::new(vec![], "", "ru").unwrap();
    let request = TranslationRequest::new("hello", context, 1).unwrap();
    assert_eq!(
        translator.translate(&request).await.unwrap(),
        "перевод: hello"
    );
}

#[test]
fn overlay_backend_and_handle_are_trait_objects() {
    struct FakeHandle {
        visible: bool,
        shown: Arc<Mutex<Vec<PanelContent>>>,
    }
    impl OverlayHandle for FakeHandle {
        fn show(&mut self, panel: &PanelContent) -> Result<(), OverlayError> {
            self.visible = true;
            self.shown.lock().unwrap().push(panel.clone());
            Ok(())
        }
        fn hide(&mut self) -> Result<(), OverlayError> {
            self.visible = false;
            Ok(())
        }
        fn destroy(&mut self) {
            self.visible = false;
        }
    }

    struct FakeOverlay {
        shown: Arc<Mutex<Vec<PanelContent>>>,
    }
    impl OverlayBackend for FakeOverlay {
        fn name(&self) -> &'static str {
            "fake-overlay"
        }
        fn create(
            &mut self,
            _request: OverlayRequest,
        ) -> Result<Box<dyn OverlayHandle>, OverlayError> {
            Ok(Box::new(FakeHandle {
                visible: false,
                shown: Arc::clone(&self.shown),
            }))
        }
    }

    let shown = Arc::new(Mutex::new(Vec::new()));
    let mut backend: Box<dyn OverlayBackend> = Box::new(FakeOverlay {
        shown: Arc::clone(&shown),
    });
    let output = OutputInfo::new("HDMI-A-1", 2560, 1440, 1.0).unwrap();
    let request = OverlayRequest::new(
        output,
        PixelRect::new(384, 1123, 1792, 230).unwrap(),
        OverlayStyle::default(),
        OverlayPosition::default(),
    )
    .unwrap();
    let mut handle = backend.create(request).unwrap();
    let panel = PanelContent::new(vec![PanelEntry::current("Привет")]);
    handle.show(&panel).unwrap();
    assert_eq!(shown.lock().unwrap().as_slice(), [panel]);
    handle.hide().unwrap();
    handle.destroy();
}

#[test]
fn overlay_event_polling_defaults_to_empty() {
    struct FakeHandle;
    impl OverlayHandle for FakeHandle {
        fn show(&mut self, _panel: &PanelContent) -> Result<(), OverlayError> {
            Ok(())
        }
        fn hide(&mut self) -> Result<(), OverlayError> {
            Ok(())
        }
        fn destroy(&mut self) {}
    }

    let mut handle = FakeHandle;
    assert_eq!(handle.poll_event(), None);
    assert_eq!(
        OverlayEvent::Rendered { duration_ms: 12 },
        OverlayEvent::Rendered { duration_ms: 12 }
    );
    assert_eq!(
        OverlayEvent::Superseded { count: 2 },
        OverlayEvent::Superseded { count: 2 }
    );
    assert!(matches!(
        OverlayEvent::Failed(OverlayError::Render("boom".into())),
        OverlayEvent::Failed(OverlayError::Render(_))
    ));
}

#[test]
fn panel_content_orders_entries_and_stays_object_safe() {
    fn assert_object_safe(_: &dyn OverlayHandle) {}

    struct FakeHandle;
    impl OverlayHandle for FakeHandle {
        fn show(&mut self, _panel: &PanelContent) -> Result<(), OverlayError> {
            Ok(())
        }
        fn hide(&mut self) -> Result<(), OverlayError> {
            Ok(())
        }
        fn destroy(&mut self) {}
    }

    let handle = FakeHandle;
    assert_object_safe(&handle);

    let panel = PanelContent::new(vec![
        PanelEntry::previous("old"),
        PanelEntry::current("new"),
    ]);
    assert_eq!(panel.len(), 2);
    assert_eq!(panel.current().unwrap().text(), "new");
    assert_eq!(panel.entries()[0].kind(), PanelEntryKind::Previous);
    assert!(PanelEntry::pending("source").is_placeholder());
}

#[test]
fn translation_styles_have_stable_ids_and_roundtrip() {
    assert_eq!(TranslationStyle::default(), TranslationStyle::Neutral);
    assert_eq!(TranslationStyle::ALL.len(), 14);
    for style in TranslationStyle::ALL {
        assert_eq!(style.as_str().parse::<TranslationStyle>(), Ok(style));
        assert_eq!(style.to_string(), style.as_str());
    }
    assert_eq!(TranslationStyle::SciFi.as_str(), "sci-fi");
    assert_eq!(
        TranslationStyle::PostApocalyptic.as_str(),
        "post-apocalyptic"
    );
}

#[test]
fn translation_style_rejects_unknown_ids() {
    assert!("pirate".parse::<TranslationStyle>().is_err());
    assert!("".parse::<TranslationStyle>().is_err());
    assert!("Neutral".parse::<TranslationStyle>().is_err());
}

#[test]
fn status_events_carry_stage_and_no_secret_text() {
    let event = StatusEvent::Error {
        stage: Stage::Translation,
        message: "timeout".into(),
    };
    assert_eq!(event.clone(), event);
    assert!(matches!(
        event,
        StatusEvent::Error {
            stage: Stage::Translation,
            ..
        }
    ));

    let ocr = StatusEvent::Ocr {
        language: Language::Ja,
        confidence: 0.9,
        chars: 12,
        duration_ms: 120,
    };
    assert!(matches!(
        ocr,
        StatusEvent::Ocr {
            language: Language::Ja,
            ..
        }
    ));
}
