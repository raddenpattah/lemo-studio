use serde::{Deserialize, Serialize};

const MAX_SOURCE_PIXELS: u64 = 100_000_000;
const MAX_SAMPLE_SIDE: u16 = 128;
const MAX_CALLOUTS: u8 = 8;

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct CompositionRequest {
    pub source_width: u32,
    pub source_height: u32,
    pub target_aspect_ratio: String,
    pub sample_width: u16,
    pub sample_height: u16,
    pub rgba_samples: Vec<u8>,
    pub callout_count: u8,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct CompositionResult {
    pub source_width: u32,
    pub source_height: u32,
    pub source_aspect_ratio: f64,
    pub target_aspect_ratio: String,
    pub analysis_method: String,
    pub confidence: f64,
    pub estimated_object: NormalizedRect,
    pub safe_margins: SafeMargins,
    pub warnings: Vec<String>,
    pub candidates: Vec<LayoutCandidate>,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Point {
    pub x: f64,
    pub y: f64,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct NormalizedRect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SafeMargins {
    pub left: f64,
    pub right: f64,
    pub top: f64,
    pub bottom: f64,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct LayoutCandidate {
    pub id: String,
    pub name: String,
    pub text_position: NormalizedRect,
    pub callouts: Vec<CalloutPlacement>,
    pub scores: LayoutScores,
    pub score: f64,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct CalloutPlacement {
    pub id: String,
    pub anchor: Point,
    pub line_end: Point,
    pub path: Vec<Point>,
    pub label: NormalizedRect,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct LayoutScores {
    pub object_clearance: f64,
    pub text_readability: f64,
    pub callout_distance: f64,
    pub balance: f64,
    pub safe_margins: f64,
}

pub fn analyze(request: &CompositionRequest) -> Result<CompositionResult, String> {
    validate_request(request)?;
    let luma = request
        .rgba_samples
        .chunks_exact(4)
        .map(|rgba| {
            0.2126 * f64::from(rgba[0]) + 0.7152 * f64::from(rgba[1]) + 0.0722 * f64::from(rgba[2])
        })
        .collect::<Vec<_>>();
    let (estimated_object, focus, mean_edge, has_activity) =
        estimate_visual_activity(&luma, request.sample_width, request.sample_height);
    let source_aspect_ratio = f64::from(request.source_width) / f64::from(request.source_height);
    let target_aspect_ratio = target_aspect(&request.target_aspect_ratio);
    let crop = crop_for_aspects(source_aspect_ratio, target_aspect_ratio);
    let target_object = map_source_rect_to_target(estimated_object, crop);
    let target_focus = map_source_point_to_target(focus, crop);
    let safe_margins = safe_margins_for(&request.target_aspect_ratio);
    let mut candidates = build_candidates(
        request,
        &luma,
        target_object,
        target_focus,
        crop,
        safe_margins,
    );
    candidates.sort_by(|left, right| {
        right
            .score
            .total_cmp(&left.score)
            .then_with(|| left.id.cmp(&right.id))
    });

    let mut warnings = vec![
        "Estimated content is based on high-contrast edges, not semantic object recognition; review and edit the result.".to_string(),
    ];
    if !has_activity {
        warnings.push(
            "The image has little detectable edge activity; a centered fallback estimate is shown."
                .to_string(),
        );
    }

    Ok(CompositionResult {
        source_width: request.source_width,
        source_height: request.source_height,
        source_aspect_ratio,
        target_aspect_ratio: request.target_aspect_ratio.clone(),
        analysis_method: "downsampled-edge-activity-heuristic".to_string(),
        confidence: if has_activity {
            (0.18 + mean_edge / 80.0).clamp(0.18, 0.72)
        } else {
            0.12
        },
        estimated_object,
        safe_margins,
        warnings,
        candidates,
    })
}

#[derive(Clone, Copy)]
struct Crop {
    visible_width: f64,
    visible_height: f64,
    x: f64,
    y: f64,
}

fn target_aspect(value: &str) -> f64 {
    match value {
        "9:16" => 9.0 / 16.0,
        "16:9" => 16.0 / 9.0,
        _ => 1.0,
    }
}

fn crop_for_aspects(source: f64, target: f64) -> Crop {
    let visible_width = if source > target {
        target / source
    } else {
        1.0
    };
    let visible_height = if source < target {
        source / target
    } else {
        1.0
    };
    Crop {
        visible_width,
        visible_height,
        x: (1.0 - visible_width) / 2.0,
        y: (1.0 - visible_height) / 2.0,
    }
}

fn map_source_point_to_target(point: Point, crop: Crop) -> Point {
    Point {
        x: ((point.x - crop.x) / crop.visible_width).clamp(0.0, 1.0),
        y: ((point.y - crop.y) / crop.visible_height).clamp(0.0, 1.0),
    }
}

fn map_source_rect_to_target(rect: NormalizedRect, crop: Crop) -> NormalizedRect {
    let left = ((rect.x - crop.x) / crop.visible_width).clamp(0.0, 1.0);
    let top = ((rect.y - crop.y) / crop.visible_height).clamp(0.0, 1.0);
    let right = ((rect.x + rect.width - crop.x) / crop.visible_width).clamp(0.0, 1.0);
    let bottom = ((rect.y + rect.height - crop.y) / crop.visible_height).clamp(0.0, 1.0);
    NormalizedRect {
        x: left,
        y: top,
        width: (right - left).max(0.0),
        height: (bottom - top).max(0.0),
    }
}

fn map_target_rect_to_source(rect: NormalizedRect, crop: Crop) -> NormalizedRect {
    NormalizedRect {
        x: crop.x + rect.x * crop.visible_width,
        y: crop.y + rect.y * crop.visible_height,
        width: rect.width * crop.visible_width,
        height: rect.height * crop.visible_height,
    }
}

fn validate_request(request: &CompositionRequest) -> Result<(), String> {
    if request.source_width == 0
        || request.source_height == 0
        || u64::from(request.source_width) * u64::from(request.source_height) > MAX_SOURCE_PIXELS
    {
        return Err(
            "Image dimensions must be positive and no larger than 100 megapixels.".to_string(),
        );
    }
    if !(8..=MAX_SAMPLE_SIDE).contains(&request.sample_width)
        || !(8..=MAX_SAMPLE_SIDE).contains(&request.sample_height)
    {
        return Err("The analysis sample must be between 8 and 128 pixels per side.".to_string());
    }
    let expected_bytes = usize::from(request.sample_width)
        .checked_mul(usize::from(request.sample_height))
        .and_then(|pixels| pixels.checked_mul(4))
        .ok_or_else(|| "The image analysis sample size is invalid.".to_string())?;
    if request.rgba_samples.len() != expected_bytes {
        return Err("The image sample must contain exactly four RGBA bytes per pixel.".to_string());
    }
    if request.callout_count > MAX_CALLOUTS {
        return Err("At most eight callouts can be analyzed at once.".to_string());
    }
    if !["9:16", "16:9", "1:1"].contains(&request.target_aspect_ratio.as_str()) {
        return Err("Target aspect ratio must be 9:16, 16:9, or 1:1.".to_string());
    }
    Ok(())
}

fn estimate_visual_activity(
    luma: &[f64],
    width: u16,
    height: u16,
) -> (NormalizedRect, Point, f64, bool) {
    let width_usize = usize::from(width);
    let height_usize = usize::from(height);
    let mut edges = vec![0.0; luma.len()];
    let mut edge_sum = 0.0;
    for y in 0..height_usize {
        for x in 0..width_usize {
            let index = y * width_usize + x;
            let horizontal = if x + 1 < width_usize {
                (luma[index] - luma[index + 1]).abs()
            } else {
                0.0
            };
            let vertical = if y + 1 < height_usize {
                (luma[index] - luma[index + width_usize]).abs()
            } else {
                0.0
            };
            let magnitude = horizontal.hypot(vertical);
            edges[index] = magnitude;
            edge_sum += magnitude;
        }
    }

    let mean_edge = edge_sum / edges.len() as f64;
    let threshold = mean_edge.mul_add(0.7, 2.0).max(5.0);
    let mut min_x = width_usize;
    let mut min_y = height_usize;
    let mut max_x = 0usize;
    let mut max_y = 0usize;
    let mut weighted_x = 0.0;
    let mut weighted_y = 0.0;
    let mut total_weight = 0.0;
    for (index, edge) in edges.iter().enumerate() {
        if *edge < threshold {
            continue;
        }
        let x = index % width_usize;
        let y = index / width_usize;
        min_x = min_x.min(x);
        min_y = min_y.min(y);
        max_x = max_x.max(x);
        max_y = max_y.max(y);
        weighted_x += (x as f64 + 0.5) * edge;
        weighted_y += (y as f64 + 0.5) * edge;
        total_weight += edge;
    }

    if total_weight <= f64::EPSILON {
        return (
            NormalizedRect {
                x: 0.35,
                y: 0.3,
                width: 0.3,
                height: 0.4,
            },
            Point { x: 0.5, y: 0.5 },
            mean_edge,
            false,
        );
    }

    let padding_x = (width_usize as f64 * 0.025).ceil() as usize;
    let padding_y = (height_usize as f64 * 0.025).ceil() as usize;
    min_x = min_x.saturating_sub(padding_x);
    min_y = min_y.saturating_sub(padding_y);
    max_x = (max_x + padding_x).min(width_usize - 1);
    max_y = (max_y + padding_y).min(height_usize - 1);
    let rect = NormalizedRect {
        x: min_x as f64 / width_usize as f64,
        y: min_y as f64 / height_usize as f64,
        width: (max_x - min_x + 1) as f64 / width_usize as f64,
        height: (max_y - min_y + 1) as f64 / height_usize as f64,
    };
    let focus = Point {
        x: (weighted_x / total_weight / width_usize as f64).clamp(0.0, 1.0),
        y: (weighted_y / total_weight / height_usize as f64).clamp(0.0, 1.0),
    };
    (rect, focus, mean_edge, true)
}

fn safe_margins_for(aspect_ratio: &str) -> SafeMargins {
    match aspect_ratio {
        "9:16" => SafeMargins {
            left: 0.055,
            right: 0.055,
            top: 0.045,
            bottom: 0.045,
        },
        "16:9" => SafeMargins {
            left: 0.04,
            right: 0.04,
            top: 0.07,
            bottom: 0.07,
        },
        _ => SafeMargins {
            left: 0.06,
            right: 0.06,
            top: 0.06,
            bottom: 0.06,
        },
    }
}

fn build_candidates(
    request: &CompositionRequest,
    luma: &[f64],
    object: NormalizedRect,
    focus: Point,
    crop: Crop,
    margins: SafeMargins,
) -> Vec<LayoutCandidate> {
    let (text_width, text_height) = match request.target_aspect_ratio.as_str() {
        "9:16" => (0.4, 0.105),
        "16:9" => (0.3, 0.15),
        _ => (0.34, 0.12),
    };
    let x_left = margins.left;
    let x_right = 1.0 - margins.right - text_width;
    let y_top = margins.top;
    let y_bottom = 1.0 - margins.bottom - text_height;
    let y_center = (1.0 - text_height) / 2.0;
    let positions = [
        ("top-left", x_left, y_top),
        ("top-right", x_right, y_top),
        ("bottom-left", x_left, y_bottom),
        ("bottom-right", x_right, y_bottom),
        ("center-left", x_left, y_center),
        ("center-right", x_right, y_center),
    ];

    positions
        .into_iter()
        .map(|(id, x, y)| {
            let text_position = NormalizedRect {
                x,
                y,
                width: text_width,
                height: text_height,
            };
            let callouts = make_callouts(request.callout_count, object, text_position, margins);
            let object_clearance = 1.0
                - overlap_ratio(text_position, object).max(mean_callout_overlap(&callouts, object));
            let text_readability = readability_score(
                luma,
                request.sample_width,
                request.sample_height,
                map_target_rect_to_source(text_position, crop),
            );
            let callout_distance = mean_callout_distance(&callouts);
            let text_center = Point {
                x: text_position.x + text_position.width / 2.0,
                y: text_position.y + text_position.height / 2.0,
            };
            let balance_distance = (text_center.x - focus.x).hypot(text_center.y - focus.y);
            let balance = (1.0 - (balance_distance - 0.32).abs() / 0.55).clamp(0.0, 1.0);
            let safe_score = if rect_is_safe(text_position, margins)
                && callouts
                    .iter()
                    .all(|callout| rect_is_safe(callout.label, margins))
            {
                1.0
            } else {
                0.0
            };
            let scores = LayoutScores {
                object_clearance,
                text_readability,
                callout_distance,
                balance,
                safe_margins: safe_score,
            };
            let score = object_clearance * 0.34
                + text_readability * 0.25
                + callout_distance * 0.16
                + balance * 0.15
                + safe_score * 0.10;
            LayoutCandidate {
                id: id.to_string(),
                name: id.replace('-', " "),
                text_position,
                callouts,
                scores,
                score,
            }
        })
        .collect()
}

fn make_callouts(
    count: u8,
    object: NormalizedRect,
    text: NormalizedRect,
    margins: SafeMargins,
) -> Vec<CalloutPlacement> {
    if count == 0 {
        return Vec::new();
    }
    let is_text_left = text.x + text.width / 2.0 < 0.5;
    let label_width: f64 = 0.20;
    let available_height = 1.0 - margins.top - margins.bottom;
    let row_height = available_height / f64::from(count);
    let label_height = 0.06_f64.min(row_height * 0.62);
    let label_x = if is_text_left {
        1.0 - margins.right - label_width
    } else {
        margins.left
    };
    let focus = Point {
        x: object.x + object.width / 2.0,
        y: object.y + object.height / 2.0,
    };

    (0..count)
        .map(|index| {
            let fraction = (f64::from(index) + 0.5) / f64::from(count);
            let label = NormalizedRect {
                x: label_x,
                y: margins.top + fraction * available_height - label_height / 2.0,
                width: label_width,
                height: label_height,
            };
            let label_center = Point {
                x: label.x + label.width / 2.0,
                y: label.y + label.height / 2.0,
            };
            let anchor = match index % 4 {
                0 => Point {
                    x: focus.x,
                    y: object.y,
                },
                1 => Point {
                    x: object.x + object.width,
                    y: focus.y,
                },
                2 => Point {
                    x: focus.x,
                    y: object.y + object.height,
                },
                _ => Point {
                    x: object.x,
                    y: focus.y,
                },
            };
            let line_end = Point {
                x: if label_center.x > anchor.x {
                    label.x
                } else {
                    label.x + label.width
                },
                y: label_center.y,
            };
            let bend = Point {
                x: line_end.x,
                y: anchor.y,
            };
            CalloutPlacement {
                id: format!("callout-{}", index + 1),
                anchor,
                line_end,
                path: vec![anchor, bend, line_end],
                label,
            }
        })
        .collect()
}

fn readability_score(
    luma: &[f64],
    sample_width: u16,
    sample_height: u16,
    rect: NormalizedRect,
) -> f64 {
    let width = usize::from(sample_width);
    let height = usize::from(sample_height);
    let mut total = 0.0;
    let mut count = 0u32;
    for y in 0..height {
        for x in 0..width {
            let nx = (x as f64 + 0.5) / width as f64;
            let ny = (y as f64 + 0.5) / height as f64;
            if nx >= rect.x
                && nx <= rect.x + rect.width
                && ny >= rect.y
                && ny <= rect.y + rect.height
            {
                total += luma[y * width + x];
                count += 1;
            }
        }
    }
    let background = if count == 0 {
        luma.iter().sum::<f64>() / luma.len() as f64
    } else {
        total / f64::from(count)
    };
    let linear = background / 255.0;
    let white_contrast = 1.05 / (linear + 0.05);
    let black_contrast = (linear + 0.05) / 0.05;
    (white_contrast.max(black_contrast) / 21.0).clamp(0.0, 1.0)
}

fn overlap_ratio(left: NormalizedRect, right: NormalizedRect) -> f64 {
    let width = (left.x + left.width).min(right.x + right.width) - left.x.max(right.x);
    let height = (left.y + left.height).min(right.y + right.height) - left.y.max(right.y);
    if width <= 0.0 || height <= 0.0 {
        0.0
    } else {
        (width * height / (left.width * left.height)).clamp(0.0, 1.0)
    }
}

fn mean_callout_overlap(callouts: &[CalloutPlacement], object: NormalizedRect) -> f64 {
    if callouts.is_empty() {
        return 0.0;
    }
    callouts
        .iter()
        .map(|callout| overlap_ratio(callout.label, object))
        .sum::<f64>()
        / callouts.len() as f64
}

fn mean_callout_distance(callouts: &[CalloutPlacement]) -> f64 {
    if callouts.is_empty() {
        return 1.0;
    }
    callouts
        .iter()
        .map(|callout| {
            let distance = (callout.anchor.x - callout.line_end.x)
                .hypot(callout.anchor.y - callout.line_end.y);
            (1.0 - (distance - 0.28).abs() / 0.45).clamp(0.0, 1.0)
        })
        .sum::<f64>()
        / callouts.len() as f64
}

fn rect_is_safe(rect: NormalizedRect, margins: SafeMargins) -> bool {
    rect.x >= margins.left
        && rect.y >= margins.top
        && rect.x + rect.width <= 1.0 - margins.right
        && rect.y + rect.height <= 1.0 - margins.bottom
}

#[cfg(test)]
mod tests {
    use super::{CompositionRequest, analyze};

    fn request(aspect_ratio: &str, callout_count: u8, patterned: bool) -> CompositionRequest {
        let width = 32u16;
        let height = 32u16;
        let mut pixels = Vec::with_capacity(usize::from(width * height) * 4);
        for y in 0..height {
            for x in 0..width {
                let inside = (8..24).contains(&x) && (7..25).contains(&y);
                let value = if patterned && inside { 225 } else { 35 };
                pixels.extend_from_slice(&[value, value, value, 255]);
            }
        }
        CompositionRequest {
            source_width: 640,
            source_height: 640,
            target_aspect_ratio: aspect_ratio.to_string(),
            sample_width: width,
            sample_height: height,
            rgba_samples: pixels,
            callout_count,
        }
    }

    fn overlaps(left: super::NormalizedRect, right: super::NormalizedRect) -> bool {
        left.x < right.x + right.width
            && left.x + left.width > right.x
            && left.y < right.y + right.height
            && left.y + left.height > right.y
    }

    #[test]
    fn creates_safe_normalized_layouts_for_supported_formats() {
        for aspect in ["9:16", "16:9", "1:1"] {
            let result = analyze(&request(aspect, 2, true)).expect("analyze sample");
            assert_eq!(result.candidates.len(), 6);
            assert_eq!(result.target_aspect_ratio, aspect);
            for candidate in result.candidates {
                let text = candidate.text_position;
                assert!(text.x >= result.safe_margins.left);
                assert!(text.y >= result.safe_margins.top);
                assert!(text.x + text.width <= 1.0 - result.safe_margins.right);
                assert!(text.y + text.height <= 1.0 - result.safe_margins.bottom);
                assert!(candidate.score.is_finite());
                assert!(candidate.callouts.iter().all(|callout| {
                    callout.path.len() == 3
                        && (0.0..=1.0).contains(&callout.anchor.x)
                        && (0.0..=1.0).contains(&callout.anchor.y)
                }));
            }
        }
    }

    #[test]
    fn edge_estimate_is_editable_and_does_not_claim_semantic_detection() {
        let result = analyze(&request("9:16", 1, true)).expect("analyze sample");
        assert_eq!(
            result.analysis_method,
            "downsampled-edge-activity-heuristic"
        );
        assert!(result.warnings[0].contains("not semantic object recognition"));
        assert!(result.estimated_object.width > 0.0);
        assert!(result.estimated_object.height > 0.0);
        assert!(result.confidence <= 0.72);
    }

    #[test]
    fn uniform_image_uses_an_explicit_centered_fallback() {
        let result = analyze(&request("1:1", 0, false)).expect("analyze uniform sample");
        assert_eq!(result.confidence, 0.12);
        assert_eq!(result.estimated_object.x, 0.35);
        assert!(
            result
                .warnings
                .iter()
                .any(|warning| warning.contains("centered fallback"))
        );
    }

    #[test]
    fn callout_labels_do_not_overlap_each_other_or_text() {
        for count in [1, 2, 4, 8] {
            let result = analyze(&request("9:16", count, true)).expect("analyze sample");
            for candidate in result.candidates {
                for (index, callout) in candidate.callouts.iter().enumerate() {
                    assert!(!overlaps(callout.label, candidate.text_position));
                    for other in candidate.callouts.iter().skip(index + 1) {
                        assert!(!overlaps(callout.label, other.label));
                    }
                }
            }
        }
    }

    #[test]
    fn rejects_invalid_sample_dimensions_and_callout_counts() {
        let mut invalid = request("9:16", 1, true);
        invalid.rgba_samples.pop();
        assert!(analyze(&invalid).unwrap_err().contains("RGBA bytes"));
        let invalid = request("4:3", 1, true);
        assert!(analyze(&invalid).unwrap_err().contains("aspect ratio"));
        let invalid = request("9:16", 9, true);
        assert!(analyze(&invalid).unwrap_err().contains("eight callouts"));
    }
}
