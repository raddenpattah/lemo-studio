use crate::smart_composition::{
    CalloutPlacement, CompositionResult, LayoutCandidate, NormalizedRect, Point,
};
use crate::smart_timeline::{SmartTimeline, TimelinePhoto, TimelineRequest};
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use std::time::{SystemTime, UNIX_EPOCH};

pub const CURRENT_SCHEMA_VERSION: u16 = 1;
const MAX_IMAGES: usize = 62;

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ProductionSpecification {
    pub schema_version: u16,
    pub id: String,
    pub project: ProjectIdentity,
    pub metadata: SpecificationMetadata,
    pub product: ProductInformation,
    pub user_prompt: String,
    pub production_objectives: Vec<String>,
    pub target_audience: String,
    pub video_format: VideoFormat,
    pub visual_direction: VisualDirection,
    pub product_images: Vec<ProductImageReference>,
    pub compositions: Vec<ImageComposition>,
    pub storyboard: Vec<StoryboardScene>,
    pub timeline: SmartTimeline,
    pub manual_scene_frames: Vec<Option<u32>>,
    pub audio: AudioDirection,
    pub render_settings: RenderSettings,
    pub quality_control: Vec<String>,
    pub generated_suggestions: Vec<String>,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ProjectIdentity {
    pub project_id: i64,
    pub project_name: String,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SpecificationMetadata {
    pub created_at_unix_ms: u64,
    pub updated_at_unix_ms: u64,
    pub generation_source: String,
    pub provider_id: Option<String>,
    pub fallback_reason: Option<String>,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ProductInformation {
    pub name: String,
    pub category: String,
    pub description: String,
    pub verified_specifications: Vec<VerifiedSpecification>,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct VerifiedSpecification {
    pub name: String,
    pub value: String,
    pub source: String,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct VideoFormat {
    pub aspect_ratio: String,
    pub width: u32,
    pub height: u32,
    pub fps: u16,
    pub total_duration_seconds: u16,
    pub total_frames: u32,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct VisualDirection {
    pub style: String,
    pub palette: Vec<String>,
    pub typography: String,
    pub mood: String,
    #[serde(default)]
    pub palette_details: PaletteDetails,
    #[serde(default)]
    pub camera_behavior: CameraBehavior,
    #[serde(default)]
    pub transition_style: SceneTransitionStyle,
    #[serde(default)]
    pub animation_preset: AnimationPreset,
    #[serde(default)]
    pub typography_details: TypographyDetails,
    #[serde(default)]
    pub lighting_mood: LightingMood,
    #[serde(default)]
    pub contrast: ContrastLevel,
}

impl Default for VisualDirection {
    fn default() -> Self {
        Self {
            style: "Clean technical".to_string(),
            palette: vec![
                "#101820".to_string(),
                "#F2AA4C".to_string(),
                "#8AA0B8".to_string(),
            ],
            typography: "Sans-serif".to_string(),
            mood: "Confident".to_string(),
            palette_details: PaletteDetails::default(),
            camera_behavior: CameraBehavior::default(),
            transition_style: SceneTransitionStyle::default(),
            animation_preset: AnimationPreset::default(),
            typography_details: TypographyDetails::default(),
            lighting_mood: LightingMood::default(),
            contrast: ContrastLevel::default(),
        }
    }
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct PaletteDetails {
    pub primary: String,
    pub secondary: String,
    pub accent: String,
}

impl Default for PaletteDetails {
    fn default() -> Self {
        Self {
            primary: "#101820".to_string(),
            secondary: "#F2AA4C".to_string(),
            accent: "#8AA0B8".to_string(),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum CameraBehavior {
    #[default]
    Static,
    SlowPush,
    PanLeft,
    PanRight,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum SceneTransitionStyle {
    #[default]
    Cut,
    Fade,
    SlideLeft,
    SlideRight,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum AnimationPreset {
    PrecisionLine,
    ScannerPulse,
    EnergyDraw,
    #[default]
    DataPanel,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum TypographyWeight {
    #[default]
    Regular,
    Medium,
    Semibold,
    Bold,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum TextCasing {
    #[default]
    Sentence,
    Title,
    Uppercase,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct TypographyDetails {
    pub font_family: String,
    pub weight: TypographyWeight,
    pub casing: TextCasing,
}

impl Default for TypographyDetails {
    fn default() -> Self {
        Self {
            font_family: "Arial".to_string(),
            weight: TypographyWeight::Medium,
            casing: TextCasing::Title,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum LightingMood {
    #[default]
    NeutralStudio,
    CoolIndustrial,
    WarmEditorial,
    Dramatic,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum ContrastLevel {
    Low,
    #[default]
    Medium,
    High,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ProductImageReference {
    pub id: String,
    pub file_name: String,
    pub content_type: String,
    pub width: u32,
    pub height: u32,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct CompositionSelection {
    pub image_id: String,
    pub analysis: CompositionResult,
    pub selected_candidate_id: String,
    pub selected_text_position: NormalizedRect,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ImageComposition {
    pub image_id: String,
    pub analysis: CompositionResult,
    pub selected_candidate_id: String,
    pub selected_text_position: NormalizedRect,
    pub callouts: Vec<ProductionCallout>,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ProductionCallout {
    pub id: String,
    pub image_id: String,
    pub text: String,
    pub anchor: Point,
    pub line_end: Point,
    pub path: Vec<Point>,
    pub label: NormalizedRect,
    pub animation: CalloutAnimation,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct CalloutAnimation {
    pub style: String,
    pub start_frame: u32,
    pub end_frame: u32,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct StoryboardScene {
    pub id: String,
    pub order: u16,
    pub phase: String,
    pub image_id: String,
    pub title: String,
    pub description: String,
    pub description_origin: String,
    #[serde(default)]
    pub camera_behavior: Option<CameraBehavior>,
    pub transition: String,
    pub start_frame: u32,
    pub end_frame: u32,
    pub duration_frames: u32,
    pub duration_seconds: f64,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AudioDirection {
    pub narration_instruction: String,
    pub language: String,
    pub music_mood: String,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct RenderSettings {
    pub container: String,
    pub video_codec: String,
    pub audio_codec: String,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct GenerateSpecificationRequest {
    pub project_id: i64,
    pub project_name: String,
    pub product: ProductInformation,
    pub user_prompt: String,
    pub production_objectives: Vec<String>,
    pub target_audience: String,
    pub video_format: VideoFormat,
    #[serde(default)]
    pub visual_direction: Option<VisualDirection>,
    pub product_images: Vec<ProductImageReference>,
    pub compositions: Vec<CompositionSelection>,
    pub audio: AudioDirection,
}

pub fn direct_visual_direction(category: &str, prompt: &str) -> VisualDirection {
    let brief = format!("{} {}", category.to_lowercase(), prompt.to_lowercase());
    let industrial = [
        "industrial",
        "power tool",
        "workshop",
        "construction",
        "manufacturing",
        "hardware",
    ];
    let premium = ["luxury", "premium", "elegant"];
    let editorial = ["fashion", "apparel", "clothing", "beauty", "cosmetic"];
    let technology = [
        "technology",
        "electronics",
        "processor",
        "cpu",
        "computer",
        "tech",
    ];

    let (
        style,
        colors,
        typography,
        font_family,
        weight,
        casing,
        mood,
        camera_behavior,
        transition_style,
        animation_preset,
        lighting_mood,
        contrast,
    ) = if industrial.iter().any(|keyword| brief.contains(keyword)) {
        (
            "Industrial precision",
            ["#142B3B", "#D5E4E8", "#FF9D3D"],
            "Bold condensed sans-serif",
            "Arial",
            TypographyWeight::Bold,
            TextCasing::Uppercase,
            "Confident, engineered",
            CameraBehavior::SlowPush,
            SceneTransitionStyle::SlideLeft,
            AnimationPreset::ScannerPulse,
            LightingMood::CoolIndustrial,
            ContrastLevel::High,
        )
    } else if premium.iter().any(|keyword| brief.contains(keyword)) {
        (
            "Premium editorial",
            ["#F1E8DD", "#332923", "#B66B4E"],
            "Refined serif",
            "Georgia",
            TypographyWeight::Regular,
            TextCasing::Title,
            "Warm, restrained",
            CameraBehavior::PanLeft,
            SceneTransitionStyle::Fade,
            AnimationPreset::EnergyDraw,
            LightingMood::WarmEditorial,
            ContrastLevel::Medium,
        )
    } else if editorial.iter().any(|keyword| brief.contains(keyword)) {
        (
            "Editorial modern",
            ["#F4EDE4", "#332923", "#C36F4A"],
            "Editorial serif",
            "Georgia",
            TypographyWeight::Medium,
            TextCasing::Title,
            "Warm, tactile",
            CameraBehavior::PanRight,
            SceneTransitionStyle::Fade,
            AnimationPreset::EnergyDraw,
            LightingMood::WarmEditorial,
            ContrastLevel::Medium,
        )
    } else if technology.iter().any(|keyword| brief.contains(keyword)) {
        (
            "Precision technology",
            ["#0E1B2A", "#CBD7E3", "#39B8C6"],
            "Geometric sans-serif",
            "Arial",
            TypographyWeight::Semibold,
            TextCasing::Title,
            "Clear, technical",
            CameraBehavior::SlowPush,
            SceneTransitionStyle::Cut,
            AnimationPreset::PrecisionLine,
            LightingMood::NeutralStudio,
            ContrastLevel::High,
        )
    } else {
        (
            "Clean technical",
            ["#101820", "#F2AA4C", "#8AA0B8"],
            "Sans-serif",
            "Arial",
            TypographyWeight::Medium,
            TextCasing::Title,
            "Confident",
            CameraBehavior::Static,
            SceneTransitionStyle::Cut,
            AnimationPreset::DataPanel,
            LightingMood::NeutralStudio,
            ContrastLevel::Medium,
        )
    };
    let palette_details = PaletteDetails {
        primary: colors[0].to_string(),
        secondary: colors[1].to_string(),
        accent: colors[2].to_string(),
    };

    VisualDirection {
        style: style.to_string(),
        palette: colors.map(str::to_string).to_vec(),
        typography: typography.to_string(),
        mood: mood.to_string(),
        palette_details,
        camera_behavior,
        transition_style,
        animation_preset,
        typography_details: TypographyDetails {
            font_family: font_family.to_string(),
            weight,
            casing,
        },
        lighting_mood,
        contrast,
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ProviderFailureCode {
    Authentication,
    QuotaExceeded,
    RateLimited,
    Timeout,
    Unavailable,
    InvalidOutput,
}

impl ProviderFailureCode {
    fn label(self) -> &'static str {
        match self {
            Self::Authentication => "authentication",
            Self::QuotaExceeded => "quota exceeded",
            Self::RateLimited => "rate limited",
            Self::Timeout => "timeout",
            Self::Unavailable => "temporarily unavailable",
            Self::InvalidOutput => "invalid output",
        }
    }
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ProviderFailure {
    pub code: ProviderFailureCode,
    pub retryable: bool,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct StructuredSpecificationRequest {
    pub schema_version: u16,
    pub brief: GenerateSpecificationRequest,
}

pub trait StructuredSpecificationProvider {
    fn provider_id(&self) -> &str;
    fn generate_json(
        &self,
        request: &StructuredSpecificationRequest,
    ) -> Result<String, ProviderFailure>;
}

pub fn generate_local(
    request: &GenerateSpecificationRequest,
) -> Result<ProductionSpecification, String> {
    validate_generation_request(request)?;
    let plan = storyboard_plan(request);
    let timeline_photos = plan
        .iter()
        .enumerate()
        .map(|(order, (scene_id, image_id, _, _, _))| {
            let callouts = request
                .compositions
                .iter()
                .find(|composition| composition.image_id == *image_id)
                .map_or(0, |composition| {
                    selected_candidate(composition).map_or(0, |candidate| candidate.callouts.len())
                });
            let element_count = 1usize.saturating_add(callouts.saturating_mul(2));
            Ok(TimelinePhoto {
                id: scene_id.clone(),
                order: order as u16,
                visual_element_count: u16::try_from(element_count)
                    .map_err(|_| "Too many animated elements for a scene.".to_string())?,
                complexity: "medium".to_string(),
            })
        })
        .collect::<Result<Vec<_>, String>>()?;
    let timeline = crate::smart_timeline::sequence(&TimelineRequest {
        duration_seconds: f64::from(request.video_format.total_duration_seconds),
        fps: request.video_format.fps,
        photos: timeline_photos,
        manual_scene_frames: Vec::new(),
    })?;
    let manual_scene_frames = vec![None; timeline.scenes.len()];
    let storyboard = plan
        .iter()
        .zip(&timeline.scenes)
        .map(
            |((id, image_id, phase, title, description), timing)| StoryboardScene {
                id: id.clone(),
                order: timing.order,
                phase: phase.clone(),
                image_id: image_id.clone(),
                title: title.clone(),
                description: description.clone(),
                description_origin: "generated-suggestion".to_string(),
                camera_behavior: None,
                transition: if phase == "closing" {
                    "fade-out".to_string()
                } else {
                    "cut".to_string()
                },
                start_frame: timing.start_frame,
                end_frame: timing.end_frame,
                duration_frames: timing.duration_frames,
                duration_seconds: timing.duration_seconds,
            },
        )
        .collect();
    let compositions = request
        .compositions
        .iter()
        .map(|selection| make_image_composition(selection, &timeline))
        .collect::<Result<Vec<_>, _>>()?;
    let specification = ProductionSpecification {
        schema_version: CURRENT_SCHEMA_VERSION,
        id: format!("production-spec-{}", request.project_id),
        project: ProjectIdentity {
            project_id: request.project_id,
            project_name: request.project_name.trim().to_string(),
        },
        metadata: SpecificationMetadata {
            created_at_unix_ms: 0,
            updated_at_unix_ms: 0,
            generation_source: "local".to_string(),
            provider_id: None,
            fallback_reason: None,
        },
        product: request.product.clone(),
        user_prompt: request.user_prompt.trim().to_string(),
        production_objectives: request.production_objectives.clone(),
        target_audience: request.target_audience.trim().to_string(),
        video_format: request.video_format.clone(),
        visual_direction: request.visual_direction.clone().unwrap_or_else(|| {
            direct_visual_direction(&request.product.category, &request.user_prompt)
        }),
        product_images: request.product_images.clone(),
        compositions,
        storyboard,
        timeline,
        manual_scene_frames,
        audio: request.audio.clone(),
        render_settings: RenderSettings {
            container: "mp4".to_string(),
            video_codec: "h264".to_string(),
            audio_codec: "aac".to_string(),
        },
        quality_control: vec![
            "Scene frame ranges are contiguous and exactly match the requested duration."
                .to_string(),
            "All callout and text geometry stays within normalized canvas coordinates.".to_string(),
            "Product claims must come only from the user-provided verified specifications."
                .to_string(),
            "Review source image framing and safe margins before rendering.".to_string(),
        ],
        generated_suggestions: vec![
            "Opening, detail, and closing beats are structural suggestions, not product facts."
                .to_string(),
            "Callout labels use neutral editable placeholders until changed by the user."
                .to_string(),
            "No product specification or performance claim was generated.".to_string(),
        ],
    };
    validate_specification(&specification)?;
    Ok(specification)
}

pub fn generate_with_provider(
    provider: Option<&dyn StructuredSpecificationProvider>,
    request: &GenerateSpecificationRequest,
) -> Result<ProductionSpecification, String> {
    validate_generation_request(request)?;
    let Some(provider) = provider else {
        return generate_local(request);
    };
    let provider_request = StructuredSpecificationRequest {
        schema_version: CURRENT_SCHEMA_VERSION,
        brief: request.clone(),
    };
    let mut fallback_reason = None;
    for attempt in 0..=1 {
        match provider.generate_json(&provider_request) {
            Ok(json) => match serde_json::from_str::<ProductionSpecification>(&json) {
                Ok(mut specification) => {
                    if let Err(error) = validate_specification(&specification) {
                        fallback_reason =
                            Some(format!("Provider specification failed validation: {error}"));
                        break;
                    }
                    if let Some(mismatch) = user_brief_mismatch(&specification, request) {
                        fallback_reason =
                            Some(format!("Provider output did not preserve {mismatch}."));
                        break;
                    }
                    specification.metadata.generation_source = "provider".to_string();
                    specification.metadata.provider_id = Some(provider.provider_id().to_string());
                    specification.metadata.fallback_reason = None;
                    return Ok(specification);
                }
                Err(error) => {
                    fallback_reason = Some(format!(
                        "Provider returned invalid structured JSON: {error}"
                    ));
                    break;
                }
            },
            Err(error) => {
                let retry = attempt == 0
                    && error.retryable
                    && !matches!(
                        error.code,
                        ProviderFailureCode::QuotaExceeded | ProviderFailureCode::Authentication
                    );
                fallback_reason = Some(format!("Provider reported {}.", error.code.label()));
                if retry {
                    continue;
                }
                break;
            }
        }
    }
    let mut specification = generate_local(request)?;
    specification.metadata.fallback_reason = fallback_reason;
    Ok(specification)
}

pub fn validate_specification(spec: &ProductionSpecification) -> Result<(), String> {
    if spec.schema_version != CURRENT_SCHEMA_VERSION {
        return Err(format!(
            "Unsupported production specification schema version {}; expected {}.",
            spec.schema_version, CURRENT_SCHEMA_VERSION
        ));
    }
    validate_text(&spec.id, "Specification ID")?;
    if spec.project.project_id <= 0 {
        return Err("Production specification must reference an existing project.".to_string());
    }
    validate_text(&spec.project.project_name, "Project name")?;
    validate_product(&spec.product)?;
    validate_text(&spec.user_prompt, "Creative prompt")?;
    validate_text(&spec.target_audience, "Target audience")?;
    validate_video_format(&spec.video_format)?;
    validate_images(&spec.product_images)?;
    validate_compositions(
        &spec.compositions,
        &spec.product_images,
        &spec.video_format.aspect_ratio,
    )?;
    validate_timeline(&spec.timeline, &spec.video_format)?;
    if spec.storyboard.len() != spec.timeline.scenes.len() {
        return Err("Storyboard scenes must match the generated timeline.".to_string());
    }
    if spec.manual_scene_frames.len() != spec.storyboard.len()
        || spec
            .manual_scene_frames
            .iter()
            .flatten()
            .any(|frames| *frames == 0)
    {
        return Err(
            "Manual timing overrides must match the storyboard and be positive.".to_string(),
        );
    }
    let mut fixed_frames = 0u32;
    for (override_frames, scene) in spec.manual_scene_frames.iter().zip(&spec.storyboard) {
        if let Some(frames) = override_frames {
            if *frames != scene.duration_frames {
                return Err(
                    "Manual timing overrides must match their scene frame durations.".to_string(),
                );
            }
            fixed_frames = fixed_frames
                .checked_add(*frames)
                .ok_or_else(|| "Manual timeline durations overflow.".to_string())?;
        }
    }
    if fixed_frames > spec.video_format.total_frames
        || (spec.manual_scene_frames.iter().all(Option::is_some)
            && fixed_frames != spec.video_format.total_frames)
    {
        return Err(
            "Manual scene durations exceed or fail to fill the requested timeline.".to_string(),
        );
    }
    for (index, (scene, timing)) in spec
        .storyboard
        .iter()
        .zip(&spec.timeline.scenes)
        .enumerate()
    {
        if scene.id != timing.photo_id
            || scene.order != index as u16
            || scene.image_id.is_empty()
            || !spec
                .product_images
                .iter()
                .any(|image| image.id == scene.image_id)
            || scene.title.trim().is_empty()
            || scene.description.trim().is_empty()
            || !matches!(
                scene.description_origin.as_str(),
                "generated-suggestion" | "user-edited"
            )
            || scene.transition.trim().is_empty()
            || scene.start_frame != timing.start_frame
            || scene.end_frame != timing.end_frame
            || scene.duration_frames != timing.duration_frames
            || (scene.duration_seconds - timing.duration_seconds).abs() > 0.000_001
        {
            return Err(format!(
                "Storyboard scene {} does not match the timeline.",
                scene.id
            ));
        }
    }
    for composition in &spec.compositions {
        let detail_scene_id = format!("scene-detail-{}", composition.image_id);
        let timing = spec
            .timeline
            .scenes
            .iter()
            .find(|scene| scene.photo_id == detail_scene_id)
            .ok_or_else(|| "A composed image is missing its detail scene.".to_string())?;
        if composition.callouts.iter().any(|callout| {
            callout.animation.start_frame < timing.start_frame
                || callout.animation.end_frame > timing.end_frame
        }) {
            return Err(
                "Callout animation must fit inside its associated detail scene.".to_string(),
            );
        }
    }
    validate_text(&spec.audio.narration_instruction, "Narration instruction")?;
    validate_text(&spec.audio.language, "Audio language")?;
    validate_text(&spec.audio.music_mood, "Music direction")?;
    validate_visual_direction(&spec.visual_direction)?;
    validate_text(&spec.render_settings.container, "Render container")?;
    validate_text(&spec.render_settings.video_codec, "Video codec")?;
    validate_text(&spec.render_settings.audio_codec, "Audio codec")?;
    Ok(())
}

pub fn resequence(
    spec: &ProductionSpecification,
    manual_scene_frames: Vec<Option<u32>>,
) -> Result<ProductionSpecification, String> {
    validate_specification(spec)?;
    if manual_scene_frames.len() != spec.storyboard.len() {
        return Err("Manual scene durations must match the storyboard.".to_string());
    }
    let photos = spec
        .storyboard
        .iter()
        .zip(&spec.timeline.scenes)
        .map(|(scene, timing)| TimelinePhoto {
            id: scene.id.clone(),
            order: scene.order,
            visual_element_count: timing.elements.len() as u16,
            complexity: "medium".to_string(),
        })
        .collect();
    let timeline = crate::smart_timeline::sequence(&TimelineRequest {
        duration_seconds: f64::from(spec.video_format.total_duration_seconds),
        fps: spec.video_format.fps,
        photos,
        manual_scene_frames: manual_scene_frames.clone(),
    })?;
    let mut updated = spec.clone();
    updated.timeline = timeline;
    updated.manual_scene_frames = manual_scene_frames;
    for (scene, timing) in updated.storyboard.iter_mut().zip(&updated.timeline.scenes) {
        scene.start_frame = timing.start_frame;
        scene.end_frame = timing.end_frame;
        scene.duration_frames = timing.duration_frames;
        scene.duration_seconds = timing.duration_seconds;
    }
    for composition in &mut updated.compositions {
        update_callout_timings(composition, &updated.timeline);
    }
    validate_specification(&updated)?;
    Ok(updated)
}

pub fn save_in(
    connection: &Connection,
    project_id: i64,
    spec: &ProductionSpecification,
) -> Result<ProductionSpecification, String> {
    let mut spec = spec.clone();
    if spec.project.project_id != project_id {
        return Err("The specification project does not match the save target.".to_string());
    }
    validate_specification(&spec)?;
    let now = now_unix_ms();
    if spec.metadata.created_at_unix_ms == 0 {
        spec.metadata.created_at_unix_ms = now;
    }
    spec.metadata.updated_at_unix_ms = now;
    let json = serde_json::to_string(&spec).map_err(|error| error.to_string())?;
    connection
        .execute(
            "INSERT INTO production_specifications (project_id, schema_version, data_json)
             VALUES (?1, ?2, ?3)
             ON CONFLICT(project_id) DO UPDATE SET
                 schema_version = excluded.schema_version,
                 data_json = excluded.data_json,
                 updated_at = strftime('%Y-%m-%d %H:%M:%S', 'now')",
            params![project_id, i64::from(spec.schema_version), json],
        )
        .map_err(|error| error.to_string())?;
    Ok(spec)
}

pub fn get_in(
    connection: &Connection,
    project_id: i64,
) -> Result<Option<ProductionSpecification>, String> {
    let stored = connection
        .query_row(
            "SELECT schema_version, data_json FROM production_specifications WHERE project_id = ?1",
            [project_id],
            |row| Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?)),
        )
        .optional()
        .map_err(|error| error.to_string())?;
    stored
        .map(|(stored_version, value)| {
            let mut spec: ProductionSpecification =
                serde_json::from_str(&value).map_err(|error| error.to_string())?;
            if stored_version != i64::from(spec.schema_version) {
                return Err(
                    "Stored production specification schema versions do not match.".to_string(),
                );
            }
            normalize_legacy_callout_entrances(&mut spec);
            validate_specification(&spec)?;
            Ok(spec)
        })
        .transpose()
}

fn user_brief_mismatch(
    specification: &ProductionSpecification,
    request: &GenerateSpecificationRequest,
) -> Option<&'static str> {
    if specification.project.project_id != request.project_id
        || specification.project.project_name != request.project_name.trim()
    {
        return Some("project identity");
    }
    if specification.product != request.product {
        return Some("user-provided product facts");
    }
    if specification.user_prompt != request.user_prompt.trim()
        || specification.production_objectives != request.production_objectives
        || specification.target_audience != request.target_audience.trim()
    {
        return Some("creative brief");
    }
    if specification.video_format != request.video_format
        || request
            .visual_direction
            .as_ref()
            .is_some_and(|direction| specification.visual_direction != *direction)
        || specification.audio != request.audio
    {
        return Some("format, visual direction, or audio instructions");
    }
    if specification.product_images != request.product_images {
        return Some("product image references");
    }
    if specification.compositions.len() != request.compositions.len() {
        return Some("Phase 6B composition results");
    }
    for selection in &request.compositions {
        let Some(composition) = specification
            .compositions
            .iter()
            .find(|composition| composition.image_id == selection.image_id)
        else {
            return Some("Phase 6B image-to-layout mapping");
        };
        if !same_composition_analysis(&composition.analysis, &selection.analysis)
            || composition.selected_candidate_id != selection.selected_candidate_id
            || !same_rect(
                composition.selected_text_position,
                selection.selected_text_position,
            )
        {
            return Some("Phase 6B selected layout and editable geometry");
        }
    }
    None
}

fn approximately_equal(left: f64, right: f64) -> bool {
    (left - right).abs() <= 1e-9
}

fn same_point(left: Point, right: Point) -> bool {
    approximately_equal(left.x, right.x) && approximately_equal(left.y, right.y)
}

fn same_rect(left: NormalizedRect, right: NormalizedRect) -> bool {
    approximately_equal(left.x, right.x)
        && approximately_equal(left.y, right.y)
        && approximately_equal(left.width, right.width)
        && approximately_equal(left.height, right.height)
}

fn same_composition_analysis(left: &CompositionResult, right: &CompositionResult) -> bool {
    left.source_width == right.source_width
        && left.source_height == right.source_height
        && approximately_equal(left.source_aspect_ratio, right.source_aspect_ratio)
        && left.target_aspect_ratio == right.target_aspect_ratio
        && left.analysis_method == right.analysis_method
        && approximately_equal(left.confidence, right.confidence)
        && same_rect(left.estimated_object, right.estimated_object)
        && approximately_equal(left.safe_margins.left, right.safe_margins.left)
        && approximately_equal(left.safe_margins.right, right.safe_margins.right)
        && approximately_equal(left.safe_margins.top, right.safe_margins.top)
        && approximately_equal(left.safe_margins.bottom, right.safe_margins.bottom)
        && left.warnings == right.warnings
        && left.candidates.len() == right.candidates.len()
        && left.candidates.iter().zip(&right.candidates).all(|(a, b)| {
            a.id == b.id
                && a.name == b.name
                && same_rect(a.text_position, b.text_position)
                && approximately_equal(a.scores.object_clearance, b.scores.object_clearance)
                && approximately_equal(a.scores.text_readability, b.scores.text_readability)
                && approximately_equal(a.scores.callout_distance, b.scores.callout_distance)
                && approximately_equal(a.scores.balance, b.scores.balance)
                && approximately_equal(a.scores.safe_margins, b.scores.safe_margins)
                && approximately_equal(a.score, b.score)
                && a.callouts.len() == b.callouts.len()
                && a.callouts.iter().zip(&b.callouts).all(|(x, y)| {
                    x.id == y.id
                        && same_point(x.anchor, y.anchor)
                        && same_point(x.line_end, y.line_end)
                        && same_rect(x.label, y.label)
                        && x.path.len() == y.path.len()
                        && x.path
                            .iter()
                            .zip(&y.path)
                            .all(|(first, second)| same_point(*first, *second))
                })
        })
}

fn validate_generation_request(request: &GenerateSpecificationRequest) -> Result<(), String> {
    if request.project_id <= 0 {
        return Err("Choose an existing project before generating a specification.".to_string());
    }
    validate_text(&request.project_name, "Project name")?;
    validate_product(&request.product)?;
    validate_text(&request.user_prompt, "Creative prompt")?;
    validate_text(&request.target_audience, "Target audience")?;
    validate_video_format(&request.video_format)?;
    validate_images(&request.product_images)?;
    if let Some(direction) = &request.visual_direction {
        validate_visual_direction(direction)?;
    }
    validate_text(
        &request.audio.narration_instruction,
        "Narration instruction",
    )?;
    validate_text(&request.audio.language, "Audio language")?;
    validate_text(&request.audio.music_mood, "Music direction")?;
    if request
        .production_objectives
        .iter()
        .any(|objective| objective.trim().is_empty())
    {
        return Err("Production objectives cannot contain empty entries.".to_string());
    }
    if request.production_objectives.is_empty() {
        return Err("Add at least one production objective.".to_string());
    }
    let comps = request
        .compositions
        .iter()
        .map(|selection| {
            let candidate = selected_candidate(selection);
            ImageComposition {
                image_id: selection.image_id.clone(),
                analysis: selection.analysis.clone(),
                selected_candidate_id: selection.selected_candidate_id.clone(),
                selected_text_position: selection.selected_text_position,
                callouts: candidate
                    .map(|candidate| {
                        candidate
                            .callouts
                            .iter()
                            .enumerate()
                            .map(|(index, callout)| ProductionCallout {
                                id: format!("{}-{}", selection.image_id, callout.id),
                                image_id: selection.image_id.clone(),
                                text: format!("Detail {}", index + 1),
                                anchor: callout.anchor,
                                line_end: callout.line_end,
                                path: callout.path.clone(),
                                label: callout.label,
                                animation: CalloutAnimation {
                                    style: "fade-slide".to_string(),
                                    start_frame: 0,
                                    end_frame: 1,
                                },
                            })
                            .collect()
                    })
                    .unwrap_or_default(),
            }
        })
        .collect::<Vec<_>>();
    validate_compositions(
        &comps,
        &request.product_images,
        &request.video_format.aspect_ratio,
    )
}

fn validate_product(product: &ProductInformation) -> Result<(), String> {
    validate_text(&product.name, "Product name")?;
    validate_text(&product.category, "Product category")?;
    validate_text(&product.description, "Product description")?;
    for fact in &product.verified_specifications {
        validate_text(&fact.name, "Specification name")?;
        validate_text(&fact.value, "Specification value")?;
        validate_text(&fact.source, "Specification source")?;
    }
    Ok(())
}

fn validate_visual_direction(direction: &VisualDirection) -> Result<(), String> {
    validate_text(&direction.style, "Visual style")?;
    validate_text(&direction.typography, "Typography direction")?;
    validate_text(&direction.mood, "Visual mood")?;
    validate_text(
        &direction.typography_details.font_family,
        "Typography font family",
    )?;
    if direction.palette.is_empty()
        || direction
            .palette
            .iter()
            .any(|color| color.trim().is_empty())
    {
        return Err("Visual palette must contain non-empty values.".to_string());
    }
    for (role, color) in [
        ("primary", &direction.palette_details.primary),
        ("secondary", &direction.palette_details.secondary),
        ("accent", &direction.palette_details.accent),
    ] {
        if !is_hex_color(color) {
            return Err(format!(
                "The {role} visual palette color must be a valid 3- or 6-digit hex color."
            ));
        }
    }
    Ok(())
}

fn is_hex_color(color: &str) -> bool {
    let digits = color.strip_prefix('#').unwrap_or_default();
    matches!(digits.len(), 3 | 6) && digits.bytes().all(|byte| byte.is_ascii_hexdigit())
}

fn validate_text(value: &str, label: &str) -> Result<(), String> {
    if value.trim().is_empty() {
        return Err(format!("{label} is required."));
    }
    Ok(())
}

fn validate_video_format(format: &VideoFormat) -> Result<(), String> {
    let (aspect, expected_size) = match format.aspect_ratio.as_str() {
        "9:16" => (9.0 / 16.0, (720, 1280)),
        "16:9" => (16.0 / 9.0, (1280, 720)),
        "1:1" => (1.0, (1080, 1080)),
        _ => return Err("Aspect ratio must be 9:16, 16:9, or 1:1.".to_string()),
    };
    if (format.width, format.height) != expected_size
        || (f64::from(format.width) / f64::from(format.height) - aspect).abs() > 0.001
    {
        return Err("Canvas dimensions must match the selected aspect-ratio preset.".to_string());
    }
    if !(1..=120).contains(&format.fps) {
        return Err("FPS must be between 1 and 120.".to_string());
    }
    if !(1..=600).contains(&format.total_duration_seconds) {
        return Err("Duration must be between 1 and 600 seconds.".to_string());
    }
    let frames = u32::from(format.total_duration_seconds) * u32::from(format.fps);
    if format.total_frames != frames {
        return Err("Total frames must equal duration multiplied by FPS.".to_string());
    }
    Ok(())
}

fn validate_images(images: &[ProductImageReference]) -> Result<(), String> {
    if images.is_empty() || images.len() > MAX_IMAGES {
        return Err(format!(
            "Add between one and {MAX_IMAGES} product image references."
        ));
    }
    let mut ids = Vec::new();
    for image in images {
        validate_text(&image.id, "Image reference ID")?;
        validate_text(&image.file_name, "Image file name")?;
        if image.width == 0
            || image.height == 0
            || u64::from(image.width) * u64::from(image.height) > 100_000_000
        {
            return Err(format!("Image {} has invalid dimensions.", image.file_name));
        }
        if !matches!(
            image.content_type.as_str(),
            "image/jpeg" | "image/png" | "image/webp"
        ) {
            return Err(format!(
                "Image {} must be JPEG, PNG, or WebP.",
                image.file_name
            ));
        }
        if ids.contains(&image.id.as_str()) {
            return Err("Product image reference IDs must be unique.".to_string());
        }
        ids.push(image.id.as_str());
    }
    Ok(())
}

fn validate_compositions(
    compositions: &[ImageComposition],
    images: &[ProductImageReference],
    target_aspect_ratio: &str,
) -> Result<(), String> {
    let mut ids = Vec::new();
    for composition in compositions {
        let Some(image) = images.iter().find(|image| image.id == composition.image_id) else {
            return Err("Composition refers to an unknown product image.".to_string());
        };
        if ids.contains(&composition.image_id.as_str()) {
            return Err("Composition must reference a unique known product image.".to_string());
        }
        ids.push(composition.image_id.as_str());
        if composition.analysis.target_aspect_ratio != target_aspect_ratio {
            return Err("Composition and video aspect ratios must match.".to_string());
        }
        let margins = composition.analysis.safe_margins;
        if composition.analysis.source_width == 0
            || composition.analysis.source_height == 0
            || composition.analysis.source_width != image.width
            || composition.analysis.source_height != image.height
            || !composition.analysis.confidence.is_finite()
            || !(0.0..=1.0).contains(&composition.analysis.confidence)
            || ![margins.left, margins.right, margins.top, margins.bottom]
                .iter()
                .all(|margin| margin.is_finite())
            || margins.left < 0.0
            || margins.right < 0.0
            || margins.top < 0.0
            || margins.bottom < 0.0
            || margins.left + margins.right >= 1.0
            || margins.top + margins.bottom >= 1.0
        {
            return Err("Composition analysis metadata or safe margins are invalid.".to_string());
        }
        validate_rect(
            composition.analysis.estimated_object,
            "Estimated object bounds",
        )?;
        validate_rect(composition.selected_text_position, "Selected text position")?;
        if selected_candidate_by_id(&composition.analysis, &composition.selected_candidate_id)
            .is_none()
        {
            return Err("Selected composition candidate does not exist.".to_string());
        }
        for candidate in &composition.analysis.candidates {
            validate_candidate(candidate)?;
        }
        for callout in &composition.callouts {
            validate_text(&callout.id, "Callout ID")?;
            validate_text(&callout.text, "Callout label")?;
            validate_point(callout.anchor, "Callout anchor")?;
            validate_point(callout.line_end, "Callout line end")?;
            validate_rect(callout.label, "Callout label position")?;
            if callout.path.len() < 2
                || callout
                    .path
                    .iter()
                    .any(|point| !(0.0..=1.0).contains(&point.x) || !(0.0..=1.0).contains(&point.y))
                || callout.animation.start_frame >= callout.animation.end_frame
            {
                return Err("Callout path or animation timing is invalid.".to_string());
            }
        }
    }
    Ok(())
}

fn validate_candidate(candidate: &LayoutCandidate) -> Result<(), String> {
    validate_rect(candidate.text_position, "Candidate text position")?;
    if candidate
        .callouts
        .iter()
        .any(|callout| !callout_is_valid(callout))
    {
        return Err("Composition candidate has invalid callout geometry.".to_string());
    }
    let scores = [
        candidate.score,
        candidate.scores.object_clearance,
        candidate.scores.text_readability,
        candidate.scores.callout_distance,
        candidate.scores.balance,
        candidate.scores.safe_margins,
    ];
    if scores
        .iter()
        .any(|score| !score.is_finite() || !(0.0..=1.0).contains(score))
    {
        return Err("Composition candidate scores are invalid.".to_string());
    }
    Ok(())
}

fn callout_is_valid(callout: &CalloutPlacement) -> bool {
    (0.0..=1.0).contains(&callout.anchor.x)
        && (0.0..=1.0).contains(&callout.anchor.y)
        && (0.0..=1.0).contains(&callout.line_end.x)
        && (0.0..=1.0).contains(&callout.line_end.y)
        && callout.path.len() >= 2
        && callout
            .path
            .iter()
            .all(|point| (0.0..=1.0).contains(&point.x) && (0.0..=1.0).contains(&point.y))
        && rect_is_normalized(callout.label)
}

fn validate_point(point: Point, label: &str) -> Result<(), String> {
    if !(0.0..=1.0).contains(&point.x) || !(0.0..=1.0).contains(&point.y) {
        return Err(format!("{label} must be normalized between 0 and 1."));
    }
    Ok(())
}

fn validate_rect(rect: NormalizedRect, label: &str) -> Result<(), String> {
    if !rect_is_normalized(rect) {
        return Err(format!(
            "{label} must fit in normalized canvas coordinates."
        ));
    }
    Ok(())
}

fn rect_is_normalized(rect: NormalizedRect) -> bool {
    [rect.x, rect.y, rect.width, rect.height]
        .iter()
        .all(|value| value.is_finite() && (0.0..=1.0).contains(value))
        && rect.width > 0.0
        && rect.height > 0.0
        && rect.x + rect.width <= 1.0
        && rect.y + rect.height <= 1.0
}

fn validate_timeline(timeline: &SmartTimeline, format: &VideoFormat) -> Result<(), String> {
    if timeline.fps != format.fps
        || timeline.total_frames != format.total_frames
        || (timeline.duration_seconds - f64::from(format.total_duration_seconds)).abs() > 0.000_001
        || timeline.scenes.is_empty()
        || timeline.scenes.len() > 64
    {
        return Err("Timeline does not match the requested video format.".to_string());
    }
    let mut cursor = 0u32;
    for scene in &timeline.scenes {
        if scene.start_frame != cursor
            || scene.end_frame <= scene.start_frame
            || scene.end_frame - scene.start_frame != scene.duration_frames
            || scene.animation_in_frames + scene.hold_frames + scene.animation_out_frames
                != scene.duration_frames
            || scene.transition_frames > scene.animation_out_frames
            || (scene.duration_seconds - f64::from(scene.duration_frames) / f64::from(timeline.fps))
                .abs()
                > 0.000_001
            || scene.elements.iter().any(|element| {
                element.start_frame < scene.start_frame
                    || element.end_frame > scene.end_frame
                    || element.start_frame >= element.end_frame
            })
        {
            return Err(format!(
                "Timeline scene {} has invalid timing.",
                scene.photo_id
            ));
        }
        cursor = scene.end_frame;
    }
    if cursor != format.total_frames {
        return Err("Timeline scenes do not exactly fill the requested frame range.".to_string());
    }
    Ok(())
}

fn storyboard_plan(
    request: &GenerateSpecificationRequest,
) -> Vec<(String, String, String, String, String)> {
    let mut plan = vec![(
        "scene-opening".to_string(),
        request.product_images[0].id.clone(),
        "opening".to_string(),
        "Opening".to_string(),
        format!(
            "Introduce {} using a selected product image and the user-provided creative prompt.",
            request.product.name.trim()
        ),
    )];
    for (index, image) in request.product_images.iter().enumerate() {
        plan.push((
            format!("scene-detail-{}", image.id),
            image.id.clone(),
            "detail".to_string(),
            format!("Visual detail {}", index + 1),
            format!(
                "Show the user-provided image {}. Any callout is a neutral editable placeholder; use only sourced facts supplied by the user.",
                image.file_name
            ),
        ));
    }
    plan.push((
        "scene-closing".to_string(),
        request.product_images.last().unwrap().id.clone(),
        "closing".to_string(),
        "Closing".to_string(),
        "Close with the user-provided objective; add no unverified product claim.".to_string(),
    ));
    plan
}

fn make_image_composition(
    selection: &CompositionSelection,
    timeline: &SmartTimeline,
) -> Result<ImageComposition, String> {
    let candidate = selected_candidate(selection)
        .ok_or_else(|| "Selected composition candidate does not exist.".to_string())?;
    let detail_id = format!("scene-detail-{}", selection.image_id);
    let timing = timeline
        .scenes
        .iter()
        .find(|scene| scene.photo_id == detail_id)
        .ok_or_else(|| "Timeline is missing a detail scene for a product image.".to_string())?;
    let events = timing
        .elements
        .iter()
        .filter(|element| element.kind == "callout")
        .collect::<Vec<_>>();
    let callouts = candidate
        .callouts
        .iter()
        .enumerate()
        .map(|(index, placement)| {
            let event = events.get(index).copied();
            let requested_start = event
                .map_or(timing.start_frame + timing.animation_in_frames, |event| {
                    event.start_frame
                });
            let (start_frame, end_frame) = callout_entrance_window(
                timing.start_frame,
                timing.end_frame,
                requested_start,
                timeline.fps,
            );
            ProductionCallout {
                id: format!("{}-{}", selection.image_id, placement.id),
                image_id: selection.image_id.clone(),
                text: format!("Detail {}", index + 1),
                anchor: placement.anchor,
                line_end: placement.line_end,
                path: placement.path.clone(),
                label: placement.label,
                animation: CalloutAnimation {
                    style: "fade-slide".to_string(),
                    start_frame,
                    end_frame,
                },
            }
        })
        .collect();
    Ok(ImageComposition {
        image_id: selection.image_id.clone(),
        analysis: selection.analysis.clone(),
        selected_candidate_id: selection.selected_candidate_id.clone(),
        selected_text_position: selection.selected_text_position,
        callouts,
    })
}

fn selected_candidate(selection: &CompositionSelection) -> Option<&LayoutCandidate> {
    selected_candidate_by_id(&selection.analysis, &selection.selected_candidate_id)
}

fn selected_candidate_by_id<'a>(
    analysis: &'a CompositionResult,
    candidate_id: &str,
) -> Option<&'a LayoutCandidate> {
    analysis
        .candidates
        .iter()
        .find(|candidate| candidate.id == candidate_id)
}

pub(crate) fn update_callout_timings(composition: &mut ImageComposition, timeline: &SmartTimeline) {
    let detail_id = format!("scene-detail-{}", composition.image_id);
    let Some(scene) = timeline
        .scenes
        .iter()
        .find(|scene| scene.photo_id == detail_id)
    else {
        return;
    };
    let events = scene
        .elements
        .iter()
        .filter(|element| element.kind == "callout")
        .collect::<Vec<_>>();
    for (index, callout) in composition.callouts.iter_mut().enumerate() {
        let requested_start = events
            .get(index)
            .map_or(scene.start_frame + scene.animation_in_frames, |event| {
                event.start_frame
            });
        (callout.animation.start_frame, callout.animation.end_frame) = callout_entrance_window(
            scene.start_frame,
            scene.end_frame,
            requested_start,
            timeline.fps,
        );
    }
}

fn callout_entrance_window(
    scene_start: u32,
    scene_end: u32,
    requested_start: u32,
    fps: u16,
) -> (u32, u32) {
    let scene_duration = scene_end.saturating_sub(scene_start).max(1);
    let desired_entrance = (f64::from(fps) * 0.5).round().max(1.0) as u32;
    let desired_exit = (f64::from(fps) * 0.4).round().max(1.0) as u32;
    let exit_duration = if scene_duration > 1 {
        desired_exit
            .min(((scene_duration as f64) * 0.25).round().max(1.0) as u32)
            .min(scene_duration - 1)
    } else {
        0
    };
    let entrance_duration = desired_entrance.min(scene_duration - exit_duration);
    let available_hold = scene_duration - entrance_duration - exit_duration;
    let minimum_hold = ((f64::from(fps) * 2.0).round() as u32).min(available_hold);
    let maximum_hold = ((f64::from(fps) * 3.0).round() as u32).min(available_hold);
    let preferred_hold = (scene_duration / 2).clamp(minimum_hold, maximum_hold);
    let exit_start = scene_end - exit_duration;
    let latest_start = exit_start - entrance_duration - minimum_hold;
    let mut entrance_start = requested_start.clamp(scene_start, latest_start);
    let hold_after_entrance = exit_start - entrance_start - entrance_duration;
    if hold_after_entrance > maximum_hold {
        entrance_start = exit_start - entrance_duration - preferred_hold;
    }
    (entrance_start, entrance_start + entrance_duration)
}

fn normalize_legacy_callout_entrances(spec: &mut ProductionSpecification) {
    let fps = spec.video_format.fps;
    let desired_entrance = (f64::from(fps) * 0.5).round().max(1.0) as u32;
    let desired_exit = (f64::from(fps) * 0.4).round().max(1.0) as u32;
    let minimum_hold = (f64::from(fps) * 2.0).round() as u32;
    let required_scene_frames = desired_entrance + desired_exit + minimum_hold;
    for composition in &mut spec.compositions {
        let detail_scene_id = format!("scene-detail-{}", composition.image_id);
        let Some(scene) = spec
            .timeline
            .scenes
            .iter()
            .find(|scene| scene.photo_id == detail_scene_id)
        else {
            continue;
        };
        if scene.duration_frames < required_scene_frames {
            continue;
        }
        for callout in &mut composition.callouts {
            if callout
                .animation
                .end_frame
                .checked_sub(callout.animation.start_frame)
                .is_some_and(|duration| duration < desired_entrance)
            {
                (callout.animation.start_frame, callout.animation.end_frame) =
                    callout_entrance_window(
                        scene.start_frame,
                        scene.end_frame,
                        callout.animation.start_frame,
                        fps,
                    );
            }
        }
    }
}

fn now_unix_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |duration| {
            duration.as_millis().min(u128::from(u64::MAX)) as u64
        })
}

#[cfg(test)]
mod tests {
    use super::{
        AnimationPreset, AudioDirection, CameraBehavior, CompositionSelection,
        GenerateSpecificationRequest, PaletteDetails, ProductImageReference, ProductInformation,
        ProviderFailure, ProviderFailureCode, SceneTransitionStyle,
        StructuredSpecificationProvider, StructuredSpecificationRequest, StoryboardScene, TextCasing,
        TypographyWeight, VerifiedSpecification, VideoFormat, VisualDirection,
        callout_entrance_window, direct_visual_direction, generate_local, generate_with_provider,
        get_in, resequence, save_in, validate_specification,
    };
    use crate::smart_composition::{CompositionRequest, analyze};
    use rusqlite::Connection;
    use std::cell::Cell;

    fn format(aspect: &str, duration: u16) -> VideoFormat {
        let (width, height) = match aspect {
            "9:16" => (720, 1280),
            "16:9" => (1280, 720),
            _ => (1080, 1080),
        };
        VideoFormat {
            aspect_ratio: aspect.to_string(),
            width,
            height,
            fps: 24,
            total_duration_seconds: duration,
            total_frames: u32::from(duration) * 24,
        }
    }

    fn image(id: &str) -> ProductImageReference {
        ProductImageReference {
            id: id.to_string(),
            file_name: format!("{id}.png"),
            content_type: "image/png".to_string(),
            width: 640,
            height: 640,
        }
    }

    fn composition(image_id: &str, aspect: &str) -> CompositionSelection {
        let mut pixels = Vec::new();
        for y in 0..16u16 {
            for x in 0..16u16 {
                let level = if (4..12).contains(&x) && (3..13).contains(&y) {
                    220
                } else {
                    30
                };
                pixels.extend_from_slice(&[level, level, level, 255]);
            }
        }
        let analysis = analyze(&CompositionRequest {
            source_width: 640,
            source_height: 640,
            target_aspect_ratio: aspect.to_string(),
            sample_width: 16,
            sample_height: 16,
            rgba_samples: pixels,
            callout_count: 2,
        })
        .unwrap();
        let selected = analysis.candidates[0].clone();
        CompositionSelection {
            image_id: image_id.to_string(),
            selected_candidate_id: selected.id,
            selected_text_position: selected.text_position,
            analysis,
        }
    }

    fn request(aspect: &str, duration: u16, count: usize) -> GenerateSpecificationRequest {
        let images = (0..count)
            .map(|i| image(&format!("image-{i}")))
            .collect::<Vec<_>>();
        GenerateSpecificationRequest {
            project_id: 1,
            project_name: "Test Project".to_string(),
            product: ProductInformation {
                name: "Sample product".to_string(),
                category: "Consumer electronics".to_string(),
                description: "User-supplied product description.".to_string(),
                verified_specifications: vec![VerifiedSpecification {
                    name: "Example specification".to_string(),
                    value: "User-provided value".to_string(),
                    source: "User-provided source".to_string(),
                }],
            },
            user_prompt: "Create a concise product introduction.".to_string(),
            production_objectives: vec!["Introduce the supplied product".to_string()],
            target_audience: "Audience supplied by user".to_string(),
            video_format: format(aspect, duration),
            visual_direction: Some(VisualDirection {
                style: "Clean technical".to_string(),
                palette: vec!["#101820".to_string(), "#F2AA4C".to_string()],
                typography: "Sans-serif".to_string(),
                mood: "Confident".to_string(),
                ..VisualDirection::default()
            }),
            compositions: images
                .iter()
                .map(|photo| composition(&photo.id, aspect))
                .collect(),
            product_images: images,
            audio: AudioDirection {
                narration_instruction: "Optional narration; no generated claims.".to_string(),
                language: "English".to_string(),
                music_mood: "Minimal electronic".to_string(),
            },
        }
    }

    struct FixtureProvider {
        failures_before_success: usize,
        calls: Cell<usize>,
        response: Option<String>,
        failure: ProviderFailure,
    }

    impl StructuredSpecificationProvider for FixtureProvider {
        fn provider_id(&self) -> &str {
            "test-fixture-not-a-live-provider"
        }

        fn generate_json(
            &self,
            _request: &StructuredSpecificationRequest,
        ) -> Result<String, ProviderFailure> {
            let call = self.calls.get();
            self.calls.set(call + 1);
            if call < self.failures_before_success {
                return Err(self.failure.clone());
            }
            self.response.clone().ok_or_else(|| self.failure.clone())
        }
    }

    #[test]
    fn preserves_phase_6b_results_across_aspects_durations_and_photo_counts() {
        for aspect in ["9:16", "16:9", "1:1"] {
            for duration in [15, 30, 60] {
                for count in [1, 2, 4, 8] {
                    let spec = generate_local(&request(aspect, duration, count)).unwrap();
                    assert_eq!(spec.timeline.total_frames, u32::from(duration) * 24);
                    assert_eq!(spec.storyboard.len(), count + 2);
                    assert_eq!(spec.compositions.len(), count);
                    assert_eq!(spec.compositions[0].analysis.candidates.len(), 6);
                    assert_eq!(spec.compositions[0].callouts.len(), 2);
                    validate_specification(&spec).unwrap();
                }
            }
        }
    }

    #[test]
    fn local_generation_succeeds_without_a_provider_client() {
        let spec = generate_local(&request("9:16", 15, 1)).unwrap();

        assert_eq!(spec.metadata.generation_source, "local");
        assert_eq!(spec.metadata.provider_id, None);
        assert_eq!(spec.metadata.fallback_reason, None);
    }

    #[test]
    fn visual_director_maps_prompt_and_category_to_distinct_directions() {
        let industrial = direct_visual_direction("Power tool", "Industrial product launch");
        let fashion = direct_visual_direction("Fashion", "Introduce this product");
        let premium = direct_visual_direction("Fashion", "Create a luxury editorial film");
        let technology = direct_visual_direction("Electronics", "A precise processor overview");

        assert_ne!(industrial, fashion);
        assert_ne!(fashion, premium);
        assert_ne!(premium, technology);
        assert_eq!(industrial.camera_behavior, CameraBehavior::SlowPush);
        assert_eq!(industrial.animation_preset, AnimationPreset::ScannerPulse);
        assert_eq!(fashion.transition_style, SceneTransitionStyle::Fade);
        assert_eq!(fashion.typography_details.font_family, "Georgia");
        assert_eq!(premium.typography_details.casing, TextCasing::Title);
        assert_eq!(
            technology.typography_details.weight,
            TypographyWeight::Semibold
        );

        let mut request = request("9:16", 15, 1);
        request.product.category = "Power tool".to_string();
        request.user_prompt = "Industrial product launch".to_string();
        request.visual_direction = None;
        let generated = generate_local(&request).unwrap();
        assert_eq!(generated.visual_direction, industrial);
    }

    #[test]
    fn visual_palette_roles_are_hex_and_added_fields_default_for_legacy_json() {
        let generated = direct_visual_direction("Fashion", "Editorial introduction");
        for color in [
            &generated.palette_details.primary,
            &generated.palette_details.secondary,
            &generated.palette_details.accent,
        ] {
            assert!(color.starts_with('#'));
            assert_eq!(color.len(), 7);
            assert!(color[1..].bytes().all(|byte| byte.is_ascii_hexdigit()));
        }

        let legacy = serde_json::json!({
            "style": "Old style",
            "palette": ["#101820", "#F2AA4C"],
            "typography": "Sans-serif",
            "mood": "Confident"
        });
        let restored: VisualDirection = serde_json::from_value(legacy).unwrap();
        assert_eq!(restored.camera_behavior, CameraBehavior::Static);
        assert_eq!(restored.transition_style, SceneTransitionStyle::Cut);
        assert_eq!(restored.palette_details, PaletteDetails::default());
        assert!(serde_json::from_str::<CameraBehavior>("\"orbit\"").is_err());
        assert!(serde_json::from_str::<SceneTransitionStyle>("\"crossfade\"").is_err());
        assert!(serde_json::from_str::<AnimationPreset>("\"zoom-burst\"").is_err());

        let mut invalid = generate_local(&request("9:16", 15, 1)).unwrap();
        invalid.visual_direction.palette_details.accent = "blue".to_string();
        assert!(validate_specification(&invalid).is_err());
    }

    #[test]
    fn legacy_storyboard_scene_without_camera_behavior_deserializes() {
        let legacy = serde_json::json!({
            "id": "scene-1",
            "order": 0,
            "phase": "opening",
            "imageId": "image-1",
            "title": "Legacy scene",
            "description": "Legacy description",
            "descriptionOrigin": "generated-suggestion",
            "transition": "cut",
            "startFrame": 0,
            "endFrame": 24,
            "durationFrames": 24,
            "durationSeconds": 1.0
        });

        let restored: StoryboardScene = serde_json::from_value(legacy).unwrap();
        assert_eq!(restored.camera_behavior, None);
    }

    #[test]
    fn local_storyboard_supports_distinct_categories_with_neutral_sourced_copy() {
        for (category, product_name) in [
            ("Power tool", "Cordless drill"),
            ("Fashion", "Everyday jacket"),
        ] {
            let mut generation_request = request("9:16", 15, 1);
            generation_request.product.category = category.to_string();
            generation_request.product.name = product_name.to_string();

            let spec = generate_local(&generation_request).unwrap();
            assert_eq!(spec.product.category, category);
            assert_eq!(spec.product.name, product_name);
            assert_eq!(
                spec.storyboard
                    .iter()
                    .map(|scene| scene.phase.as_str())
                    .collect::<Vec<_>>(),
                ["opening", "detail", "closing"]
            );
            assert!(spec.storyboard[0].description.contains(product_name));
            assert!(spec.storyboard[1].description.contains("image-0.png"));
            assert!(
                spec.storyboard[1]
                    .description
                    .contains("sourced facts supplied by the user")
            );
            assert!(
                spec.storyboard[2]
                    .description
                    .contains("no unverified product claim")
            );
        }
    }

    #[test]
    fn rejects_missing_facts_invalid_coordinates_and_excess_images() {
        let mut missing = request("9:16", 15, 1);
        missing.product.name.clear();
        assert!(generate_local(&missing).is_err());
        let mut unsourced = request("9:16", 15, 1);
        unsourced.product.verified_specifications[0].source.clear();
        assert!(generate_local(&unsourced).is_err());
        let mut invalid = generate_local(&request("9:16", 15, 1)).unwrap();
        invalid.compositions[0].callouts[0].anchor.x = 1.5;
        assert!(validate_specification(&invalid).is_err());
        let mut too_many = request("9:16", 15, 62);
        too_many.product_images.push(image("overflow"));
        assert!(generate_local(&too_many).is_err());
    }

    #[test]
    fn manual_scene_duration_rebalances_frames_and_keeps_composition_data() {
        let spec = generate_local(&request("9:16", 30, 2)).unwrap();
        let manual = spec
            .storyboard
            .iter()
            .enumerate()
            .map(|(index, scene)| (index == 0).then_some(scene.duration_frames + 24))
            .collect();
        let updated = resequence(&spec, manual).unwrap();
        assert_eq!(updated.timeline.total_frames, spec.timeline.total_frames);
        assert_eq!(
            updated.storyboard[0].duration_frames,
            spec.storyboard[0].duration_frames + 24
        );
        assert_eq!(updated.compositions.len(), spec.compositions.len());
        let overflow = vec![Some(spec.video_format.total_frames + 1); spec.storyboard.len()];
        assert!(resequence(&spec, overflow).is_err());
    }

    #[test]
    fn project_specification_saves_and_reopens_from_existing_database() {
        let connection = Connection::open_in_memory().unwrap();
        crate::initialize_schema(&connection).unwrap();
        crate::create_project_in(&connection, "Spec project", "general", "").unwrap();
        let mut spec = generate_local(&request("1:1", 15, 1)).unwrap();
        spec.project.project_name = "Spec project".to_string();
        let saved = save_in(&connection, 1, &spec).unwrap();
        assert_eq!(get_in(&connection, 1).unwrap().unwrap(), saved);
        assert!(get_in(&connection, 999).unwrap().is_none());
    }

    #[test]
    fn reopening_legacy_event_ranges_normalizes_the_entrance_contract_without_schema_changes() {
        let connection = Connection::open_in_memory().unwrap();
        crate::initialize_schema(&connection).unwrap();
        crate::create_project_in(&connection, "Spec project", "general", "").unwrap();
        let mut spec = generate_local(&request("1:1", 15, 1)).unwrap();
        spec.project.project_name = "Spec project".to_string();
        let mut legacy = save_in(&connection, 1, &spec).unwrap();
        for callout in &mut legacy.compositions[0].callouts {
            callout.animation.end_frame = callout.animation.start_frame + 5;
        }
        connection
            .execute(
                "UPDATE production_specifications SET data_json = ?1 WHERE project_id = 1",
                [serde_json::to_string(&legacy).unwrap()],
            )
            .unwrap();

        let reopened = get_in(&connection, 1).unwrap().unwrap();
        assert_eq!(reopened.schema_version, legacy.schema_version);
        assert!(
            reopened.compositions[0]
                .callouts
                .iter()
                .all(|callout| callout.animation.end_frame - callout.animation.start_frame == 12)
        );
        validate_specification(&reopened).unwrap();
    }

    #[test]
    fn project_specification_saves_reopens_updates_and_reopens_again() {
        let connection = Connection::open_in_memory().unwrap();
        crate::initialize_schema(&connection).unwrap();
        crate::create_project_in(&connection, "Spec project", "general", "").unwrap();
        let mut spec = generate_local(&request("1:1", 15, 1)).unwrap();
        spec.project.project_name = "Spec project".to_string();
        save_in(&connection, 1, &spec).unwrap();

        let mut reopened = get_in(&connection, 1).unwrap().unwrap();
        let original_product = reopened.product.clone();
        let original_format = reopened.video_format.clone();
        let original_timeline = reopened.timeline.clone();
        let original_composition = reopened.compositions[0].clone();
        reopened.storyboard[0].description = "Edited scene description.".to_string();
        reopened.compositions[0].callouts[0].text = "Edited callout text.".to_string();
        reopened.visual_direction.camera_behavior = CameraBehavior::PanLeft;
        reopened.visual_direction.palette_details.accent = "#C36F4A".to_string();
        save_in(&connection, 1, &reopened).unwrap();

        let reopened_again = get_in(&connection, 1).unwrap().unwrap();
        assert_eq!(
            reopened_again.storyboard[0].description,
            "Edited scene description."
        );
        assert_eq!(
            reopened_again.compositions[0].callouts[0].text,
            "Edited callout text."
        );
        assert_eq!(reopened_again.product, original_product);
        assert_eq!(reopened_again.video_format, original_format);
        assert_eq!(reopened_again.timeline, original_timeline);
        assert_eq!(
            reopened_again.compositions[0].analysis,
            original_composition.analysis
        );
        assert_eq!(
            reopened_again.compositions[0].selected_candidate_id,
            original_composition.selected_candidate_id
        );
        assert_eq!(
            reopened_again.compositions[0].callouts[0].anchor,
            original_composition.callouts[0].anchor
        );
        assert_eq!(
            reopened_again.visual_direction.camera_behavior,
            CameraBehavior::PanLeft
        );
        assert_eq!(
            reopened_again.visual_direction.palette_details.accent,
            "#C36F4A"
        );
    }

    #[test]
    fn provider_contract_retries_transient_errors_and_falls_back_locally() {
        let request = request("9:16", 15, 1);
        let provider = FixtureProvider {
            failures_before_success: 2,
            calls: Cell::new(0),
            response: None,
            failure: ProviderFailure {
                code: ProviderFailureCode::Unavailable,
                retryable: true,
            },
        };
        let result = generate_with_provider(Some(&provider), &request).unwrap();
        assert_eq!(provider.calls.get(), 2);
        assert_eq!(result.metadata.generation_source, "local");
        assert!(
            result
                .metadata
                .fallback_reason
                .unwrap()
                .contains("temporarily unavailable")
        );
    }

    #[test]
    fn provider_json_is_validated_and_quota_errors_are_not_retried() {
        let request = request("9:16", 15, 1);
        let local = generate_local(&request).unwrap();
        let provider = FixtureProvider {
            failures_before_success: 0,
            calls: Cell::new(0),
            response: Some(serde_json::to_string(&local).unwrap()),
            failure: ProviderFailure {
                code: ProviderFailureCode::QuotaExceeded,
                retryable: true,
            },
        };
        let result = generate_with_provider(Some(&provider), &request).unwrap();
        assert_eq!(
            result.metadata.generation_source, "provider",
            "{:?}",
            result.metadata.fallback_reason
        );
        assert_eq!(
            result.metadata.provider_id.as_deref(),
            Some("test-fixture-not-a-live-provider")
        );
        let quota = FixtureProvider {
            failures_before_success: 1,
            calls: Cell::new(0),
            response: None,
            failure: provider.failure,
        };
        let fallback = generate_with_provider(Some(&quota), &request).unwrap();
        assert_eq!(quota.calls.get(), 1);
        assert_eq!(fallback.metadata.generation_source, "local");
    }

    #[test]
    fn malformed_provider_output_falls_back_without_accepting_changed_product_facts() {
        let request = request("16:9", 30, 2);
        let malformed = FixtureProvider {
            failures_before_success: 0,
            calls: Cell::new(0),
            response: Some("{not-json".to_string()),
            failure: ProviderFailure {
                code: ProviderFailureCode::Unavailable,
                retryable: false,
            },
        };
        let fallback = generate_with_provider(Some(&malformed), &request).unwrap();
        assert_eq!(fallback.metadata.generation_source, "local");
        assert!(
            fallback
                .metadata
                .fallback_reason
                .as_deref()
                .unwrap()
                .contains("invalid structured JSON")
        );

        let mut changed_product = generate_local(&request).unwrap();
        changed_product.product.name = "Invented replacement".to_string();
        let altered = FixtureProvider {
            failures_before_success: 0,
            calls: Cell::new(0),
            response: Some(serde_json::to_string(&changed_product).unwrap()),
            failure: ProviderFailure {
                code: ProviderFailureCode::Unavailable,
                retryable: false,
            },
        };
        let fallback = generate_with_provider(Some(&altered), &request).unwrap();
        assert_eq!(fallback.metadata.generation_source, "local");
        assert_eq!(fallback.product.name, request.product.name);
    }

    #[test]
    fn callout_entrance_window_matches_displayed_frames_for_normal_late_and_short_scenes() {
        let normal = callout_entrance_window(120, 240, 149, 24);
        assert_eq!(normal, (149, 161));
        assert!((48..=72).contains(&(240 - 10 - normal.1)));

        let late = callout_entrance_window(120, 240, 220, 24);
        assert_eq!(late, (170, 182));
        assert_eq!(240 - 10 - late.1, 48);

        let short = callout_entrance_window(20, 30, 28, 24);
        assert_eq!(short, (20, 27));
        assert_eq!(30 - short.1, 3);
    }
}
