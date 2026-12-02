use crate::production_specification::{
    CameraBehavior, ProductInformation, ProductionCallout, ProductionSpecification, VisualDirection,
};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug)]
pub struct ProductionRenderAsset {
    pub relative_path: String,
    pub source_path: PathBuf,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ProductionRenderCanvas {
    pub width: u16,
    pub height: u16,
    pub fps: u16,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ProductionRenderScene {
    pub id: String,
    pub order: u16,
    pub phase: String,
    pub title: String,
    pub description: String,
    pub camera_behavior: Option<CameraBehavior>,
    pub transition: String,
    pub start_frame: u32,
    pub end_frame: u32,
    pub image_asset: String,
    pub callouts: Vec<ProductionCallout>,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ProductionRenderDocument {
    pub kind: String,
    pub canvas: ProductionRenderCanvas,
    pub duration_seconds: f64,
    pub total_frames: u32,
    pub product: ProductInformation,
    pub visual_direction: VisualDirection,
    pub scenes: Vec<ProductionRenderScene>,
}

pub fn document_for_specification(
    specification: &ProductionSpecification,
) -> Result<ProductionRenderDocument, String> {
    crate::production_specification::validate_specification(specification)?;

    let mut image_assets = HashMap::new();
    for scene in &specification.storyboard {
        if image_assets.contains_key(&scene.image_id) {
            continue;
        }
        let image = specification
            .product_images
            .iter()
            .find(|image| image.id == scene.image_id)
            .ok_or_else(|| format!("Scene “{}” refers to a missing product image.", scene.title))?;
        let extension = match image.content_type.as_str() {
            "image/jpeg" => "jpg",
            "image/png" => "png",
            "image/webp" => "webp",
            _ => {
                return Err(format!(
                    "Unsupported format for product image “{}”.",
                    image.file_name
                ));
            }
        };
        let relative_path = format!("assets/image-{}.{}", image_assets.len(), extension);
        image_assets.insert(scene.image_id.clone(), relative_path.clone());
    }

    let scenes = specification
        .storyboard
        .iter()
        .map(|scene| {
            let image_asset = image_assets
                .get(&scene.image_id)
                .cloned()
                .ok_or_else(|| format!("Scene “{}” has no resolved image asset.", scene.title))?;
            let callouts = if scene.id == format!("scene-detail-{}", scene.image_id) {
                specification
                    .compositions
                    .iter()
                    .find(|composition| composition.image_id == scene.image_id)
                    .map(|composition| composition.callouts.clone())
                    .unwrap_or_default()
            } else {
                Vec::new()
            };
            Ok(ProductionRenderScene {
                id: scene.id.clone(),
                order: scene.order,
                phase: scene.phase.clone(),
                title: scene.title.clone(),
                description: scene.description.clone(),
                camera_behavior: scene.camera_behavior,
                transition: scene.transition.clone(),
                start_frame: scene.start_frame,
                end_frame: scene.end_frame,
                image_asset,
                callouts,
            })
        })
        .collect::<Result<Vec<_>, String>>()?;

    let document = ProductionRenderDocument {
        kind: "production-specification".to_string(),
        canvas: ProductionRenderCanvas {
            width: u16::try_from(specification.video_format.width)
                .map_err(|_| "The render canvas width is out of range.".to_string())?,
            height: u16::try_from(specification.video_format.height)
                .map_err(|_| "The render canvas height is out of range.".to_string())?,
            fps: specification.video_format.fps,
        },
        duration_seconds: f64::from(specification.video_format.total_duration_seconds),
        total_frames: specification.video_format.total_frames,
        product: specification.product.clone(),
        visual_direction: specification.visual_direction.clone(),
        scenes,
    };
    Ok(document)
}

pub fn matching_project_specifications(
    document: &ProductionRenderDocument,
    specifications: &[(i64, ProductionSpecification)],
) -> Result<Vec<(i64, u64)>, String> {
    let mut matches = Vec::new();
    for (project_id, specification) in specifications {
        if specification.project.project_id != *project_id {
            return Err(format!(
                "Saved production specification for project {project_id} belongs to another project."
            ));
        }
        if document_for_specification(specification)? == *document {
            matches.push((*project_id, specification.metadata.updated_at_unix_ms));
        }
    }
    Ok(matches)
}

pub fn adapt(
    specification: &ProductionSpecification,
    asset_root: &Path,
) -> Result<(ProductionRenderDocument, Vec<ProductionRenderAsset>), String> {
    let document = document_for_specification(specification)?;
    let mut assets = Vec::new();
    let mut seen_images = HashSet::new();
    let mut total_asset_bytes = 0u64;
    for scene in &specification.storyboard {
        if !seen_images.insert(scene.image_id.clone()) {
            continue;
        }
        let image = specification
            .product_images
            .iter()
            .find(|image| image.id == scene.image_id)
            .ok_or_else(|| format!("Scene “{}” refers to a missing product image.", scene.title))?;
        let source_path = crate::production_specification_image_path(
            asset_root,
            specification.project.project_id,
            image,
        )?;
        let metadata = fs::metadata(&source_path).map_err(|error| {
            if error.kind() == std::io::ErrorKind::NotFound {
                format!(
                    "Required product image “{}” is missing from project storage. Reselect it in the preview, save the specification, then render again.",
                    image.file_name
                )
            } else {
                format!(
                    "Could not read required project image “{}”: {error}",
                    image.file_name
                )
            }
        })?;
        if !metadata.is_file()
            || metadata.len() == 0
            || metadata.len() > u64::try_from(crate::MAX_PRODUCTION_IMAGE_BYTES).unwrap_or(u64::MAX)
        {
            return Err(format!(
                "Saved product image “{}” is empty or exceeds 25 MB. Reselect it and save the specification before rendering.",
                image.file_name
            ));
        }
        total_asset_bytes = total_asset_bytes
            .checked_add(metadata.len())
            .ok_or_else(|| "The total production image size overflowed.".to_string())?;
        if total_asset_bytes
            > u64::try_from(crate::MAX_PRODUCTION_IMAGE_TOTAL_BYTES).unwrap_or(u64::MAX)
        {
            return Err("Project images exceed the 100 MB render asset limit.".to_string());
        }
        let bytes = fs::read(&source_path).map_err(|error| {
            format!(
                "Could not read required project image “{}”: {error}",
                image.file_name
            )
        })?;
        if !crate::image_has_expected_format(&bytes, &image.content_type) {
            return Err(format!(
                "Saved product image “{}” is damaged. Reselect it and save the specification before rendering.",
                image.file_name
            ));
        }
        let relative_path = document
            .scenes
            .iter()
            .find(|render_scene| render_scene.id == scene.id)
            .map(|render_scene| render_scene.image_asset.clone())
            .ok_or_else(|| format!("Scene “{}” has no resolved image asset.", scene.title))?;
        assets.push(ProductionRenderAsset {
            relative_path,
            source_path,
        });
    }
    validate_document(&document, &assets)?;
    Ok((document, assets))
}

pub fn validate_document(
    document: &ProductionRenderDocument,
    assets: &[ProductionRenderAsset],
) -> Result<(), String> {
    let expected_dimensions = match (document.canvas.width, document.canvas.height) {
        (720, 1280) | (1280, 720) | (1080, 1080) => true,
        _ => false,
    };
    let expected_frames = document.duration_seconds * f64::from(document.canvas.fps);
    if !expected_dimensions
        || document.canvas.fps == 0
        || document.canvas.fps > 120
        || !document.duration_seconds.is_finite()
        || document.duration_seconds <= 0.0
        || !expected_frames.is_finite()
        || expected_frames.fract() != 0.0
        || expected_frames != f64::from(document.total_frames)
        || document.scenes.is_empty()
        || document.scenes.len() > 64
    {
        return Err("The adapted render format, duration, or frame count is invalid.".to_string());
    }

    let available_assets = assets
        .iter()
        .map(|asset| asset.relative_path.as_str())
        .collect::<std::collections::HashSet<_>>();
    let mut cursor = 0u32;
    for (index, scene) in document.scenes.iter().enumerate() {
        if scene.order != index as u16
            || scene.start_frame != cursor
            || scene.end_frame <= scene.start_frame
            || scene.end_frame > document.total_frames
            || !available_assets.contains(scene.image_asset.as_str())
            || scene.title.trim().is_empty()
            || scene.description.trim().is_empty()
        {
            return Err(format!(
                "Adapted scene {} has an invalid order, boundary, or image asset.",
                index + 1
            ));
        }
        for callout in &scene.callouts {
            if callout.animation.start_frame < scene.start_frame
                || callout.animation.start_frame >= callout.animation.end_frame
                || callout.animation.end_frame > scene.end_frame
            {
                return Err(format!(
                    "Callout “{}” falls outside its adapted scene.",
                    callout.text
                ));
            }
        }
        cursor = scene.end_frame;
    }
    if cursor != document.total_frames {
        return Err("Adapted scenes do not exactly cover the requested frame range.".to_string());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{
        adapt, document_for_specification, matching_project_specifications, validate_document,
    };
    use crate::production_specification::{
        AudioDirection, CameraBehavior, CompositionSelection, GenerateSpecificationRequest, ProductImageReference,
        ProductInformation, VerifiedSpecification, VideoFormat, VisualDirection, generate_local,
    };
    use crate::smart_composition::{CompositionRequest, analyze};
    use std::fs;
    use std::path::{Path, PathBuf};
    use std::sync::atomic::{AtomicU64, Ordering};

    fn specification() -> crate::production_specification::ProductionSpecification {
        let image = ProductImageReference {
            id: "image-main".to_string(),
            file_name: "product.png".to_string(),
            content_type: "image/png".to_string(),
            width: 640,
            height: 640,
        };
        let mut rgba_samples = Vec::new();
        for y in 0..16u16 {
            for x in 0..16u16 {
                let level = if (4..12).contains(&x) && (3..13).contains(&y) {
                    220
                } else {
                    30
                };
                rgba_samples.extend_from_slice(&[level, level, level, 255]);
            }
        }
        let analysis = analyze(&CompositionRequest {
            source_width: image.width,
            source_height: image.height,
            target_aspect_ratio: "9:16".to_string(),
            sample_width: 16,
            sample_height: 16,
            rgba_samples,
            callout_count: 2,
        })
        .expect("analyze test image");
        let selected = analysis.candidates[0].clone();
        let request = GenerateSpecificationRequest {
            project_id: 1,
            project_name: "Test Project".to_string(),
            product: ProductInformation {
                name: "Test Product".to_string(),
                category: "Tools".to_string(),
                description: "User-supplied product description.".to_string(),
                verified_specifications: vec![VerifiedSpecification {
                    name: "Voltage".to_string(),
                    value: "18V".to_string(),
                    source: "User-supplied label".to_string(),
                }],
            },
            user_prompt: "A short product introduction.".to_string(),
            production_objectives: vec!["Introduce the supplied product".to_string()],
            target_audience: "Audience supplied by the user".to_string(),
            video_format: VideoFormat {
                aspect_ratio: "9:16".to_string(),
                width: 720,
                height: 1280,
                fps: 24,
                total_duration_seconds: 15,
                total_frames: 360,
            },
            visual_direction: Some(VisualDirection::default()),
            product_images: vec![image.clone()],
            compositions: vec![CompositionSelection {
                image_id: image.id,
                selected_candidate_id: selected.id,
                selected_text_position: selected.text_position,
                analysis,
            }],
            audio: AudioDirection {
                narration_instruction: "Optional; no generated narration.".to_string(),
                language: "English".to_string(),
                music_mood: "Minimal electronic".to_string(),
            },
        };
        generate_local(&request).expect("generate test specification")
    }

    fn temp_asset_root() -> PathBuf {
        static NEXT_ROOT_ID: AtomicU64 = AtomicU64::new(0);
        std::env::temp_dir().join(format!(
            "lemo-production-render-test-{}-{}",
            std::process::id(),
            NEXT_ROOT_ID.fetch_add(1, Ordering::Relaxed)
        ))
    }

    fn write_test_image(
        root: &Path,
        spec: &crate::production_specification::ProductionSpecification,
    ) {
        let image = &spec.product_images[0];
        let path = crate::production_specification_image_path(root, spec.project.project_id, image)
            .expect("resolve managed image");
        fs::create_dir_all(path.parent().expect("image parent")).expect("create image folder");
        fs::write(&path, b"\x89PNG\r\n\x1a\n").expect("write PNG signature fixture");
    }

    #[test]
    fn render_document_carries_each_storyboard_camera_behavior() {
        let mut spec = specification();
        spec.storyboard[0].camera_behavior = Some(CameraBehavior::SlowPush);
        spec.storyboard[1].camera_behavior = Some(CameraBehavior::PanLeft);
        spec.storyboard[2].camera_behavior = Some(CameraBehavior::PanRight);

        let document = document_for_specification(&spec).expect("build render document");

        assert_eq!(document.scenes[0].camera_behavior, Some(CameraBehavior::SlowPush));
        assert_eq!(document.scenes[1].camera_behavior, Some(CameraBehavior::PanLeft));
        assert_eq!(document.scenes[2].camera_behavior, Some(CameraBehavior::PanRight));
    }

    #[test]
    fn adapts_scene_order_callouts_assets_and_visual_direction_deterministically() {
        let spec = specification();
        let root = temp_asset_root();
        write_test_image(&root, &spec);

        let (first, first_assets) = adapt(&spec, &root).expect("adapt first time");
        let (second, second_assets) = adapt(&spec, &root).expect("adapt second time");
        assert_eq!(
            first,
            document_for_specification(&spec).expect("build identity document")
        );
        assert_eq!(
            serde_json::to_string(&first).unwrap(),
            serde_json::to_string(&second).unwrap()
        );
        assert_eq!(
            first_assets[0].relative_path,
            second_assets[0].relative_path
        );
        assert_eq!(first.canvas.width, spec.video_format.width as u16);
        assert_eq!(first.canvas.height, spec.video_format.height as u16);
        assert_eq!(first.canvas.fps, spec.video_format.fps);
        assert_eq!(first.total_frames, 360);
        assert_eq!(
            first
                .scenes
                .iter()
                .map(|scene| scene.phase.as_str())
                .collect::<Vec<_>>(),
            ["opening", "detail", "closing"]
        );
        assert!(first.scenes[0].callouts.is_empty());
        assert_eq!(
            first.scenes[1].callouts.len(),
            spec.compositions[0].callouts.len()
        );
        for (adapted, original) in first.scenes[1]
            .callouts
            .iter()
            .zip(&spec.compositions[0].callouts)
        {
            assert_eq!(
                adapted.animation.start_frame,
                original.animation.start_frame
            );
            assert_eq!(adapted.animation.end_frame, original.animation.end_frame);
        }
        assert_eq!(first.visual_direction, spec.visual_direction);
        assert!(
            first
                .scenes
                .iter()
                .all(|scene| scene.image_asset == first_assets[0].relative_path)
        );
        fs::remove_dir_all(root).expect("remove render fixture");
    }

    #[test]
    fn legacy_render_matching_requires_a_unique_project_specification() {
        let spec = specification();
        let document = document_for_specification(&spec).expect("build render identity");
        assert_eq!(
            matching_project_specifications(&document, &[(1, spec.clone())])
                .expect("match a unique project"),
            [(1, spec.metadata.updated_at_unix_ms)]
        );

        let mut duplicate = spec.clone();
        duplicate.id = "production-spec-2".to_string();
        duplicate.project.project_id = 2;
        duplicate.project.project_name = "Another project".to_string();
        assert_eq!(
            matching_project_specifications(&document, &[(1, spec), (2, duplicate)])
                .expect("detect duplicate project content")
                .len(),
            2
        );
    }

    #[test]
    fn missing_managed_image_is_a_clear_render_blocker() {
        let spec = specification();
        let root = temp_asset_root();
        let error = adapt(&spec, &root).unwrap_err();
        assert!(error.contains("product.png"));
        assert!(error.contains("Reselect it"));
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn rejects_frame_count_mismatch_and_scene_boundary_overflow() {
        let spec = specification();
        let root = temp_asset_root();
        write_test_image(&root, &spec);
        let (mut document, assets) = adapt(&spec, &root).expect("adapt valid spec");
        document.total_frames = 359;
        assert!(
            validate_document(&document, &assets)
                .unwrap_err()
                .contains("frame count")
        );

        let (mut document, assets) = adapt(&spec, &root).expect("adapt valid spec");
        document.scenes[1].start_frame += 1;
        assert!(
            validate_document(&document, &assets)
                .unwrap_err()
                .contains("boundary")
        );
        fs::remove_dir_all(root).expect("remove render fixture");
    }
}
