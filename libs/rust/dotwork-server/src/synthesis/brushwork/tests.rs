//! Unit tests for Brushwork legacy synthesizer & skyline/sketch helpers.

use super::*;
use image::{DynamicImage, RgbaImage};
use crate::dotproj::{SourceRole, SourceStorage};
use crate::synthesis::NullSynthesisHost;

fn make_doodle_png() -> Vec<u8> {
    let mut img = RgbaImage::from_pixel(256, 256, image::Rgba([255, 255, 255, 255]));
    // Draw a pointy triangular hat + round dumpling body in black ink
    for t in 0..100 {
        let y = 30 + t;
        let xl = 128 - (t * 60) / 100;
        let xr = 128 + (t * 60) / 100;
        for dx in 0..3 {
            img.put_pixel((xl + dx) as u32, y as u32, image::Rgba([16, 16, 16, 255]));
            img.put_pixel((xr - dx) as u32, y as u32, image::Rgba([16, 16, 16, 255]));
        }
    }
    for x in 68..=188 {
        for dy in 0..3 {
            img.put_pixel(x, 130 + dy, image::Rgba([16, 16, 16, 255]));
        }
    }
    for deg in 0..360 {
        let rad = (deg as f32).to_radians();
        let x = (128.0 + rad.cos() * 36.0) as u32;
        let y = (182.0 + rad.sin() * 36.0) as u32;
        for dx in 0..3 {
            img.put_pixel(x + dx, y, image::Rgba([16, 16, 16, 255]));
        }
    }
    encode_rgba_png(&img).expect("encode doodle png")
}

#[tokio::test]
async fn rough_doodle_is_detected_and_illustrated_into_brushwork() {
    let doodle_bytes = make_doodle_png();
    let decoded = image::load_from_memory(&doodle_bytes).expect("decode doodle");
    assert!(
        detect_rough_sketch(&decoded),
        "monochrome black-on-white doodle should be detected as rough sketch"
    );

    // Full-color vibrant painting should NOT be mistaken for a rough sketch
    let mut colorful = RgbaImage::new(160, 160);
    for (x, y, px) in colorful.enumerate_pixels_mut() {
        *px = image::Rgba([(x % 255) as u8, ((y * 2) % 255) as u8, 180, 255]);
    }
    assert!(
        !detect_rough_sketch(&DynamicImage::ImageRgba8(colorful)),
        "vivid full-color artwork should not trigger rough sketch detector"
    );

    let src_item = ProjectSourceItem {
        id: "src-doodle".to_string(),
        filename: "dumpling-ster.png".to_string(),
        media_type: "image/png".to_string(),
        sha256: "deadbeef".to_string(),
        bytes_len: doodle_bytes.len() as u64,
        storage: SourceStorage::Embedded,
        embedded_path: Some("raw/dumpling-ster.png".to_string()),
        external_path: None,
        width: Some(256),
        height: Some(256),
        duration_secs: None,
        palette: vec!["#ffffff".to_string(), "#101010".to_string()],
        role: SourceRole::Subject,
        note: None,
        added_at_ms: 0,
        derived: vec![],
    };
    let mut sources_files = BTreeMap::new();
    sources_files.insert("raw/dumpling-ster.png".to_string(), doodle_bytes);

    let req = SynthesisRequest {
        run_id: "run-doodle".to_string(),
        style_id: "brushwork-painting".to_string(),
        title: "Dumpling-ster".to_string(),
        art_direction: Some("warm cozy storybook".to_string()),
        sources: vec![src_item],
        sources_files,
    };
    let res = BrushworkSynthesizer
        .synthesize(&req, &NullSynthesisHost)
        .await
        .expect("synthesize rough doodle");
    assert!(
        res.derived_updates
            .iter()
            .any(|u| u.artifact.kind == "illustration"),
        "should emit an illustrated derived artifact for rough sketches"
    );
    assert!(
        res.output.summary.contains("rough sketch"),
        "summary should note sketch illustration: {}",
        res.output.summary
    );
    let book_val: Value =
        serde_json::from_slice(res.output.book_json.as_ref().expect("book_json")).expect("parse book");
    assert!(
        book_val.pointer("/look/bg").and_then(Value::as_str).is_some(),
        "rough sketch book should include warm paper look.bg: {book_val}"
    );
    let sky_colours = book_val
        .pointer("/entities/sky/forms/main/painting/colours")
        .and_then(Value::as_array)
        .expect("sky colours");
    assert!(
        !sky_colours.iter().any(|c| c.as_str() == Some("#0c1322")),
        "rough sketch on warm paper must not use dark navy sky backdrop"
    );
}

#[tokio::test]
async fn doodle_motion_inference_and_three_live_chat_options() {
    let doodle_bytes = make_doodle_png();
    let src_item = ProjectSourceItem {
        id: "src-wind".to_string(),
        filename: "sailboat-wind.png".to_string(),
        media_type: "image/png".to_string(),
        sha256: "feedface".to_string(),
        bytes_len: doodle_bytes.len() as u64,
        storage: SourceStorage::Embedded,
        embedded_path: Some("raw/sailboat-wind.png".to_string()),
        external_path: None,
        width: Some(256),
        height: Some(256),
        duration_secs: None,
        palette: vec!["#ffffff".to_string(), "#101010".to_string()],
        role: SourceRole::Subject,
        note: None,
        added_at_ms: 0,
        derived: vec![],
    };
    let mut sources_files = BTreeMap::new();
    sources_files.insert("raw/sailboat-wind.png".to_string(), doodle_bytes);

    // Turn 0: initial drop without art direction -> asks clarifying question + quick replies, no premature staged options
    let turn0 = BrushworkSynthesizer
        .synthesize(
            &SynthesisRequest {
                run_id: "run-0".to_string(),
                style_id: "brushwork-painting".to_string(),
                title: "Sailboat".to_string(),
                art_direction: None,
                sources: vec![src_item.clone()],
                sources_files: sources_files.clone(),
            },
            &NullSynthesisHost,
        )
        .await
        .expect("turn 0");
    assert!(!turn0.output.quick_replies.is_empty(), "Turn 0 should offer clarifying quick replies");
    assert!(turn0.output.staged_variations.is_empty(), "Turn 0 should wait for user clarification before staging 3 takes");

    // Turn 1: user clarifies vibe + wind motion -> wires live wind_stream Arrow + gust flow AND stages 3 toggleable options!
    let turn1 = BrushworkSynthesizer
        .synthesize(
            &SynthesisRequest {
                run_id: "run-1".to_string(),
                style_id: "brushwork-painting".to_string(),
                title: "Sailboat".to_string(),
                art_direction: Some("Painterly dreamscape with wind sweeping left to right".to_string()),
                sources: vec![src_item],
                sources_files,
            },
            &NullSynthesisHost,
        )
        .await
        .expect("turn 1");
    assert_eq!(turn1.output.staged_variations.len(), 3, "Turn 1 should stage 3 live-toggleable options");
    let book_val: Value =
        serde_json::from_slice(turn1.output.book_json.as_ref().expect("book_json")).expect("parse");
    assert!(
        book_val.pointer("/entities/wind_stream_1/forms/main/arrow").is_some(),
        "inferred wind motion should emit live wind_stream_1 Arrow particle layer"
    );

    // If DOTWORK_DOODLES_DIR is set, verify ALL real generated sketchbook/napkin doodles are detected cleanly!
    if let Ok(dir) = std::env::var("DOTWORK_DOODLES_DIR") {
        let mut count = 0usize;
        for entry in std::fs::read_dir(&dir).expect("read DOTWORK_DOODLES_DIR") {
            let path = entry.expect("entry").path();
            if path.extension().and_then(|e| e.to_str()).is_some_and(|e| e == "jpg" || e == "png") {
                let bytes = std::fs::read(&path).expect("read doodle");
                let img = image::load_from_memory(&bytes).expect("decode doodle");
                let detected = detect_rough_sketch(&img);
                assert!(
                    detected,
                    "Expected real doodle {:?} to be detected as rough sketch!",
                    path.file_name()
                );
                count += 1;
            }
        }
        assert!(count >= 6, "expected at least 6 real test doodles, found {count}");
    }
}
