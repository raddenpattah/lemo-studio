use crate::production_specification::{
    self, CameraBehavior, ProductionSpecification, StoryboardScene, VideoFormat,
};
use crate::smart_timeline::{TimelinePhoto, TimelineRequest};
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use std::time::{SystemTime, UNIX_EPOCH};

pub const CURRENT_SCHEMA_VERSION: u16 = 1;
const MAX_SCENES: usize = 64;

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum CompositionMode {
    #[default]
    CenteredFit,
    CenteredCrop,
    OffCenter,
    SplitScreen,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum CapabilityStatus {
    #[default]
    Supported,
    PreservedOnly,
    Unsupported,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct RenderCapability {
    pub instruction: String,
    pub status: CapabilityStatus,
    pub reason: String,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct CreativeAssetSlot {
    pub id: String,
    pub role: String,
    pub asset_id: String,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct CreativeTreatmentScene {
    pub id: String,
    pub order: u16,
    pub title: String,
    pub intent: String,
    pub visual_action: String,
    pub start_frame: u32,
    pub end_frame: u32,
    pub duration_frames: u32,
    pub duration_seconds: f64,
    pub camera_direction: CameraBehavior,
    pub composition: CompositionMode,
    pub transition: String,
    pub on_screen_copy: String,
    pub narration_text: String,
    pub asset_slots: Vec<CreativeAssetSlot>,
    pub capabilities: Vec<RenderCapability>,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum TreatmentStatus {
    #[default]
    Draft,
    Approved,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct CreativeTreatment {
    pub schema_version: u16,
    pub project_id: i64,
    pub source_specification_updated_at_unix_ms: u64,
    pub updated_at_unix_ms: u64,
    pub status: TreatmentStatus,
    pub approved_specification_updated_at_unix_ms: Option<u64>,
    pub acknowledge_non_rendered_instructions: bool,
    pub concept: String,
    pub artistic_direction: String,
    pub project_objectives: Vec<String>,
    pub target_audience: String,
    pub fps: u16,
    pub scenes: Vec<CreativeTreatmentScene>,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct TreatmentApprovalResult {
    pub treatment: CreativeTreatment,
    pub specification: ProductionSpecification,
}

pub fn from_specification(
    specification: &ProductionSpecification,
) -> Result<CreativeTreatment, String> {
    production_specification::validate_specification(specification)?;
    let mut treatment = CreativeTreatment {
        schema_version: CURRENT_SCHEMA_VERSION,
        project_id: specification.project.project_id,
        source_specification_updated_at_unix_ms: specification.metadata.updated_at_unix_ms,
        updated_at_unix_ms: 0,
        status: TreatmentStatus::Draft,
        approved_specification_updated_at_unix_ms: None,
        acknowledge_non_rendered_instructions: false,
        concept: specification.user_prompt.clone(),
        artistic_direction: format!(
            "{} — {}",
            specification.visual_direction.style, specification.visual_direction.mood
        ),
        project_objectives: specification.production_objectives.clone(),
        target_audience: specification.target_audience.clone(),
        fps: specification.video_format.fps,
        scenes: specification
            .storyboard
            .iter()
            .map(|scene| CreativeTreatmentScene {
                id: scene.id.clone(),
                order: scene.order,
                title: scene.title.clone(),
                intent: scene.phase.clone(),
                visual_action: String::new(),
                start_frame: scene.start_frame,
                end_frame: scene.end_frame,
                duration_frames: scene.duration_frames,
                duration_seconds: scene.duration_seconds,
                camera_direction: specification.visual_direction.camera_behavior,
                composition: CompositionMode::CenteredFit,
                transition: scene.transition.clone(),
                on_screen_copy: scene.description.clone(),
                narration_text: String::new(),
                asset_slots: vec![CreativeAssetSlot {
                    id: "primary".to_string(),
                    role: "primary".to_string(),
                    asset_id: scene.image_id.clone(),
                }],
                capabilities: Vec::new(),
            })
            .collect(),
    };
    refresh_capabilities(&mut treatment);
    validate(&treatment)?;
    Ok(treatment)
}

pub fn validate(treatment: &CreativeTreatment) -> Result<(), String> {
    if treatment.schema_version != CURRENT_SCHEMA_VERSION {
        return Err(format!(
            "Unsupported Creative Treatment schema version {}; expected {}.",
            treatment.schema_version, CURRENT_SCHEMA_VERSION
        ));
    }
    if treatment.project_id <= 0 || treatment.source_specification_updated_at_unix_ms == 0 {
        return Err("Creative Treatment must reference a saved project specification.".to_string());
    }
    validate_text(&treatment.concept, "Creative concept", 4000)?;
    validate_text(&treatment.artistic_direction, "Artistic direction", 4000)?;
    validate_text(&treatment.target_audience, "Target audience", 1000)?;
    if treatment.project_objectives.len() > 32 {
        return Err("A Creative Treatment may contain at most 32 project objectives.".to_string());
    }
    for objective in &treatment.project_objectives {
        validate_text(objective, "Project objective", 1000)?;
    }
    if !(1..=120).contains(&treatment.fps) {
        return Err("Creative Treatment FPS must be between 1 and 120.".to_string());
    }
    if treatment.scenes.is_empty() || treatment.scenes.len() > MAX_SCENES {
        return Err("Creative Treatment requires between one and 64 scenes.".to_string());
    }

    let mut cursor = 0u32;
    let mut ids = Vec::with_capacity(treatment.scenes.len());
    let mut has_non_rendered_instructions = false;
    for (index, scene) in treatment.scenes.iter().enumerate() {
        validate_text(&scene.id, "Scene ID", 80)?;
        validate_text(&scene.title, "Scene title", 200)?;
        validate_text(&scene.intent, "Scene intent", 2000)?;
        validate_text(&scene.visual_action, "Visual action", 2000)?;
        validate_text(&scene.on_screen_copy, "On-screen copy", 2000)?;
        validate_text(&scene.narration_text, "Narration text", 4000)?;
        if scene.order != index as u16
            || scene.start_frame != cursor
            || scene.duration_frames == 0
            || scene.end_frame != scene.start_frame.saturating_add(scene.duration_frames)
            || !scene.duration_seconds.is_finite()
            || (scene.duration_seconds
                - f64::from(scene.duration_frames) / f64::from(treatment.fps))
                .abs()
                > 0.000_001
        {
            return Err(format!(
                "Creative Treatment scene {} has invalid order, position, or duration.",
                scene.id
            ));
        }
        cursor = scene.end_frame;
        if ids.iter().any(|id: &String| id == &scene.id) {
            return Err("Creative Treatment scene IDs must be unique.".to_string());
        }
        ids.push(scene.id.clone());

        if scene.asset_slots.is_empty() || scene.asset_slots.len() > 8 {
            return Err(format!(
                "Scene “{}” must contain between one and eight asset slots.",
                scene.title
            ));
        }
        let mut slot_ids = Vec::with_capacity(scene.asset_slots.len());
        let mut primary_count = 0usize;
        for slot in &scene.asset_slots {
            validate_text(&slot.id, "Asset slot ID", 80)?;
            validate_text(&slot.role, "Asset slot role", 80)?;
            validate_text(&slot.asset_id, "Asset reference ID", 80)?;
            if slot.role == "primary" {
                primary_count += 1;
            }
            if slot_ids.iter().any(|id: &String| id == &slot.id) {
                return Err(format!(
                    "Scene “{}” contains duplicate asset slot IDs.",
                    scene.title
                ));
            }
            slot_ids.push(slot.id.clone());
        }
        if primary_count != 1 {
            return Err(format!(
                "Scene “{}” must have exactly one primary asset slot.",
                scene.title
            ));
        }
        if scene.transition.trim().is_empty() {
            return Err(format!(
                "Scene “{}” must have a transition instruction.",
                scene.title
            ));
        }
        if scene.composition != CompositionMode::CenteredFit
            || !scene.narration_text.trim().is_empty()
            || !scene.visual_action.trim().is_empty()
            || scene.asset_slots.len() > 1
        {
            has_non_rendered_instructions = true;
        }
    }
    if cursor == 0 || cursor % u32::from(treatment.fps) != 0 || cursor / u32::from(treatment.fps) > 600
    {
        return Err(
            "Treatment duration must be a whole number of seconds and no longer than 600 seconds."
                .to_string(),
        );
    }
    if has_non_rendered_instructions && !treatment.acknowledge_non_rendered_instructions {
        return Err(
            "Acknowledge that preserved or unsupported treatment instructions will not be rendered."
                .to_string(),
        );
    }
    if treatment.status == TreatmentStatus::Approved
        && treatment.approved_specification_updated_at_unix_ms.is_none()
    {
        return Err("Approved Creative Treatment is missing its specification version.".to_string());
    }
    Ok(())
}

pub fn validate_for_specification(
    treatment: &CreativeTreatment,
    specification: &ProductionSpecification,
) -> Result<(), String> {
    validate(treatment)?;
    if treatment.project_id != specification.project.project_id {
        return Err("Creative Treatment belongs to a different project.".to_string());
    }
    if treatment.source_specification_updated_at_unix_ms
        != specification.metadata.updated_at_unix_ms
    {
        return Err(
            "Creative Treatment was created from an older specification. Refresh it before saving or approving."
                .to_string(),
        );
    }
    if treatment.fps != specification.video_format.fps {
        return Err("Creative Treatment FPS does not match the saved specification.".to_string());
    }
    for scene in &treatment.scenes {
        for slot in &scene.asset_slots {
            if !specification
                .product_images
                .iter()
                .any(|image| image.id == slot.asset_id)
            {
                return Err(format!(
                    "Asset “{}” in scene “{}” is not a managed image in this project.",
                    slot.asset_id, scene.title
                ));
            }
        }
    }
    Ok(())
}

pub fn refresh_capabilities(treatment: &mut CreativeTreatment) {
    let camera_is_global = treatment
        .scenes
        .first()
        .is_none_or(|first| {
            treatment
                .scenes
                .iter()
                .all(|scene| scene.camera_direction == first.camera_direction)
        });
    let last_index = treatment.scenes.len().saturating_sub(1);
    for (index, scene) in treatment.scenes.iter_mut().enumerate() {
        let transition_supported = matches!(
            scene.transition.as_str(),
            "cut" | "fade" | "slide-left" | "slide-right"
        ) || (scene.transition == "fade-out" && index == last_index);
        let mut capabilities = vec![
            RenderCapability {
                instruction: "scene-intent".to_string(),
                status: CapabilityStatus::PreservedOnly,
                reason: "Intent is retained for review; Phase 6F renders the approved scene fields, not narrative intent."
                    .to_string(),
            },
            RenderCapability {
                instruction: "visual-action".to_string(),
                status: CapabilityStatus::PreservedOnly,
                reason: "Visual action notes are retained for review and are not animated by the current renderer."
                    .to_string(),
            },
            RenderCapability {
                instruction: "camera-direction".to_string(),
                status: if camera_is_global {
                    CapabilityStatus::Supported
                } else {
                    CapabilityStatus::PreservedOnly
                },
                reason: if camera_is_global {
                    "The same camera behavior can be applied as the renderer's global camera setting."
                        .to_string()
                } else {
                    "Phase 6F has one global camera behavior; mixed per-scene directions remain notes."
                        .to_string()
                },
            },
            RenderCapability {
                instruction: "composition".to_string(),
                status: if scene.composition == CompositionMode::CenteredFit {
                    CapabilityStatus::Supported
                } else {
                    CapabilityStatus::Unsupported
                },
                reason: if scene.composition == CompositionMode::CenteredFit {
                    "Centered contain is the current renderer's image placement.".to_string()
                } else {
                    "The current renderer supports centered contain only.".to_string()
                },
            },
            RenderCapability {
                instruction: "transition".to_string(),
                status: if transition_supported {
                    CapabilityStatus::Supported
                } else {
                    CapabilityStatus::Unsupported
                },
                reason: if transition_supported {
                    "The requested transition is supported by Phase 6F.".to_string()
                } else {
                    "Dissolve and non-final fade-out are not supported by the current scene renderer."
                        .to_string()
                },
            },
            RenderCapability {
                instruction: "on-screen-copy".to_string(),
                status: CapabilityStatus::Supported,
                reason: "On-screen copy maps to the rendered scene description.".to_string(),
            },
        ];
        if !scene.narration_text.trim().is_empty() {
            capabilities.push(RenderCapability {
                instruction: "narration".to_string(),
                status: CapabilityStatus::PreservedOnly,
                reason: "Narration text is retained in the specification; Phase 6F creates video-only output."
                    .to_string(),
            });
        }
        if scene.asset_slots.len() > 1 {
            capabilities.push(RenderCapability {
                instruction: "additional-assets".to_string(),
                status: CapabilityStatus::PreservedOnly,
                reason: "Phase 6F uses one primary image per scene; additional asset slots are not composited."
                    .to_string(),
            });
        }
        scene.capabilities = capabilities;
    }
}

pub fn convert_to_specification(
    treatment: &CreativeTreatment,
    specification: &ProductionSpecification,
) -> Result<ProductionSpecification, String> {
    validate_for_specification(treatment, specification)?;
    if !treatment.acknowledge_non_rendered_instructions {
        return Err(
            "Acknowledge that preserved or unsupported treatment instructions will not be rendered."
                .to_string(),
        );
    }

    for composition in &specification.compositions {
        let detail_id = format!("scene-detail-{}", composition.image_id);
        if !treatment.scenes.iter().any(|scene| {
            scene.id == detail_id
                && scene
                    .asset_slots
                    .iter()
                    .any(|slot| slot.role == "primary" && slot.asset_id == composition.image_id)
        }) {
            return Err(format!(
                "Keep scene “{detail_id}” in the treatment to preserve its existing callouts, or remove those callouts in the Production Specification first."
            ));
        }
    }

    let total_frames = treatment
        .scenes
        .last()
        .map(|scene| scene.end_frame)
        .ok_or_else(|| "Creative Treatment has no scenes.".to_string())?;
    let fps = treatment.fps;
    let total_seconds = total_frames / u32::from(fps);
    let total_duration_seconds = u16::try_from(total_seconds)
        .map_err(|_| "Creative Treatment duration is outside the supported range.".to_string())?;
    let photos = treatment
        .scenes
        .iter()
        .map(|scene| {
            let callout_count = specification
                .compositions
                .iter()
                .find(|composition| {
                    scene.id == format!("scene-detail-{}", composition.image_id)
                })
                .map_or(0, |composition| composition.callouts.len());
            Ok(TimelinePhoto {
                id: scene.id.clone(),
                order: scene.order,
                visual_element_count: u16::try_from(1 + callout_count.saturating_mul(2))
                    .map_err(|_| "A scene contains too many render elements.".to_string())?,
                complexity: "medium".to_string(),
            })
        })
        .collect::<Result<Vec<_>, String>>()?;
    let manual_scene_frames = treatment
        .scenes
        .iter()
        .map(|scene| Some(scene.duration_frames))
        .collect::<Vec<_>>();
    let timeline = crate::smart_timeline::sequence(&TimelineRequest {
        duration_seconds: f64::from(total_seconds),
        fps,
        photos,
        manual_scene_frames: manual_scene_frames.clone(),
    })?;
    if timeline.total_frames != total_frames {
        return Err("Creative Treatment timeline does not match its saved frame ranges.".to_string());
    }

    let all_camera_directions_match = treatment
        .scenes
        .first()
        .is_some_and(|first| {
            treatment
                .scenes
                .iter()
                .all(|scene| scene.camera_direction == first.camera_direction)
        });
    let mut updated = specification.clone();
    updated.video_format = VideoFormat {
        total_duration_seconds,
        total_frames,
        ..specification.video_format.clone()
    };
    if all_camera_directions_match {
        updated.visual_direction.camera_behavior = treatment.scenes[0].camera_direction;
    }
    updated.storyboard = treatment
        .scenes
        .iter()
        .enumerate()
        .zip(&timeline.scenes)
        .map(|((index, scene), timing)| {
            let primary = scene
                .asset_slots
                .iter()
                .find(|slot| slot.role == "primary")
                .ok_or_else(|| format!("Scene “{}” has no primary asset.", scene.title))?;
            let transition = if matches!(
                scene.transition.as_str(),
                "cut" | "fade" | "slide-left" | "slide-right"
            ) || (scene.transition == "fade-out" && index + 1 == treatment.scenes.len())
            {
                scene.transition.clone()
            } else {
                "cut".to_string()
            };
            Ok(StoryboardScene {
                id: scene.id.clone(),
                order: scene.order,
                phase: if index == 0 {
                    "opening".to_string()
                } else if index + 1 == treatment.scenes.len() {
                    "closing".to_string()
                } else {
                    "detail".to_string()
                },
                image_id: primary.asset_id.clone(),
                title: scene.title.clone(),
                description: scene.on_screen_copy.clone(),
                description_origin: "user-edited".to_string(),
                camera_behavior: Some(scene.camera_direction),
                transition,
                start_frame: timing.start_frame,
                end_frame: timing.end_frame,
                duration_frames: timing.duration_frames,
                duration_seconds: timing.duration_seconds,
            })
        })
        .collect::<Result<Vec<_>, String>>()?;
    updated.timeline = timeline;
    updated.manual_scene_frames = manual_scene_frames;
    for composition in &mut updated.compositions {
        production_specification::update_callout_timings(composition, &updated.timeline);
    }
    updated.production_objectives = treatment.project_objectives.clone();
    updated.target_audience = treatment.target_audience.clone();
    updated.metadata.generation_source = "creative-treatment-manual".to_string();
    updated.metadata.provider_id = None;
    updated.metadata.fallback_reason = None;
    updated.generated_suggestions.retain(|suggestion| {
        !suggestion.starts_with("Creative Treatment:")
    });
    updated.generated_suggestions.push(format!(
        "Creative Treatment: {}",
        treatment.concept.trim()
    ));
    updated.generated_suggestions.push(format!(
        "Creative Treatment: artistic direction retained for review: {}",
        treatment.artistic_direction.trim()
    ));
    for (index, scene) in treatment.scenes.iter().enumerate() {
        updated.generated_suggestions.push(format!(
            "Creative Treatment: scene {} intent retained for review, not rendered: {}",
            index + 1,
            scene.intent.trim()
        ));
        if !scene.visual_action.trim().is_empty() {
            updated.generated_suggestions.push(format!(
                "Creative Treatment: scene {} visual action retained for review, not rendered: {}",
                index + 1,
                scene.visual_action.trim()
            ));
        }
        if scene.composition != CompositionMode::CenteredFit {
            updated.generated_suggestions.push(format!(
                "Creative Treatment: scene {} composition “{:?}” is unsupported and was not applied.",
                index + 1,
                scene.composition
            ));
        }
        if !matches!(
            scene.transition.as_str(),
            "cut" | "fade" | "slide-left" | "slide-right"
        ) && !(scene.transition == "fade-out" && index + 1 == treatment.scenes.len())
        {
            updated.generated_suggestions.push(format!(
                "Creative Treatment: scene {} transition “{}” is unsupported and was not applied.",
                index + 1,
                scene.transition
            ));
        }
        if scene.asset_slots.len() > 1 {
            updated.generated_suggestions.push(format!(
                "Creative Treatment: scene {} has additional asset slots that Phase 6F does not composite.",
                index + 1
            ));
        }
    }
    if !all_camera_directions_match {
        updated.generated_suggestions.push(
            "Creative Treatment: mixed per-scene camera directions are preserved for rendering; the existing global camera direction remains the legacy fallback."
                .to_string(),
        );
    }
    let narration = treatment
        .scenes
        .iter()
        .filter(|scene| !scene.narration_text.trim().is_empty())
        .map(|scene| format!("{}: {}", scene.title.trim(), scene.narration_text.trim()))
        .collect::<Vec<_>>();
    if !narration.is_empty() {
        const MARKER: &str = "\n[Creative Treatment narration]\n";
        let existing = updated
            .audio
            .narration_instruction
            .split(MARKER)
            .next()
            .unwrap_or_default()
            .trim_end();
        updated.audio.narration_instruction = format!(
            "{existing}{MARKER}{}\nNarration text is preserved only; Phase 6F does not render audio.",
            narration.join("\n")
        );
    }
    production_specification::validate_specification(&updated)?;
    Ok(updated)
}

pub fn save_in(
    connection: &Connection,
    project_id: i64,
    treatment: &CreativeTreatment,
    specification: &ProductionSpecification,
) -> Result<CreativeTreatment, String> {
    validate_for_specification(treatment, specification)?;
    let mut saved = treatment.clone();
    saved.status = TreatmentStatus::Draft;
    saved.approved_specification_updated_at_unix_ms = None;
    saved.updated_at_unix_ms = now_unix_ms();
    refresh_capabilities(&mut saved);
    validate(&saved)?;
    let data_json = serde_json::to_string(&saved).map_err(|error| error.to_string())?;
    connection
        .execute(
            "INSERT INTO creative_treatments (project_id, schema_version, data_json)
             VALUES (?1, ?2, ?3)
             ON CONFLICT(project_id) DO UPDATE SET
                 schema_version = excluded.schema_version,
                 data_json = excluded.data_json,
                 updated_at = strftime('%Y-%m-%d %H:%M:%S', 'now')",
            params![project_id, i64::from(saved.schema_version), data_json],
        )
        .map_err(|error| format!("Could not save Creative Treatment: {error}"))?;
    Ok(saved)
}

pub fn get_in(
    connection: &Connection,
    project_id: i64,
) -> Result<Option<CreativeTreatment>, String> {
    let stored = connection
        .query_row(
            "SELECT schema_version, data_json FROM creative_treatments WHERE project_id = ?1",
            [project_id],
            |row| Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?)),
        )
        .optional()
        .map_err(|error| format!("Could not read Creative Treatment: {error}"))?;
    stored
        .map(|(stored_version, value)| {
            let mut treatment: CreativeTreatment =
                serde_json::from_str(&value).map_err(|error| {
                    format!("Stored Creative Treatment is invalid: {error}")
                })?;
            if stored_version != i64::from(treatment.schema_version) {
                return Err(
                    "Stored Creative Treatment schema versions do not match.".to_string(),
                );
            }
            refresh_capabilities(&mut treatment);
            validate(&treatment)?;
            Ok(treatment)
        })
        .transpose()
}

pub fn approve_in(
    connection: &Connection,
    treatment: &CreativeTreatment,
    approved_specification_updated_at_unix_ms: u64,
) -> Result<CreativeTreatment, String> {
    let mut approved = treatment.clone();
    approved.status = TreatmentStatus::Approved;
    approved.source_specification_updated_at_unix_ms =
        approved_specification_updated_at_unix_ms;
    approved.approved_specification_updated_at_unix_ms =
        Some(approved_specification_updated_at_unix_ms);
    approved.updated_at_unix_ms = now_unix_ms();
    refresh_capabilities(&mut approved);
    validate(&approved)?;
    let data_json = serde_json::to_string(&approved).map_err(|error| error.to_string())?;
    connection
        .execute(
            "UPDATE creative_treatments SET schema_version = ?2, data_json = ?3,
                 updated_at = strftime('%Y-%m-%d %H:%M:%S', 'now')
             WHERE project_id = ?1",
            params![
                approved.project_id,
                i64::from(approved.schema_version),
                data_json
            ],
        )
        .map_err(|error| format!("Could not approve Creative Treatment: {error}"))?;
    Ok(approved)
}

pub fn invalidate_approval_in(connection: &Connection, project_id: i64) -> Result<(), String> {
    let Some(mut treatment) = get_in(connection, project_id)? else {
        return Ok(());
    };
    treatment.status = TreatmentStatus::Draft;
    treatment.approved_specification_updated_at_unix_ms = None;
    treatment.updated_at_unix_ms = now_unix_ms();
    let data_json = serde_json::to_string(&treatment).map_err(|error| error.to_string())?;
    connection
        .execute(
            "UPDATE creative_treatments SET data_json = ?2,
                 updated_at = strftime('%Y-%m-%d %H:%M:%S', 'now')
             WHERE project_id = ?1",
            params![project_id, data_json],
        )
        .map_err(|error| format!("Could not mark Creative Treatment as a draft: {error}"))?;
    Ok(())
}

fn validate_text(value: &str, label: &str, max_chars: usize) -> Result<(), String> {
    if value.chars().count() > max_chars {
        return Err(format!("{label} exceeds {max_chars} characters."));
    }
    Ok(())
}

fn now_unix_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis()
        .min(u128::from(u64::MAX)) as u64
}

#[cfg(test)]
mod tests {
    use super::{
        CapabilityStatus, CompositionMode, CreativeAssetSlot, CreativeTreatmentScene,
        TreatmentStatus, convert_to_specification, from_specification, get_in, refresh_capabilities,
        save_in,
    };
    use crate::production_specification::{
        AudioDirection, GenerateSpecificationRequest, ProductImageReference, ProductInformation,
        VerifiedSpecification, VideoFormat, VisualDirection, generate_local,
    };
    use rusqlite::Connection;

    fn specification() -> crate::production_specification::ProductionSpecification {
        generate_local(&GenerateSpecificationRequest {
            project_id: 7,
            project_name: "Existing Affiliate project".to_string(),
            product: ProductInformation {
                name: "Sample product".to_string(),
                category: "Affiliate".to_string(),
                description: "User-supplied product description.".to_string(),
                verified_specifications: vec![VerifiedSpecification {
                    name: "Feature".to_string(),
                    value: "User-supplied feature".to_string(),
                    source: "User-provided".to_string(),
                }],
            },
            user_prompt: "Introduce the supplied product.".to_string(),
            production_objectives: vec!["Preserve the saved storyboard.".to_string()],
            target_audience: "Existing audience".to_string(),
            video_format: VideoFormat {
                aspect_ratio: "9:16".to_string(),
                width: 720,
                height: 1280,
                fps: 24,
                total_duration_seconds: 15,
                total_frames: 360,
            },
            visual_direction: Some(VisualDirection::default()),
            product_images: vec![ProductImageReference {
                id: "photo-1".to_string(),
                file_name: "product.png".to_string(),
                content_type: "image/png".to_string(),
                width: 640,
                height: 640,
            }],
            compositions: Vec::new(),
            audio: AudioDirection {
                narration_instruction: "No narration supplied.".to_string(),
                language: "English".to_string(),
                music_mood: "None".to_string(),
            },
        })
        .expect("generate local fixture specification")
    }

    fn reflow(treatment: &mut super::CreativeTreatment) {
        let mut cursor = 0;
        for (index, scene) in treatment.scenes.iter_mut().enumerate() {
            scene.order = index as u16;
            scene.start_frame = cursor;
            scene.end_frame = cursor + scene.duration_frames;
            scene.duration_seconds =
                f64::from(scene.duration_frames) / f64::from(treatment.fps);
            cursor = scene.end_frame;
        }
        refresh_capabilities(treatment);
    }

    #[test]
    fn creates_manual_treatment_with_stable_scene_ids_and_managed_assets() {
        let specification = specification();
        let treatment = from_specification(&specification).expect("create treatment");

        assert_eq!(treatment.status, TreatmentStatus::Draft);
        assert_eq!(treatment.scenes.len(), specification.storyboard.len());
        for (scene, original) in treatment.scenes.iter().zip(&specification.storyboard) {
            assert_eq!(scene.id, original.id);
            assert_eq!(scene.start_frame, original.start_frame);
            assert_eq!(scene.duration_frames, original.duration_frames);
            assert_eq!(scene.asset_slots[0].asset_id, original.image_id);
        }
    }

    #[test]
    fn saves_and_reopens_versioned_treatment_without_losing_scene_mapping() {
        let connection = Connection::open_in_memory().expect("open database");
        connection
            .execute_batch(
                "CREATE TABLE creative_treatments (
                    project_id INTEGER PRIMARY KEY,
                    schema_version INTEGER NOT NULL,
                    data_json TEXT NOT NULL,
                    updated_at TEXT NOT NULL DEFAULT ''
                );",
            )
            .expect("create treatment table");
        let specification = specification();
        let mut treatment = from_specification(&specification).expect("create treatment");
        let original_ids = treatment
            .scenes
            .iter()
            .map(|scene| scene.id.clone())
            .collect::<Vec<_>>();
        let saved = save_in(&connection, 7, &treatment, &specification).expect("save treatment");
        assert_eq!(saved.status, TreatmentStatus::Draft);
        treatment.scenes.reverse();
        reflow(&mut treatment);
        let saved = save_in(&connection, 7, &treatment, &specification).expect("save reordered");
        let reopened = get_in(&connection, 7)
            .expect("read treatment")
            .expect("saved treatment");
        assert_eq!(
            reopened.scenes.iter().map(|scene| scene.id.clone()).collect::<Vec<_>>(),
            original_ids.into_iter().rev().collect::<Vec<_>>()
        );
        assert_eq!(reopened.scenes, saved.scenes);
    }

    #[test]
    fn converts_supported_scene_instructions_and_preserves_unsupported_notes() {
        let connection = Connection::open_in_memory().expect("open database");
        connection
            .execute_batch(
                "CREATE TABLE production_specifications (
                    project_id INTEGER PRIMARY KEY,
                    schema_version INTEGER NOT NULL,
                    data_json TEXT NOT NULL,
                    updated_at TEXT NOT NULL DEFAULT ''
                );",
            )
            .expect("create specification table");

        let specification = crate::production_specification::save_in(
            &connection,
            7,
            &specification(),
        )
        .expect("save specification");

        let mut treatment = from_specification(&specification).expect("create treatment");
        treatment.acknowledge_non_rendered_instructions = true;
        treatment.scenes[0].camera_direction = crate::production_specification::CameraBehavior::SlowPush;
        treatment.scenes[1].camera_direction = crate::production_specification::CameraBehavior::PanLeft;
        treatment.scenes[0].composition = CompositionMode::CenteredCrop;
        treatment.scenes[0].visual_action = "Move the product into frame.".to_string();
        treatment.scenes[0].narration_text = "User-authored narration.".to_string();
        treatment.scenes[0].capabilities = Vec::new();
        refresh_capabilities(&mut treatment);
        let converted =
            convert_to_specification(&treatment, &specification).expect("convert treatment");

        assert_eq!(converted.storyboard[0].id, treatment.scenes[0].id);
        assert_eq!(converted.storyboard[0].description, treatment.scenes[0].on_screen_copy);
        assert_eq!(
            converted.storyboard[0].camera_behavior,
            Some(treatment.scenes[0].camera_direction)
        );
        assert_eq!(
            converted.storyboard[1].camera_behavior,
            Some(treatment.scenes[1].camera_direction)
        );
        assert_eq!(
            converted.visual_direction.camera_behavior,
            specification.visual_direction.camera_behavior
        );
        assert!(converted.generated_suggestions.iter().any(|note| {
            note.contains("composition") && note.contains("unsupported")
        }));
        assert!(converted
            .audio
            .narration_instruction
            .contains("User-authored narration."));
        assert_eq!(
            treatment.scenes[0]
                .capabilities
                .iter()
                .find(|item| item.instruction == "composition")
                .map(|item| item.status),
            Some(CapabilityStatus::Unsupported)
        );
    }

    #[test]
    fn refuses_unknown_asset_references_and_invalid_scene_timing() {
        let specification = specification();
        let mut treatment = from_specification(&specification).expect("create treatment");
        treatment.acknowledge_non_rendered_instructions = true;
        treatment.scenes[0].asset_slots[0].asset_id = "another-project-image".to_string();
        assert!(convert_to_specification(&treatment, &specification)
            .unwrap_err()
            .contains("not a managed image"));

        treatment.scenes[0].asset_slots[0].asset_id = "photo-1".to_string();
        treatment.scenes[0].start_frame += 1;
        assert!(convert_to_specification(&treatment, &specification)
            .unwrap_err()
            .contains("position"));
    }

    #[test]
    fn mixed_camera_and_unsupported_composition_are_labeled_for_review() {
        let specification = specification();
        let mut treatment = from_specification(&specification).expect("create treatment");
        treatment.scenes[0].composition = CompositionMode::OffCenter;
        treatment.scenes[0].asset_slots.push(CreativeAssetSlot {
            id: "overlay".to_string(),
            role: "overlay".to_string(),
            asset_id: "photo-1".to_string(),
        });
        treatment.scenes[1].camera_direction = crate::production_specification::CameraBehavior::PanRight;
        refresh_capabilities(&mut treatment);

        assert_eq!(
            treatment.scenes[0]
                .capabilities
                .iter()
                .find(|item| item.instruction == "camera-direction")
                .map(|item| item.status),
            Some(CapabilityStatus::PreservedOnly)
        );
        assert_eq!(
            treatment.scenes[0]
                .capabilities
                .iter()
                .find(|item| item.instruction == "additional-assets")
                .map(|item| item.status),
            Some(CapabilityStatus::PreservedOnly)
        );
    }
}
