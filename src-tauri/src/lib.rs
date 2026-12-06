use base64::Engine;
use base64::engine::general_purpose::STANDARD as BASE64;
use rusqlite::{Connection, OptionalExtension, Row, params};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::collections::VecDeque;
use std::fs;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Emitter, Manager, State};
pub mod background_removal;
pub mod gemini_omni;
pub mod huggingface_wan22;
pub mod motion_graphics;
pub mod production_render;
pub mod production_specification;
pub mod creative_treatment;
pub mod smart_composition;
pub mod smart_timeline;
pub mod video_generation;
use video_generation::{
    GenerationJob, GenerationJobRequest, GenerationRequirements, OrchestratorConfig,
    VideoProviderRegistry,
};

struct ProjectStore(Mutex<Connection>);

#[derive(Clone, Default)]
struct RenderManager(Arc<Mutex<bool>>);

struct ActiveRender {
    active: Arc<Mutex<bool>>,
}

impl RenderManager {
    fn claim(&self) -> Result<ActiveRender, String> {
        let mut active = self
            .0
            .lock()
            .map_err(|error| format!("Render status is unavailable: {error}"))?;
        if *active {
            return Err("Another video render is already running. Wait for it to finish before starting a second render.".to_string());
        }
        *active = true;
        Ok(ActiveRender {
            active: Arc::clone(&self.0),
        })
    }
}

impl Drop for ActiveRender {
    fn drop(&mut self) {
        if let Ok(mut active) = self.active.lock() {
            *active = false;
        }
    }
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
struct AffiliateRenderResult {
    output_path: String,
    output_directory: String,
    width: u16,
    height: u16,
    fps: u16,
    duration_seconds: u32,
    has_audio: bool,
    created_at: u64,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
struct ProductionSpecificationRenderRecord {
    project_id: i64,
    specification_updated_at_unix_ms: u64,
    result: motion_graphics::MotionGraphicsRenderResult,
}

const PRODUCTION_RENDER_MANIFEST: &str = "production-render-result.json";

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct AffiliateRenderProgress {
    project_id: i64,
    phase: String,
    current_frame: u32,
    total_frames: u32,
    message: String,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct MotionGraphicsRenderProgress {
    phase: String,
    current_frame: u32,
    total_frames: u32,
    message: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct RenderDemoData {
    product_name: String,
    duration_seconds: u32,
    scenes: Vec<RenderDemoScene>,
    motion_mode: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct RenderDemoScene {
    duration: u16,
    image: String,
    title: String,
    on_screen_text: String,
    camera_movement: String,
    transition: String,
    style: String,
}

struct AudioRenderTrack {
    path: PathBuf,
    volume: u8,
    start_offset_ms: u32,
    fade_in_seconds: u16,
    fade_out_seconds: u16,
    source_duration_seconds: f64,
}

#[derive(Default)]
struct PreparedAudio {
    voice_over: Option<AudioRenderTrack>,
    music: Option<AudioRenderTrack>,
}

#[derive(Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
struct Project {
    id: i64,
    name: String,
    production_type: String,
    description: String,
    created_at: String,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
struct ProductBrief {
    product_name: String,
    category: String,
    description: String,
    price: String,
    features: String,
    target_audience: String,
    call_to_action: String,
    duration: u16,
    aspect_ratio: String,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
struct ProductPhoto {
    id: String,
    file_name: String,
    content_type: String,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
struct AffiliateAudioAsset {
    id: String,
    file_name: String,
    content_type: String,
    size_bytes: u64,
    #[serde(default)]
    duration_seconds: Option<u32>,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", default)]
struct AffiliateAudioSettings {
    voice_over: Option<AffiliateAudioAsset>,
    music: Option<AffiliateAudioAsset>,
    voice_over_volume: u8,
    music_volume: u8,
    voice_over_start_offset_ms: u32,
    music_start_offset_ms: u32,
    music_fade_in_seconds: u16,
    music_fade_out_seconds: u16,
}

impl Default for AffiliateAudioSettings {
    fn default() -> Self {
        Self {
            voice_over: None,
            music: None,
            voice_over_volume: 100,
            music_volume: 18,
            voice_over_start_offset_ms: 0,
            music_start_offset_ms: 0,
            music_fade_in_seconds: 0,
            music_fade_out_seconds: 0,
        }
    }
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
struct AdScript {
    hook: String,
    product_introduction: String,
    main_benefits: String,
    supporting_information: String,
    closing_cta: String,
    narration: String,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
struct StoryboardScene {
    id: String,
    title: String,
    duration: u16,
    image_id: Option<String>,
    visual_description: String,
    camera_movement: String,
    on_screen_text: String,
    narration: String,
    transition: String,
    #[serde(default)]
    style: String,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
struct AffiliateWorkflow {
    product: ProductBrief,
    photos: Vec<ProductPhoto>,
    script: Option<AdScript>,
    scenes: Vec<StoryboardScene>,
    #[serde(default)]
    audio: AffiliateAudioSettings,
    status: String,
    #[serde(default)]
    motion_mode: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ProductPhotoUpload {
    id: String,
    file_name: String,
    content_type: String,
    base64_data: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct AffiliateAudioUpload {
    id: String,
    kind: String,
    file_name: String,
    content_type: String,
    base64_data: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ProductionSpecificationImageUpload {
    image_id: String,
    content_type: String,
    base64_data: String,
}

fn project_from_row(row: &Row<'_>) -> rusqlite::Result<Project> {
    Ok(Project {
        id: row.get(0)?,
        name: row.get(1)?,
        production_type: row.get(2)?,
        description: row.get(3)?,
        created_at: row.get(4)?,
    })
}

fn initialize_schema(connection: &Connection) -> rusqlite::Result<()> {
    connection.execute_batch(
        "PRAGMA foreign_keys = ON;
         PRAGMA journal_mode = WAL;
         CREATE TABLE IF NOT EXISTS projects (
             id INTEGER PRIMARY KEY AUTOINCREMENT,
             name TEXT NOT NULL CHECK (length(trim(name)) BETWEEN 1 AND 80),
             production_type TEXT NOT NULL
                 CHECK (production_type IN ('general', 'documentary', 'affiliate')),
             description TEXT NOT NULL DEFAULT '',
             created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%d %H:%M:%S', 'now'))
         );
         CREATE TABLE IF NOT EXISTS affiliate_workflows (
             project_id INTEGER PRIMARY KEY REFERENCES projects(id) ON DELETE CASCADE,
             data_json TEXT NOT NULL,
             status TEXT NOT NULL CHECK (status IN ('product', 'script', 'storyboard', 'preview')),
             updated_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%d %H:%M:%S', 'now'))
         );
         CREATE TABLE IF NOT EXISTS affiliate_photos (
             id TEXT NOT NULL,
             project_id INTEGER NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
             file_name TEXT NOT NULL,
             content_type TEXT NOT NULL CHECK (content_type IN ('image/jpeg', 'image/png', 'image/webp')),
             relative_path TEXT NOT NULL,
             created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%d %H:%M:%S', 'now')),
             PRIMARY KEY (project_id, id)
         );
         CREATE TABLE IF NOT EXISTS affiliate_audio_assets (
             project_id INTEGER NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
             kind TEXT NOT NULL CHECK (kind IN ('voiceOver', 'music')),
             id TEXT NOT NULL,
             file_name TEXT NOT NULL,
             content_type TEXT NOT NULL CHECK (content_type IN ('audio/wav', 'audio/mpeg', 'audio/mp4', 'audio/aac')),
             size_bytes INTEGER NOT NULL CHECK (size_bytes BETWEEN 1 AND 52428800),
             relative_path TEXT NOT NULL,
             created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%d %H:%M:%S', 'now')),
             PRIMARY KEY (project_id, kind),
             UNIQUE (project_id, id)
         );
         CREATE TABLE IF NOT EXISTS video_generation_jobs (
             id INTEGER PRIMARY KEY AUTOINCREMENT,
             project_id INTEGER NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
             scene_id TEXT,
             request_json TEXT NOT NULL,
             provider_id TEXT NOT NULL,
             model_id TEXT NOT NULL,
             status TEXT NOT NULL CHECK (
                 status IN (
                     'draft', 'queued', 'submitting', 'processing', 'downloading',
                     'succeeded', 'failed', 'cancelled'
                 )
             ),
             progress INTEGER CHECK (progress BETWEEN 0 AND 100),
             provider_job_id TEXT,
             result_relative_path TEXT,
             result_metadata_json TEXT,
             error_code TEXT,
             error_message TEXT,
             retry_of_job_id INTEGER REFERENCES video_generation_jobs(id) ON DELETE SET NULL,
             estimated_cost_usd REAL,
             cost_currency TEXT,
             cost_approved INTEGER NOT NULL DEFAULT 0 CHECK (cost_approved IN (0, 1)),
             created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%d %H:%M:%S', 'now')),
             updated_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%d %H:%M:%S', 'now')),
             finished_at TEXT,
             UNIQUE (provider_id, provider_job_id)
         );
         CREATE INDEX IF NOT EXISTS idx_video_generation_jobs_project
             ON video_generation_jobs(project_id, id DESC);
         CREATE TABLE IF NOT EXISTS production_specifications (
             project_id INTEGER PRIMARY KEY REFERENCES projects(id) ON DELETE CASCADE,
             schema_version INTEGER NOT NULL,
             data_json TEXT NOT NULL,
             updated_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%d %H:%M:%S', 'now'))
         );
         CREATE TABLE IF NOT EXISTS creative_treatments (
             project_id INTEGER PRIMARY KEY REFERENCES projects(id) ON DELETE CASCADE,
             schema_version INTEGER NOT NULL,
             data_json TEXT NOT NULL,
             updated_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%d %H:%M:%S', 'now'))
         );
         ",
    )?;
    ensure_schema_column(connection, "estimated_cost_usd", "REAL")?;
    ensure_schema_column(connection, "cost_currency", "TEXT")?;
    ensure_schema_column(
        connection,
        "cost_approved",
        "INTEGER NOT NULL DEFAULT 0 CHECK (cost_approved IN (0, 1))",
    )?;
    connection.pragma_update(None, "user_version", 7)
}

fn ensure_schema_column(
    connection: &Connection,
    column_name: &str,
    definition: &str,
) -> rusqlite::Result<()> {
    let exists = {
        let mut statement = connection.prepare("PRAGMA table_info(video_generation_jobs)")?;
        let rows = statement.query_map([], |row| row.get::<_, String>(1))?;
        rows.collect::<Result<Vec<_>, _>>()?
            .iter()
            .any(|name| name == column_name)
    };
    if !exists {
        connection.execute_batch(&format!(
            "ALTER TABLE video_generation_jobs ADD COLUMN {column_name} {definition}"
        ))?;
    }
    Ok(())
}

fn photo_extension(content_type: &str) -> Option<&'static str> {
    match content_type {
        "image/jpeg" => Some("jpg"),
        "image/png" => Some("png"),
        "image/webp" => Some("webp"),
        _ => None,
    }
}

fn is_safe_id(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 64
        && value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
}

fn validate_workflow(workflow: &AffiliateWorkflow) -> Result<(), String> {
    let product = &workflow.product;
    if product.product_name.trim().is_empty() {
        return Err("Product name is required.".to_string());
    }
    if product.product_name.chars().count() > 80 {
        return Err("Product name must be 80 characters or fewer.".to_string());
    }
    if product.description.chars().count() > 1200
        || product.category.chars().count() > 120
        || product.price.chars().count() > 80
        || product.features.chars().count() > 2000
        || product.target_audience.chars().count() > 500
        || product.call_to_action.chars().count() > 300
    {
        return Err("One or more product brief fields exceed their allowed length.".to_string());
    }
    if !matches!(product.duration, 15 | 20 | 30 | 60) || product.aspect_ratio != "9:16" {
        return Err("Choose a supported video duration and the 9:16 aspect ratio.".to_string());
    }
    if !matches!(
        workflow.status.as_str(),
        "product" | "script" | "storyboard" | "preview"
    ) {
        return Err("Choose a supported workflow stage.".to_string());
    }
    if workflow.photos.len() > 10 {
        return Err("A project can contain at most 10 product photos.".to_string());
    }
    let mut photo_ids = HashSet::new();
    for photo in &workflow.photos {
        if !is_safe_id(&photo.id)
            || photo.file_name.is_empty()
            || photo.file_name.chars().count() > 200
            || photo_extension(&photo.content_type).is_none()
            || !photo_ids.insert(photo.id.as_str())
        {
            return Err("A product photo reference is invalid.".to_string());
        }
    }
    let audio = &workflow.audio;
    if audio.voice_over_volume > 100
        || audio.music_volume > 100
        || audio.voice_over_start_offset_ms > 600_000
        || audio.music_start_offset_ms > 600_000
        || audio.music_fade_in_seconds > 10
        || audio.music_fade_out_seconds > 10
    {
        return Err("One or more audio controls are outside the supported range.".to_string());
    }
    let mut audio_ids = HashSet::new();
    for asset in [audio.voice_over.as_ref(), audio.music.as_ref()]
        .into_iter()
        .flatten()
    {
        if !is_safe_id(&asset.id)
            || asset.file_name.is_empty()
            || asset.file_name.chars().count() > 200
            || asset.size_bytes == 0
            || asset.size_bytes > 50 * 1024 * 1024
            || asset
                .duration_seconds
                .is_some_and(|duration| duration == 0 || duration > 1200)
            || audio_extension(&asset.content_type).is_none()
            || !is_matching_audio_extension(&asset.file_name, &asset.content_type)
            || !audio_ids.insert(asset.id.as_str())
        {
            return Err("A voice-over or music reference is invalid.".to_string());
        }
    }
    if let Some(script) = &workflow.script {
        if [
            &script.hook,
            &script.product_introduction,
            &script.main_benefits,
            &script.supporting_information,
            &script.closing_cta,
            &script.narration,
        ]
        .iter()
        .any(|value| value.chars().count() > 3000)
        {
            return Err("A script section exceeds the 3,000 character limit.".to_string());
        }
    }
    if workflow.scenes.len() > 20 {
        return Err("A storyboard can contain at most 20 scenes.".to_string());
    }
    let mut scene_ids = HashSet::new();
    for scene in &workflow.scenes {
        if !is_safe_id(&scene.id)
            || !scene_ids.insert(scene.id.as_str())
            || scene.title.chars().count() > 120
            || !(1..=60).contains(&scene.duration)
            || !matches!(scene.camera_movement.as_str(), "zoom" | "pan" | "static")
            || !matches!(scene.transition.as_str(), "cut" | "fade" | "dissolve" | "slide" | "wipe" | "zoom" | "whip" | "glitch" | "spin" | "flash" | "iris" | "blur" | "drop")
            || scene.visual_description.chars().count() > 1200
            || scene.on_screen_text.chars().count() > 1200
            || scene.narration.chars().count() > 3000
            || scene
                .image_id
                .as_ref()
                .is_some_and(|image_id| !photo_ids.contains(image_id.as_str()))
        {
            return Err("A storyboard scene contains invalid data.".to_string());
        }
    }
    Ok(())
}

pub(crate) fn image_has_expected_format(bytes: &[u8], content_type: &str) -> bool {
    match content_type {
        "image/jpeg" => bytes.starts_with(&[0xff, 0xd8, 0xff]),
        "image/png" => bytes.starts_with(b"\x89PNG\r\n\x1a\n"),
        "image/webp" => bytes.len() >= 12 && bytes.starts_with(b"RIFF") && &bytes[8..12] == b"WEBP",
        _ => false,
    }
}

fn is_matching_image_extension(file_name: &str, content_type: &str) -> bool {
    let extension = file_name
        .rsplit('.')
        .next()
        .unwrap_or("")
        .to_ascii_lowercase();
    match content_type {
        "image/jpeg" => matches!(extension.as_str(), "jpg" | "jpeg"),
        "image/png" => extension == "png",
        "image/webp" => extension == "webp",
        _ => false,
    }
}

fn audio_extension(content_type: &str) -> Option<&'static str> {
    match content_type {
        "audio/wav" => Some("wav"),
        "audio/mpeg" => Some("mp3"),
        "audio/mp4" => Some("m4a"),
        "audio/aac" => Some("aac"),
        _ => None,
    }
}

fn is_matching_audio_extension(file_name: &str, content_type: &str) -> bool {
    let extension = file_name
        .rsplit('.')
        .next()
        .unwrap_or("")
        .to_ascii_lowercase();
    match content_type {
        "audio/wav" => extension == "wav",
        "audio/mpeg" => extension == "mp3",
        "audio/mp4" => extension == "m4a",
        "audio/aac" => extension == "aac",
        _ => false,
    }
}

fn audio_has_expected_format(bytes: &[u8], content_type: &str) -> bool {
    match content_type {
        "audio/wav" => bytes.len() >= 12 && bytes.starts_with(b"RIFF") && &bytes[8..12] == b"WAVE",
        "audio/mpeg" => {
            bytes.starts_with(b"ID3")
                || (bytes.len() >= 2 && bytes[0] == 0xff && bytes[1] & 0xe0 == 0xe0)
        }
        "audio/mp4" => bytes.len() >= 12 && &bytes[4..8] == b"ftyp",
        "audio/aac" => {
            bytes.starts_with(b"ID3")
                || (bytes.len() >= 2 && bytes[0] == 0xff && bytes[1] & 0xf6 == 0xf0)
        }
        _ => false,
    }
}

fn expected_audio_path(
    root: &Path,
    project_id: i64,
    kind: &str,
    asset: &AffiliateAudioAsset,
) -> Result<PathBuf, String> {
    if !matches!(kind, "voiceOver" | "music") {
        return Err("An audio asset type is invalid.".to_string());
    }
    let extension = audio_extension(&asset.content_type)
        .ok_or_else(|| "Unsupported voice-over or music format.".to_string())?;
    Ok(root
        .join("audio-assets")
        .join(project_id.to_string())
        .join(format!("{kind}-{}.{}", asset.id, extension)))
}

fn expected_photo_path(
    root: &Path,
    project_id: i64,
    photo: &ProductPhoto,
) -> Result<PathBuf, String> {
    let extension = photo_extension(&photo.content_type)
        .ok_or_else(|| "Unsupported product photo format.".to_string())?;
    Ok(root
        .join("product-images")
        .join(project_id.to_string())
        .join(format!("{}.{}", photo.id, extension)))
}

pub(crate) const MAX_PRODUCTION_IMAGE_BYTES: usize = 25 * 1024 * 1024;
pub(crate) const MAX_PRODUCTION_IMAGE_TOTAL_BYTES: usize = 100 * 1024 * 1024;

pub(crate) fn production_specification_image_path(
    root: &Path,
    project_id: i64,
    image: &production_specification::ProductImageReference,
) -> Result<PathBuf, String> {
    if project_id <= 0 || !is_safe_id(&image.id) {
        return Err("The production image reference is invalid.".to_string());
    }
    let extension = photo_extension(&image.content_type)
        .ok_or_else(|| "Unsupported production image format.".to_string())?;
    Ok(root
        .join("production-specification-images")
        .join(project_id.to_string())
        .join(format!("{}.{}", image.id, extension)))
}

fn save_production_specification_image_in(
    root: &Path,
    project_id: i64,
    image: &production_specification::ProductImageReference,
    bytes: &[u8],
) -> Result<(), String> {
    if bytes.is_empty() || bytes.len() > MAX_PRODUCTION_IMAGE_BYTES {
        return Err(format!(
            "“{}” must be no larger than 25 MB.",
            image.file_name
        ));
    }
    if !image_has_expected_format(bytes, &image.content_type) {
        return Err(format!(
            "“{}” is not a valid {} image.",
            image.file_name, image.content_type
        ));
    }
    let path = production_specification_image_path(root, project_id, image)?;
    let directory = path
        .parent()
        .ok_or_else(|| "Could not prepare local production image storage.".to_string())?;
    fs::create_dir_all(directory)
        .map_err(|error| format!("Could not prepare local production image storage: {error}"))?;
    let staged = directory.join(format!(".{}.pending", image.id));
    fs::write(&staged, bytes).map_err(|error| {
        let _ = fs::remove_file(&staged);
        format!(
            "Could not save product image “{}”: {error}",
            image.file_name
        )
    })?;
    if path.exists() {
        fs::remove_file(&path).map_err(|error| {
            let _ = fs::remove_file(&staged);
            format!(
                "Could not replace product image “{}”: {error}",
                image.file_name
            )
        })?;
    }
    fs::rename(&staged, &path).map_err(|error| {
        let _ = fs::remove_file(&staged);
        format!(
            "Could not finish saving product image “{}”: {error}",
            image.file_name
        )
    })
}

fn read_production_specification_image_in(
    root: &Path,
    project_id: i64,
    image: &production_specification::ProductImageReference,
) -> Result<Option<String>, String> {
    let path = production_specification_image_path(root, project_id, image)?;
    if !path.exists() {
        return Ok(None);
    }
    let bytes = fs::read(&path).map_err(|error| {
        format!(
            "Could not read product image “{}”: {error}",
            image.file_name
        )
    })?;
    if bytes.is_empty()
        || bytes.len() > MAX_PRODUCTION_IMAGE_BYTES
        || !image_has_expected_format(&bytes, &image.content_type)
    {
        return Err(format!(
            "Saved product image “{}” is damaged or exceeds 25 MB.",
            image.file_name
        ));
    }
    Ok(Some(BASE64.encode(bytes)))
}

fn save_affiliate_workflow_in(
    connection: &mut Connection,
    asset_root: &Path,
    project_id: i64,
    workflow: &AffiliateWorkflow,
    uploads: &[ProductPhotoUpload],
    audio_uploads: &[AffiliateAudioUpload],
) -> Result<AffiliateWorkflow, String> {
    validate_workflow(workflow)?;
    if uploads.len() > 10 {
        return Err("Upload at most 10 product photos.".to_string());
    }
    if audio_uploads.len() > 2 {
        return Err("Upload at most one voice-over and one music file.".to_string());
    }

    let referenced_ids: HashSet<&str> = workflow
        .photos
        .iter()
        .map(|photo| photo.id.as_str())
        .collect();
    let mut upload_ids = HashSet::new();
    let mut decoded_uploads = Vec::with_capacity(uploads.len());
    let mut total_bytes = 0usize;
    for upload in uploads {
        if !is_safe_id(&upload.id) || !referenced_ids.contains(upload.id.as_str()) {
            return Err(
                "An uploaded product photo is not referenced by this workflow.".to_string(),
            );
        }
        if !upload_ids.insert(upload.id.as_str()) {
            return Err("A product photo was uploaded more than once.".to_string());
        }
        if upload.file_name.is_empty()
            || upload.file_name.chars().count() > 200
            || !is_matching_image_extension(&upload.file_name, &upload.content_type)
            || photo_extension(&upload.content_type).is_none()
        {
            return Err("Use a JPG, JPEG, PNG, or WebP product photo.".to_string());
        }
        let bytes = BASE64
            .decode(&upload.base64_data)
            .map_err(|_| format!("Could not read the uploaded image “{}”.", upload.file_name))?;
        if bytes.is_empty() || bytes.len() > 8 * 1024 * 1024 {
            return Err(format!("“{}” must be smaller than 8 MB.", upload.file_name));
        }
        if !image_has_expected_format(&bytes, &upload.content_type) {
            return Err(format!(
                "“{}” is not a valid {} image.",
                upload.file_name, upload.content_type
            ));
        }
        total_bytes += bytes.len();
        if total_bytes > 40 * 1024 * 1024 {
            return Err("Keep total image uploads below 40 MB per save.".to_string());
        }
        decoded_uploads.push((upload, bytes));
    }

    let selected_audio = [
        ("voiceOver", workflow.audio.voice_over.as_ref()),
        ("music", workflow.audio.music.as_ref()),
    ];
    let mut decoded_audio_uploads = Vec::with_capacity(audio_uploads.len());
    let mut uploaded_audio_kinds = HashSet::new();
    let mut uploaded_audio_ids = HashSet::new();
    let mut audio_total_bytes = 0usize;
    for upload in audio_uploads {
        let selected = selected_audio
            .iter()
            .find(|(kind, asset)| *kind == upload.kind && asset.is_some())
            .and_then(|(_, asset)| *asset);
        if !matches!(upload.kind.as_str(), "voiceOver" | "music")
            || !is_safe_id(&upload.id)
            || selected.is_none_or(|asset| asset.id != upload.id)
        {
            return Err("An uploaded audio file is not selected in this workflow.".to_string());
        }
        if !uploaded_audio_kinds.insert(upload.kind.as_str())
            || !uploaded_audio_ids.insert(upload.id.as_str())
        {
            return Err("An audio file was uploaded more than once.".to_string());
        }
        if upload.file_name.is_empty()
            || upload.file_name.chars().count() > 200
            || audio_extension(&upload.content_type).is_none()
            || !is_matching_audio_extension(&upload.file_name, &upload.content_type)
        {
            return Err("Use a WAV, MP3, M4A, or AAC audio file.".to_string());
        }
        let asset = selected.expect("selected audio reference was validated");
        if asset.file_name != upload.file_name || asset.content_type != upload.content_type {
            return Err("The uploaded audio file does not match its saved reference.".to_string());
        }
        let bytes = BASE64
            .decode(&upload.base64_data)
            .map_err(|_| format!("Could not read the audio file “{}”.", upload.file_name))?;
        if bytes.is_empty() || bytes.len() > 50 * 1024 * 1024 {
            return Err(format!(
                "“{}” must be smaller than 50 MB.",
                upload.file_name
            ));
        }
        if bytes.len() as u64 != asset.size_bytes
            || !audio_has_expected_format(&bytes, &upload.content_type)
        {
            return Err(format!(
                "“{}” is not a valid {} audio file.",
                upload.file_name, upload.content_type
            ));
        }
        audio_total_bytes += bytes.len();
        if audio_total_bytes > 100 * 1024 * 1024 {
            return Err("Keep total audio uploads below 100 MB per save.".to_string());
        }
        decoded_audio_uploads.push((upload, bytes));
    }

    let project_type: Option<String> = connection
        .query_row(
            "SELECT production_type FROM projects WHERE id = ?1",
            [project_id],
            |row| row.get(0),
        )
        .optional()
        .map_err(|error| error.to_string())?;
    match project_type.as_deref() {
        Some("affiliate") => {}
        Some(_) => {
            return Err("This workflow can only be saved to an affiliate project.".to_string());
        }
        None => return Err("This project no longer exists.".to_string()),
    }

    let mut existing_ids = HashSet::new();
    {
        let mut statement = connection
            .prepare("SELECT id FROM affiliate_photos WHERE project_id = ?1")
            .map_err(|e| e.to_string())?;
        let ids = statement
            .query_map([project_id], |row| row.get::<_, String>(0))
            .map_err(|error| error.to_string())?;
        for id in ids {
            existing_ids.insert(id.map_err(|error| error.to_string())?);
        }
    }
    for photo in &workflow.photos {
        if !existing_ids.contains(&photo.id) && !upload_ids.contains(photo.id.as_str()) {
            return Err(format!(
                "Product photo “{}” is not saved on this device.",
                photo.file_name
            ));
        }
    }
    if decoded_uploads
        .iter()
        .any(|(upload, _)| existing_ids.contains(&upload.id))
    {
        return Err("A product photo ID is already in use.".to_string());
    }

    let mut existing_audio = std::collections::HashMap::new();
    {
        let mut statement = connection
            .prepare(
                "SELECT kind, id, file_name, content_type, size_bytes, relative_path
                 FROM affiliate_audio_assets WHERE project_id = ?1",
            )
            .map_err(|error| error.to_string())?;
        let rows = statement
            .query_map([project_id], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, String>(3)?,
                    row.get::<_, i64>(4)?,
                    row.get::<_, String>(5)?,
                ))
            })
            .map_err(|error| error.to_string())?;
        for row in rows {
            let (kind, id, file_name, content_type, size_bytes, relative_path) =
                row.map_err(|error| error.to_string())?;
            existing_audio.insert(
                kind,
                (id, file_name, content_type, size_bytes, relative_path),
            );
        }
    }
    for (kind, selected) in selected_audio {
        let stored = existing_audio.get(kind);
        match selected {
            Some(asset) if stored.is_some_and(|stored| stored.0 == asset.id) => {
                let stored = stored.expect("matching audio entry exists");
                if stored.1 != asset.file_name
                    || stored.2 != asset.content_type
                    || u64::try_from(stored.3).ok() != Some(asset.size_bytes)
                    || uploaded_audio_kinds.contains(kind)
                {
                    return Err(
                        "A saved audio reference does not match its stored file.".to_string()
                    );
                }
            }
            Some(asset) => {
                if !uploaded_audio_kinds.contains(kind)
                    || !uploaded_audio_ids.contains(asset.id.as_str())
                {
                    return Err(format!(
                        "Choose the {} file again; it is not saved on this device.",
                        if kind == "voiceOver" {
                            "voice-over"
                        } else {
                            "music"
                        }
                    ));
                }
                if existing_audio.values().any(|stored| stored.0 == asset.id) {
                    return Err("An audio file ID is already in use.".to_string());
                }
            }
            None if stored.is_some() => {}
            None => {}
        }
    }

    let image_directory = asset_root
        .join("product-images")
        .join(project_id.to_string());
    fs::create_dir_all(&image_directory)
        .map_err(|error| format!("Could not prepare local product photo storage: {error}"))?;

    let mut staged_paths = Vec::with_capacity(decoded_uploads.len());
    let mut final_paths = Vec::with_capacity(decoded_uploads.len());
    for (upload, bytes) in &decoded_uploads {
        let photo = workflow
            .photos
            .iter()
            .find(|photo| photo.id == upload.id)
            .expect("validated photo reference exists");
        let final_path = expected_photo_path(asset_root, project_id, photo)?;
        let staged_path = image_directory.join(format!(".{}.pending", upload.id));
        if final_path.exists() || staged_path.exists() {
            for path in &staged_paths {
                let _ = fs::remove_file(path);
            }
            return Err("A product photo file already exists; choose the image again.".to_string());
        }
        if let Err(error) = fs::write(&staged_path, bytes) {
            let _ = fs::remove_file(&staged_path);
            for path in &staged_paths {
                let _ = fs::remove_file(path);
            }
            return Err(format!(
                "Could not save product photo “{}”: {error}",
                upload.file_name
            ));
        }
        staged_paths.push(staged_path);
        final_paths.push(final_path);
    }

    let audio_directory = asset_root.join("audio-assets").join(project_id.to_string());
    if !decoded_audio_uploads.is_empty() {
        if let Err(error) = fs::create_dir_all(&audio_directory) {
            for path in &staged_paths {
                let _ = fs::remove_file(path);
            }
            return Err(format!("Could not prepare local audio storage: {error}"));
        }
    }
    let mut staged_audio_paths = Vec::with_capacity(decoded_audio_uploads.len());
    let mut final_audio_paths = Vec::with_capacity(decoded_audio_uploads.len());
    for (upload, bytes) in &decoded_audio_uploads {
        let asset = selected_audio
            .iter()
            .find(|(kind, _)| *kind == upload.kind)
            .and_then(|(_, asset)| *asset)
            .expect("validated audio reference exists");
        let final_path = match expected_audio_path(asset_root, project_id, &upload.kind, asset) {
            Ok(path) => path,
            Err(error) => {
                for path in staged_paths.iter().chain(staged_audio_paths.iter()) {
                    let _ = fs::remove_file(path);
                }
                return Err(error);
            }
        };
        let staged_path = audio_directory.join(format!(".{}-{}.pending", upload.kind, upload.id));
        if final_path.exists() || staged_path.exists() {
            for path in staged_paths.iter().chain(staged_audio_paths.iter()) {
                let _ = fs::remove_file(path);
            }
            return Err("An audio file already exists; choose the source file again.".to_string());
        }
        if let Err(error) = fs::write(&staged_path, bytes) {
            let _ = fs::remove_file(&staged_path);
            for path in staged_paths.iter().chain(staged_audio_paths.iter()) {
                let _ = fs::remove_file(path);
            }
            return Err(format!(
                "Could not save audio file “{}”: {error}",
                upload.file_name
            ));
        }
        staged_audio_paths.push(staged_path);
        final_audio_paths.push(final_path);
    }

    let result = (|| {
        let transaction = connection
            .transaction()
            .map_err(|error| error.to_string())?;
        let stored_type: Option<String> = transaction
            .query_row(
                "SELECT production_type FROM projects WHERE id = ?1",
                [project_id],
                |row| row.get(0),
            )
            .optional()
            .map_err(|error| error.to_string())?;
        if stored_type.as_deref() != Some("affiliate") {
            return Err("This affiliate project is no longer available.".to_string());
        }

        transaction
            .execute(
                "UPDATE projects SET name = ?1, description = ?2 WHERE id = ?3",
                params![
                    workflow.product.product_name.trim(),
                    workflow.product.description.trim(),
                    project_id
                ],
            )
            .map_err(|error| error.to_string())?;

        let mut old_paths = Vec::new();
        {
            let mut statement = transaction
                .prepare("SELECT id, relative_path FROM affiliate_photos WHERE project_id = ?1")
                .map_err(|error| error.to_string())?;
            let rows = statement
                .query_map([project_id], |row| {
                    Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
                })
                .map_err(|error| error.to_string())?;
            for row in rows {
                let (id, relative_path) = row.map_err(|error| error.to_string())?;
                if !referenced_ids.contains(id.as_str()) {
                    old_paths.push(relative_path);
                }
            }
        }
        let mut old_audio_paths = Vec::new();
        for (kind, (id, file_name, content_type, size_bytes, relative_path)) in &existing_audio {
            let selected_id = match kind.as_str() {
                "voiceOver" => workflow
                    .audio
                    .voice_over
                    .as_ref()
                    .map(|asset| asset.id.as_str()),
                "music" => workflow.audio.music.as_ref().map(|asset| asset.id.as_str()),
                _ => None,
            };
            if selected_id != Some(id.as_str()) {
                old_audio_paths.push((
                    kind.clone(),
                    id.clone(),
                    file_name.clone(),
                    content_type.clone(),
                    *size_bytes,
                    relative_path.clone(),
                ));
            }
        }

        let json = serde_json::to_string(workflow).map_err(|error| error.to_string())?;
        transaction
            .execute(
                "INSERT INTO affiliate_workflows (project_id, data_json, status)
                 VALUES (?1, ?2, ?3)
                 ON CONFLICT(project_id) DO UPDATE SET
                     data_json = excluded.data_json,
                     status = excluded.status,
                     updated_at = strftime('%Y-%m-%d %H:%M:%S', 'now')",
                params![project_id, json, workflow.status],
            )
            .map_err(|error| error.to_string())?;

        for id in &existing_ids {
            if !referenced_ids.contains(id.as_str()) {
                transaction
                    .execute(
                        "DELETE FROM affiliate_photos WHERE project_id = ?1 AND id = ?2",
                        params![project_id, id],
                    )
                    .map_err(|error| error.to_string())?;
            }
        }
        for kind in ["voiceOver", "music"] {
            let selected_id = match kind {
                "voiceOver" => workflow
                    .audio
                    .voice_over
                    .as_ref()
                    .map(|asset| asset.id.as_str()),
                "music" => workflow.audio.music.as_ref().map(|asset| asset.id.as_str()),
                _ => None,
            };
            match selected_id {
                Some(id) => {
                    transaction
                        .execute(
                            "DELETE FROM affiliate_audio_assets
                             WHERE project_id = ?1 AND kind = ?2 AND id != ?3",
                            params![project_id, kind, id],
                        )
                        .map_err(|error| error.to_string())?;
                }
                None => {
                    transaction
                        .execute(
                            "DELETE FROM affiliate_audio_assets
                             WHERE project_id = ?1 AND kind = ?2",
                            params![project_id, kind],
                        )
                        .map_err(|error| error.to_string())?;
                }
            }
        }
        for (index, (upload, _)) in decoded_uploads.iter().enumerate() {
            let photo = workflow
                .photos
                .iter()
                .find(|photo| photo.id == upload.id)
                .ok_or_else(|| "A product photo reference is missing.".to_string())?;
            let relative_path = format!(
                "product-images/{}/{}.{}",
                project_id,
                photo.id,
                photo_extension(&photo.content_type)
                    .ok_or_else(|| "Unsupported product photo format.".to_string())?
            );
            transaction
                .execute(
                    "INSERT INTO affiliate_photos (id, project_id, file_name, content_type, relative_path)
                     VALUES (?1, ?2, ?3, ?4, ?5)",
                    params![photo.id, project_id, photo.file_name, photo.content_type, relative_path],
                )
                .map_err(|error| error.to_string())?;
            fs::rename(&staged_paths[index], &final_paths[index])
                .map_err(|error| format!("Could not finish saving product photo: {error}"))?;
        }
        for (index, (upload, _)) in decoded_audio_uploads.iter().enumerate() {
            let asset = selected_audio
                .iter()
                .find(|(kind, _)| *kind == upload.kind)
                .and_then(|(_, asset)| *asset)
                .ok_or_else(|| "An audio file reference is missing.".to_string())?;
            let relative_path = format!(
                "audio-assets/{}/{}-{}.{}",
                project_id,
                upload.kind,
                asset.id,
                audio_extension(&asset.content_type)
                    .ok_or_else(|| "Unsupported audio format.".to_string())?
            );
            transaction
                .execute(
                    "INSERT INTO affiliate_audio_assets
                     (project_id, kind, id, file_name, content_type, size_bytes, relative_path)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                    params![
                        project_id,
                        upload.kind,
                        asset.id,
                        asset.file_name,
                        asset.content_type,
                        asset.size_bytes,
                        relative_path
                    ],
                )
                .map_err(|error| error.to_string())?;
            fs::rename(&staged_audio_paths[index], &final_audio_paths[index])
                .map_err(|error| format!("Could not finish saving audio file: {error}"))?;
        }
        transaction.commit().map_err(|error| error.to_string())?;
        Ok((old_paths, old_audio_paths))
    })();

    match result {
        Ok((old_paths, old_audio_paths)) => {
            for path in &staged_paths {
                if path.exists() {
                    fs::remove_file(path).map_err(|error| {
                        format!("Could not clean up temporary product photo: {error}")
                    })?;
                }
            }
            for path in &staged_audio_paths {
                if path.exists() {
                    fs::remove_file(path).map_err(|error| {
                        format!("Could not clean up temporary audio file: {error}")
                    })?;
                }
            }
            for path in old_paths {
                let parts: Vec<_> = Path::new(&path).components().collect();
                let expected_project_directory = project_id.to_string();
                if parts.len() != 3
                    || parts[0].as_os_str() != "product-images"
                    || parts[1].as_os_str().to_str() != Some(expected_project_directory.as_str())
                {
                    return Err("An old product photo reference is invalid.".to_string());
                }
                let old_file = asset_root.join(Path::new(&path));
                if old_file.exists() {
                    fs::remove_file(old_file).map_err(|error| {
                        format!("Could not remove an unused product photo: {error}")
                    })?;
                }
            }
            for (kind, id, file_name, content_type, size_bytes, relative_path) in old_audio_paths {
                let expected_relative = Path::new("audio-assets")
                    .join(project_id.to_string())
                    .join(format!(
                        "{kind}-{id}.{}",
                        audio_extension(&content_type)
                            .ok_or_else(|| "An old audio reference is invalid.".to_string())?
                    ));
                if Path::new(&relative_path) != expected_relative
                    || !is_matching_audio_extension(&file_name, &content_type)
                    || size_bytes <= 0
                {
                    return Err("An old audio file reference is invalid.".to_string());
                }
                let old_file = asset_root.join(expected_relative);
                if old_file.exists() {
                    fs::remove_file(old_file).map_err(|error| {
                        format!("Could not remove replaced audio copy: {error}")
                    })?;
                }
            }
            Ok(workflow.clone())
        }
        Err(error) => {
            for path in staged_paths
                .iter()
                .chain(final_paths.iter())
                .chain(staged_audio_paths.iter())
                .chain(final_audio_paths.iter())
            {
                if path.exists() {
                    let _ = fs::remove_file(path);
                }
            }
            Err(error)
        }
    }
}

fn get_affiliate_workflow_in(
    connection: &Connection,
    project_id: i64,
) -> Result<Option<AffiliateWorkflow>, String> {
    let project_type: Option<String> = connection
        .query_row(
            "SELECT production_type FROM projects WHERE id = ?1",
            [project_id],
            |row| row.get(0),
        )
        .optional()
        .map_err(|error| error.to_string())?;
    if project_type.as_deref() != Some("affiliate") {
        return Err("This affiliate project is no longer available.".to_string());
    }
    let json: Option<String> = connection
        .query_row(
            "SELECT data_json FROM affiliate_workflows WHERE project_id = ?1",
            [project_id],
            |row| row.get(0),
        )
        .optional()
        .map_err(|error| error.to_string())?;
    json.map(|data| {
        let workflow: AffiliateWorkflow = serde_json::from_str(&data)
            .map_err(|error| format!("Could not read saved workflow: {error}"))?;
        validate_workflow(&workflow)?;
        Ok(workflow)
    })
    .transpose()
}

fn read_affiliate_photo_bytes_in(
    connection: &Connection,
    asset_root: &Path,
    project_id: i64,
    image_id: &str,
) -> Result<(Vec<u8>, String), String> {
    let workflow = get_affiliate_workflow_in(connection, project_id)?
        .ok_or_else(|| "Save the product brief before opening its photos.".to_string())?;
    let photo = workflow
        .photos
        .iter()
        .find(|photo| photo.id == image_id)
        .ok_or_else(|| "This product photo is no longer part of the project.".to_string())?;
    let relative_path: String = connection
        .query_row(
            "SELECT relative_path FROM affiliate_photos WHERE project_id = ?1 AND id = ?2",
            params![project_id, image_id],
            |row| row.get(0),
        )
        .map_err(|error| format!("Could not find saved product photo: {error}"))?;
    let expected = expected_photo_path(asset_root, project_id, photo)?;
    let expected_relative = Path::new("product-images")
        .join(project_id.to_string())
        .join(format!(
            "{}.{}",
            photo.id,
            photo_extension(&photo.content_type).expect("validated photo format")
        ));
    if Path::new(&relative_path) != expected_relative {
        return Err("The saved product photo path is invalid.".to_string());
    }
    let bytes =
        fs::read(expected).map_err(|error| format!("Could not read product photo: {error}"))?;
    if !image_has_expected_format(&bytes, &photo.content_type) {
        return Err(format!(
            "Saved product photo “{}” is damaged.",
            photo.file_name
        ));
    }
    Ok((bytes, photo.content_type.clone()))
}

fn read_affiliate_photo_in(
    connection: &Connection,
    asset_root: &Path,
    project_id: i64,
    image_id: &str,
) -> Result<String, String> {
    let (bytes, content_type) =
        read_affiliate_photo_bytes_in(connection, asset_root, project_id, image_id)?;
    Ok(format!(
        "data:{};base64,{}",
        content_type,
        BASE64.encode(bytes)
    ))
}

/// Detects the content type of raw image bytes from their magic
/// header, for photos that arrive outside the saved-photo registry
/// (e.g. a staged upload that has not been saved yet).
fn sniff_image_content_type(bytes: &[u8]) -> Option<&'static str> {
    ["image/jpeg", "image/png", "image/webp"]
        .into_iter()
        .find(|content_type| image_has_expected_format(bytes, content_type))
}

fn registered_audio_path_in(
    connection: &Connection,
    asset_root: &Path,
    project_id: i64,
    kind: &str,
    asset: &AffiliateAudioAsset,
) -> Result<PathBuf, String> {
    let (file_name, content_type, size_bytes, relative_path): (String, String, i64, String) =
        connection
            .query_row(
                "SELECT file_name, content_type, size_bytes, relative_path
                 FROM affiliate_audio_assets WHERE project_id = ?1 AND kind = ?2 AND id = ?3",
                params![project_id, kind, asset.id],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
            )
            .map_err(|error| {
                format!(
                    "Could not find saved audio file “{}”: {error}",
                    asset.file_name
                )
            })?;
    let expected = expected_audio_path(asset_root, project_id, kind, asset)?;
    let expected_relative = Path::new("audio-assets")
        .join(project_id.to_string())
        .join(format!(
            "{kind}-{}.{}",
            asset.id,
            audio_extension(&asset.content_type).expect("validated audio format")
        ));
    if Path::new(&relative_path) != expected_relative
        || file_name != asset.file_name
        || content_type != asset.content_type
        || u64::try_from(size_bytes).ok() != Some(asset.size_bytes)
    {
        return Err("The saved audio file reference is invalid.".to_string());
    }
    let metadata = fs::metadata(&expected)
        .map_err(|error| format!("Could not find audio file “{}”: {error}", asset.file_name))?;
    if metadata.len() != asset.size_bytes || metadata.len() > 50 * 1024 * 1024 {
        return Err(format!(
            "The saved audio file “{}” is missing or damaged.",
            asset.file_name
        ));
    }
    let bytes = fs::read(&expected)
        .map_err(|error| format!("Could not read audio file “{}”: {error}", asset.file_name))?;
    if !audio_has_expected_format(&bytes, &asset.content_type) {
        return Err(format!(
            "The saved audio file “{}” is damaged.",
            asset.file_name
        ));
    }
    Ok(expected)
}

fn prepare_audio_track(
    app_data: &Path,
    project_id: i64,
    kind: &str,
    asset: &AffiliateAudioAsset,
    source: &(PathBuf, f64),
    assets_directory: &Path,
    volume: u8,
    start_offset_ms: u32,
    fade_in_seconds: u16,
    fade_out_seconds: u16,
) -> Result<AudioRenderTrack, String> {
    let expected_source = expected_audio_path(app_data, project_id, kind, asset)?;
    if source.0 != expected_source {
        return Err("The selected audio file path is invalid.".to_string());
    }
    let extension = audio_extension(&asset.content_type)
        .ok_or_else(|| "A selected audio file has an unsupported format.".to_string())?;
    let destination = assets_directory.join(format!("audio-{kind}.{extension}"));
    fs::copy(&source.0, &destination).map_err(|error| {
        format!(
            "Could not copy audio file “{}” for rendering: {error}",
            asset.file_name
        )
    })?;
    Ok(AudioRenderTrack {
        path: destination,
        volume,
        start_offset_ms,
        fade_in_seconds,
        fade_out_seconds,
        source_duration_seconds: source.1,
    })
}

fn prepare_render_job(
    app_data: &Path,
    project_id: i64,
    workflow: &AffiliateWorkflow,
    audio_sources: &std::collections::HashMap<String, (PathBuf, f64)>,
) -> Result<(PathBuf, u32, PreparedAudio), String> {
    validate_workflow(workflow)?;
    if project_id <= 0 {
        return Err("This affiliate project has an invalid ID.".to_string());
    }
    if workflow.scenes.is_empty() {
        return Err("Add at least one storyboard scene before rendering.".to_string());
    }

    let mut duration_seconds = 0u32;
    let mut selected_photos = HashSet::new();
    for scene in &workflow.scenes {
        duration_seconds = duration_seconds
            .checked_add(u32::from(scene.duration))
            .ok_or_else(|| "Storyboard duration is too long to render.".to_string())?;
        let image_id = scene.image_id.as_ref().ok_or_else(|| {
            format!(
                "Select a product photo for “{}” before rendering.",
                scene.title
            )
        })?;
        selected_photos.insert(image_id.as_str());
    }
    if duration_seconds == 0 || duration_seconds > 1200 {
        return Err("Storyboard duration must be between 1 second and 20 minutes.".to_string());
    }

    let mut photo_sources = std::collections::HashMap::new();
    for photo in &workflow.photos {
        if !selected_photos.contains(photo.id.as_str()) {
            continue;
        }
        let source = expected_photo_path(app_data, project_id, photo)?;
        let metadata = fs::metadata(&source).map_err(|error| {
            format!(
                "Could not find product photo “{}”: {error}",
                photo.file_name
            )
        })?;
        if metadata.len() > 8 * 1024 * 1024 {
            return Err(format!(
                "Product photo “{}” is larger than 8 MB.",
                photo.file_name
            ));
        }
        let bytes = fs::read(&source).map_err(|error| {
            format!(
                "Could not read product photo “{}”: {error}",
                photo.file_name
            )
        })?;
        if !image_has_expected_format(&bytes, &photo.content_type) {
            return Err(format!("Product photo “{}” is damaged.", photo.file_name));
        }
        photo_sources.insert(photo.id.clone(), (source, photo.clone()));
    }

    let created_at = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|error| format!("Could not determine render time: {error}"))?
        .as_millis();
    let render_root = app_data
        .join("affiliate-renders")
        .join(project_id.to_string());
    fs::create_dir_all(&render_root)
        .map_err(|error| format!("Could not prepare the project render folder: {error}"))?;
    let render_directory = render_root.join(format!("render-{created_at}"));
    fs::create_dir(&render_directory)
        .map_err(|error| format!("Could not create a render job folder: {error}"))?;
    let prepared = (|| {
        let assets_directory = render_directory.join("assets");
        fs::create_dir(&assets_directory)
            .map_err(|error| format!("Could not prepare render assets: {error}"))?;

        let mut copied_assets: std::collections::HashMap<String, String> =
            std::collections::HashMap::new();
        let mut render_scenes = Vec::with_capacity(workflow.scenes.len());
        for scene in &workflow.scenes {
            let image_id = scene.image_id.as_ref().ok_or_else(|| {
                format!(
                    "Select a product photo for “{}” before rendering.",
                    scene.title
                )
            })?;
            let (source, photo) = photo_sources.get(image_id).ok_or_else(|| {
                format!(
                    "The selected product photo for “{}” is unavailable.",
                    scene.title
                )
            })?;
            let asset_path = if let Some(path) = copied_assets.get(image_id) {
                path.clone()
            } else {
                let extension = photo_extension(&photo.content_type).ok_or_else(|| {
                    "A selected product photo has an unsupported format.".to_string()
                })?;
                let file_name = format!("photo-{}.{}", photo.id, extension);
                let relative_path = format!("assets/{file_name}");
                fs::copy(source, assets_directory.join(file_name)).map_err(|error| {
                    format!(
                        "Could not copy product photo “{}”: {error}",
                        photo.file_name
                    )
                })?;
                copied_assets.insert(image_id.clone(), relative_path.clone());
                relative_path
            };
            render_scenes.push(RenderDemoScene {
                duration: scene.duration,
                image: asset_path,
                title: scene.title.clone(),
                on_screen_text: scene.on_screen_text.clone(),
                camera_movement: scene.camera_movement.clone(),
                transition: scene.transition.clone(),
                style: match scene.style.as_str() {
                    "hook" | "feature" | "endcard" => scene.style.clone(),
                    _ => "standard".to_string(),
                },
            });
        }

        let mut prepared_audio = PreparedAudio::default();
        if let Some(asset) = workflow.audio.voice_over.as_ref() {
            let source = audio_sources.get("voiceOver").ok_or_else(|| {
                format!("The saved voice-over “{}” is unavailable.", asset.file_name)
            })?;
            prepared_audio.voice_over = Some(prepare_audio_track(
                app_data,
                project_id,
                "voiceOver",
                asset,
                source,
                &assets_directory,
                workflow.audio.voice_over_volume,
                workflow.audio.voice_over_start_offset_ms,
                0,
                0,
            )?);
        }
        if let Some(asset) = workflow.audio.music.as_ref() {
            let source = audio_sources.get("music").ok_or_else(|| {
                format!("The saved music file “{}” is unavailable.", asset.file_name)
            })?;
            prepared_audio.music = Some(prepare_audio_track(
                app_data,
                project_id,
                "music",
                asset,
                source,
                &assets_directory,
                workflow.audio.music_volume,
                workflow.audio.music_start_offset_ms,
                workflow.audio.music_fade_in_seconds,
                workflow.audio.music_fade_out_seconds,
            )?);
        }

        // Motion-graphic modes (see MOTION_MODES in render-demo.html) render
        // the product as a floating object; anything unknown falls back to
        // the classic full-frame photo renderer.
        const MOTION_MODES: [&str; 20] = [
            "pastel-pop", "biru-segar", "pink-manis", "kuning-ceria",
            "mint-tenang", "lavender-lembut", "senja-oranye", "mono-elegan",
            "neon-malam", "krim-vintage", "merah-berani", "awan-lembut",
            "permen", "tropis", "emas-premium", "putih-bersih", "fajar",
            "elektrik", "stroberi", "kopi-susu",
        ];
        let motion_mode = if MOTION_MODES.contains(&workflow.motion_mode.as_str()) {
            workflow.motion_mode.clone()
        } else {
            "classic".to_string()
        };
        if motion_mode != "classic" && !(15..=25).contains(&duration_seconds) {
            return Err(
                "Motion graphic videos must total 15-25 seconds. Adjust the storyboard duration before rendering."
                    .to_string(),
            );
        }

        let data = RenderDemoData {
            product_name: workflow.product.product_name.clone(),
            duration_seconds,
            scenes: render_scenes,
            motion_mode,
        };
        let data_json = serde_json::to_vec_pretty(&data)
            .map_err(|error| format!("Could not prepare render data: {error}"))?;
        fs::write(render_directory.join("render.json"), data_json)
            .map_err(|error| format!("Could not save render data: {error}"))?;
        fs::write(
            render_directory.join("index.html"),
            include_str!("render-demo.html"),
        )
        .map_err(|error| format!("Could not prepare the renderer page: {error}"))?;

        Ok((duration_seconds * 24, prepared_audio))
    })();
    match prepared {
        Ok((total_frames, audio)) => Ok((render_directory, total_frames, audio)),
        Err(error) => {
            if render_directory.exists() {
                fs::remove_dir_all(&render_directory).map_err(|cleanup_error| {
                    format!("{error}; could not clean the failed render job: {cleanup_error}")
                })?;
            }
            Err(error)
        }
    }
}

fn emit_render_progress(
    app: &AppHandle,
    project_id: i64,
    phase: &str,
    current_frame: u32,
    total_frames: u32,
    message: impl Into<String>,
) {
    let progress = AffiliateRenderProgress {
        project_id,
        phase: phase.to_string(),
        current_frame,
        total_frames,
        message: message.into(),
    };
    if let Err(error) = app.emit("affiliate-render-progress", progress) {
        eprintln!("Could not notify the UI about render progress: {error}");
    }
}

fn emit_motion_graphics_progress(
    app: &AppHandle,
    phase: &str,
    current_frame: u32,
    total_frames: u32,
    message: impl Into<String>,
) {
    let progress = MotionGraphicsRenderProgress {
        phase: phase.to_string(),
        current_frame,
        total_frames,
        message: message.into(),
    };
    if let Err(error) = app.emit("motion-graphics-render-progress", progress) {
        eprintln!("Could not notify the UI about motion graphics progress: {error}");
    }
}

fn parse_renderer_progress(line: &str) -> Option<(u32, u32)> {
    let frame_data = line.split_whitespace().nth(1)?;
    let (current, total) = frame_data.split_once('/')?;
    let current = current.parse().ok()?;
    let total = total.parse().ok()?;
    (total > 0 && current <= total).then_some((current, total))
}

fn validate_renderer_paths(
    engine_path: &str,
    ffmpeg_directory: &str,
) -> Result<(PathBuf, Option<std::ffi::OsString>), String> {
    validate_renderer_paths_with_runtime(engine_path, ffmpeg_directory, true)
}

fn validate_production_renderer_paths(
    engine_path: &str,
    ffmpeg_directory: &str,
    fallback_root: &Path,
    require_engine_playwright: bool,
) -> Result<(PathBuf, Option<std::ffi::OsString>), String> {
    if require_engine_playwright {
        validate_renderer_paths_with_runtime(engine_path, ffmpeg_directory, true)
    } else {
        Ok((
            fallback_root.to_path_buf(),
            configured_ffmpeg_search_path(ffmpeg_directory)?,
        ))
    }
}

fn validate_renderer_paths_with_runtime(
    engine_path: &str,
    ffmpeg_directory: &str,
    require_engine_playwright: bool,
) -> Result<(PathBuf, Option<std::ffi::OsString>), String> {
    let engine_path = engine_path.trim();
    if engine_path.is_empty() {
        return Err(
            "Configure the Lemo-Opuscar folder in Settings → Cinematic Engine. It must contain core/render/video.mjs."
                .to_string(),
        );
    }
    let engine_root = PathBuf::from(engine_path)
        .canonicalize()
        .map_err(|error| format!("Could not open the configured Lemo-Opuscar folder: {error}"))?;
    let mut required_paths = vec![engine_root.join("core").join("render").join("video.mjs")];
    if require_engine_playwright {
        required_paths.push(
            engine_root
                .join("node_modules")
                .join("playwright-core")
                .join("package.json"),
        );
    }
    for required in required_paths {
        if !required.is_file() {
            return Err(if require_engine_playwright {
                format!(
                    "The configured engine is missing {}. Point Settings → Cinematic Engine to the installed Lemo-Opuscar repository, then install its Node dependencies and matching Chromium headless shell.",
                    required.display()
                )
            } else {
                format!(
                    "The configured Lemo-Opuscar folder is missing {}. Choose the installed repository that contains core/render/video.mjs.",
                    required.display()
                )
            });
        }
    }

    Ok((engine_root, configured_ffmpeg_search_path(ffmpeg_directory)?))
}

fn configured_ffmpeg_search_path(
    ffmpeg_directory: &str,
) -> Result<Option<std::ffi::OsString>, String> {
    let ffmpeg_directory = ffmpeg_directory.trim();
    if ffmpeg_directory.is_empty() {
        return Ok(None);
    }
    let ffmpeg_directory = PathBuf::from(ffmpeg_directory)
        .canonicalize()
        .map_err(|error| format!("Could not open the configured FFmpeg folder: {error}"))?;
    let ffmpeg_executable = ffmpeg_directory.join(if cfg!(windows) {
        "ffmpeg.exe"
    } else {
        "ffmpeg"
    });
    if !ffmpeg_executable.is_file() {
        return Err(format!(
            "Could not find ffmpeg in {}. Configure the folder that contains ffmpeg.exe, or leave this setting blank if FFmpeg 7+ with libx264 is already on PATH.",
            ffmpeg_directory.display()
        ));
    }

    let current_path = std::env::var_os("PATH").unwrap_or_default();
    let mut paths = vec![ffmpeg_directory];
    paths.extend(std::env::split_paths(&current_path));
    let path = std::env::join_paths(paths)
        .map_err(|error| format!("Could not prepare the FFmpeg search path: {error}"))?;
    Ok(Some(path))
}

fn verify_renderer_dependencies(
    engine_root: &Path,
    path: Option<&std::ffi::OsStr>,
    require_audio: bool,
) -> Result<(), String> {
    let playwright_package = engine_root
        .join("node_modules")
        .join("playwright-core")
        .join("package.json");
    verify_renderer_dependencies_with_package(path, require_audio, &playwright_package)
}

fn verify_production_renderer_dependencies(
    path: Option<&std::ffi::OsStr>,
    require_audio: bool,
    playwright_package: &Path,
) -> Result<(), String> {
    verify_renderer_dependencies_with_package(path, require_audio, playwright_package)
}

fn verify_renderer_dependencies_with_package(
    path: Option<&std::ffi::OsStr>,
    require_audio: bool,
    playwright_package: &Path,
) -> Result<(), String> {
    let mut node = Command::new("node");
    node.arg("--version");
    if let Some(path) = path {
        node.env("PATH", path);
    }
    let node_output = node.output().map_err(|error| {
        format!("Node.js 20 or newer is required to run the renderer. Install Node.js and add node.exe to PATH: {error}")
    })?;
    if !node_output.status.success() {
        return Err(
            "Could not run Node.js. Install Node.js 20 or newer and add node.exe to PATH."
                .to_string(),
        );
    }
    let version = String::from_utf8_lossy(&node_output.stdout);
    let major = version
        .trim()
        .trim_start_matches('v')
        .split('.')
        .next()
        .and_then(|part| part.parse::<u32>().ok())
        .ok_or_else(|| format!("Could not read the Node.js version: {}", version.trim()))?;
    if major < 20 {
        return Err(format!(
            "The renderer requires Node.js 20 or newer; found {}.",
            version.trim()
        ));
    }
    if !playwright_package.is_file() {
        return Err(format!(
            "The required Playwright Core package is missing at {}.",
            playwright_package.display()
        ));
    }

    let mut ffmpeg = Command::new("ffmpeg");
    ffmpeg.arg("-version");
    if let Some(path) = path {
        ffmpeg.env("PATH", path);
    }
    let output = ffmpeg.output().map_err(|error| {
        format!("FFmpeg 7+ with libx264 is required. Add its bin folder to PATH or configure it in Settings → Cinematic Engine: {error}")
    })?;
    if !output.status.success() {
        return Err("FFmpeg could not start. Configure a folder containing ffmpeg.exe or add FFmpeg 7+ to PATH.".to_string());
    }
    let version = String::from_utf8_lossy(&output.stdout);
    let major = version
        .lines()
        .next()
        .and_then(|line| line.split_whitespace().nth(2))
        .map(|part| part.trim_start_matches('n'))
        .and_then(|part| part.split('.').next())
        .and_then(|part| part.parse::<u32>().ok())
        .ok_or_else(|| "Could not verify the FFmpeg version.".to_string())?;
    if major < 7 {
        return Err(format!(
            "The renderer requires FFmpeg 7 or newer; found version {major}."
        ));
    }

    let mut encoders = Command::new("ffmpeg");
    encoders.args(["-hide_banner", "-encoders"]);
    if let Some(path) = path {
        encoders.env("PATH", path);
    }
    let output = encoders
        .output()
        .map_err(|error| format!("Could not inspect FFmpeg encoders: {error}"))?;
    let encoder_list = format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    if !output.status.success() || !encoder_list.contains("libx264") {
        return Err(
            "This FFmpeg build does not provide libx264, which is required for H.264 MP4 output."
                .to_string(),
        );
    }
    if require_audio {
        if !encoder_list
            .lines()
            .any(|line| line.split_whitespace().nth(1) == Some("aac"))
        {
            return Err(
                "This FFmpeg build does not provide the AAC audio encoder required for audio output."
                    .to_string(),
            );
        }
        let mut probe = Command::new("ffprobe");
        probe.arg("-version");
        if let Some(path) = path {
            probe.env("PATH", path);
        }
        let output = probe.output().map_err(|error| {
            format!("FFprobe is required to validate audio files. Install FFmpeg with ffprobe.exe: {error}")
        })?;
        if !output.status.success() {
            return Err(
                "FFprobe is required to validate audio files. Install FFmpeg with ffprobe.exe."
                    .to_string(),
            );
        }
    }
    Ok(())
}

fn ffprobe_json(file: &Path, path: Option<&std::ffi::OsStr>) -> Result<serde_json::Value, String> {
    let mut probe = Command::new("ffprobe");
    probe
        .args([
            "-v",
            "error",
            "-show_entries",
            "stream=codec_type,codec_name,width,height,avg_frame_rate,duration",
            "-show_entries",
            "format=duration",
            "-of",
            "json",
        ])
        .arg(file);
    if let Some(path) = path {
        probe.env("PATH", path);
    }
    let output = probe.output().map_err(|error| {
        format!(
            "Could not start FFprobe to validate audio: {error}. Install FFmpeg with ffprobe.exe."
        )
    })?;
    if !output.status.success() {
        let detail = String::from_utf8_lossy(&output.stderr);
        return Err(format!(
            "FFprobe could not inspect {}: {}",
            file.display(),
            detail.trim()
        ));
    }
    serde_json::from_slice(&output.stdout)
        .map_err(|error| format!("FFprobe returned invalid media details: {error}"))
}

fn media_duration_seconds(value: &serde_json::Value) -> Option<f64> {
    value
        .as_str()
        .and_then(|duration| duration.parse::<f64>().ok())
        .or_else(|| value.as_f64())
        .filter(|duration| duration.is_finite() && *duration > 0.0)
}

fn probe_audio_duration(file: &Path, path: Option<&std::ffi::OsStr>) -> Result<f64, String> {
    let media = ffprobe_json(file, path)?;
    let streams = media["streams"]
        .as_array()
        .ok_or_else(|| format!("FFprobe found no audio stream in {}.", file.display()))?;
    let audio_stream = streams
        .iter()
        .find(|stream| stream["codec_type"].as_str() == Some("audio"))
        .ok_or_else(|| format!("The file {} contains no audio stream.", file.display()))?;
    media_duration_seconds(&audio_stream["duration"])
        .or_else(|| media_duration_seconds(&media["format"]["duration"]))
        .filter(|duration| *duration <= 43_200.0)
        .ok_or_else(|| {
            format!(
                "Could not read a supported duration from {}.",
                file.display()
            )
        })
}

fn parse_frame_rate(value: &str) -> Option<f64> {
    let (numerator, denominator) = value.split_once('/')?;
    let numerator = numerator.parse::<f64>().ok()?;
    let denominator = denominator.parse::<f64>().ok()?;
    (denominator > 0.0).then_some(numerator / denominator)
}

fn validate_final_audio_render(
    output_path: &Path,
    expected_duration: u32,
    path: Option<&std::ffi::OsStr>,
) -> Result<(), String> {
    let media = ffprobe_json(output_path, path)?;
    let streams = media["streams"]
        .as_array()
        .ok_or_else(|| "FFprobe found no streams in the final MP4.".to_string())?;
    let video = streams
        .iter()
        .find(|stream| stream["codec_type"].as_str() == Some("video"))
        .ok_or_else(|| "The final MP4 does not contain a video stream.".to_string())?;
    if video["codec_name"].as_str() != Some("h264")
        || video["width"].as_u64() != Some(1080)
        || video["height"].as_u64() != Some(1920)
        || video["avg_frame_rate"]
            .as_str()
            .and_then(parse_frame_rate)
            .is_none_or(|fps| (fps - 24.0).abs() > 0.001)
    {
        return Err(
            "The final MP4 does not match the required H.264, 1080 × 1920, 24 FPS video format."
                .to_string(),
        );
    }
    let audio = streams
        .iter()
        .find(|stream| stream["codec_type"].as_str() == Some("audio"))
        .ok_or_else(|| {
            "FFprobe did not find the expected audio stream in the final MP4.".to_string()
        })?;
    if audio["codec_name"].as_str() != Some("aac") {
        return Err("The final audio stream is not encoded as AAC.".to_string());
    }
    let duration = media_duration_seconds(&media["format"]["duration"])
        .ok_or_else(|| "FFprobe could not read the final MP4 duration.".to_string())?;
    if (duration - f64::from(expected_duration)).abs() > 0.25 {
        return Err(format!(
            "The final MP4 duration ({duration:.3}s) differs from the storyboard duration ({expected_duration}s)."
        ));
    }
    Ok(())
}

fn audio_filter(duration_seconds: u32, audio: &PreparedAudio) -> Result<String, String> {
    let duration = f64::from(duration_seconds);
    let mut input_index = 1;
    let mut tracks = Vec::new();
    let mut track_labels = Vec::new();
    for (label, track) in [
        ("voiceover", audio.voice_over.as_ref()),
        ("music", audio.music.as_ref()),
    ] {
        let Some(track) = track else {
            continue;
        };
        if track.volume > 100
            || !track.source_duration_seconds.is_finite()
            || track.source_duration_seconds <= 0.0
        {
            return Err("An audio track contains invalid rendering settings.".to_string());
        }
        let offset = f64::from(track.start_offset_ms) / 1000.0;
        let mut filters = vec![
            "asetpts=PTS-STARTPTS".to_string(),
            format!("adelay={}:all=1", track.start_offset_ms),
            format!("volume={:.2}", f64::from(track.volume) / 100.0),
        ];
        let effective_end = (offset + track.source_duration_seconds).min(duration);
        let available = (effective_end - offset).max(0.0);
        if label == "music" && available > 0.0 {
            if track.fade_in_seconds > 0 {
                let fade_duration = f64::from(track.fade_in_seconds).min(available);
                filters.push(format!("afade=t=in:st={offset:.3}:d={fade_duration:.3}"));
            }
            if track.fade_out_seconds > 0 {
                let fade_duration = f64::from(track.fade_out_seconds).min(available);
                let fade_start = effective_end - fade_duration;
                filters.push(format!(
                    "afade=t=out:st={fade_start:.3}:d={fade_duration:.3}"
                ));
            }
        }
        filters.push(format!("apad=pad_dur={duration:.3}"));
        filters.push(format!("atrim=duration={duration:.3}"));
        tracks.push(format!("[{input_index}:a:0]{}[{label}]", filters.join(",")));
        track_labels.push(format!("[{label}]"));
        input_index += 1;
    }
    if tracks.is_empty() {
        return Err("No audio files were selected for mixing.".to_string());
    }
    let labels = track_labels.join("");
    let mix = if tracks.len() == 1 {
        "anull".to_string()
    } else {
        "amix=inputs=2:duration=longest:dropout_transition=0:normalize=0".to_string()
    };
    let mut filters = tracks;
    filters.push(format!(
        "{labels}{mix},alimiter=limit=0.95,atrim=duration={duration:.3}[audioout]"
    ));
    Ok(filters.join(";"))
}

fn finalize_render_mp4(
    renderer_output_path: &Path,
    output_path: &Path,
    duration_seconds: u32,
    audio: &PreparedAudio,
    path: Option<&std::ffi::OsStr>,
) -> Result<bool, String> {
    let has_audio = audio.voice_over.is_some() || audio.music.is_some();
    let mut finalize = Command::new("ffmpeg");
    finalize
        .args(["-hide_banner", "-loglevel", "error", "-y", "-i"])
        .arg(renderer_output_path);
    if let Some(track) = &audio.voice_over {
        finalize.args(["-i"]).arg(&track.path);
    }
    if let Some(track) = &audio.music {
        finalize.args(["-i"]).arg(&track.path);
    }
    if has_audio {
        let filter = audio_filter(duration_seconds, audio)?;
        finalize
            .args([
                "-filter_complex",
                &filter,
                "-map",
                "0:v:0",
                "-map",
                "[audioout]",
            ])
            .args([
                "-c:v", "copy", "-c:a", "aac", "-b:a", "192k", "-ar", "48000", "-t",
            ])
            .arg(duration_seconds.to_string())
            .args(["-movflags", "+faststart"]);
    } else {
        finalize
            .args(["-c", "copy", "-movflags", "+faststart"])
            .arg(output_path);
    }
    if has_audio {
        finalize.arg(output_path);
    }
    if let Some(path) = path {
        finalize.env("PATH", path);
    }
    let output = finalize
        .output()
        .map_err(|error| format!("Could not start FFmpeg to finalize the MP4: {error}"))?;
    if !output.status.success() {
        let detail = String::from_utf8_lossy(&output.stderr);
        let detail = detail.trim();
        return Err(if detail.is_empty() {
            format!("FFmpeg could not finalize the MP4: {}", output.status)
        } else {
            format!("FFmpeg could not finalize the MP4:\n{detail}")
        });
    }
    let metadata = fs::metadata(output_path)
        .map_err(|error| format!("FFmpeg did not create the final MP4 file: {error}"))?;
    if metadata.len() == 0 {
        return Err("FFmpeg created an empty final MP4 file.".to_string());
    }
    if has_audio {
        validate_final_audio_render(output_path, duration_seconds, path)?;
    }
    Ok(has_audio)
}

fn run_renderer(
    app: &AppHandle,
    project_id: i64,
    engine_root: &Path,
    render_directory: &Path,
    total_frames: u32,
    audio: &PreparedAudio,
    path: Option<&std::ffi::OsStr>,
) -> Result<AffiliateRenderResult, String> {
    emit_render_progress(
        app,
        project_id,
        "rendering",
        0,
        total_frames,
        "Rendering frames with Cinematic Engine V1…",
    );
    let output_path = render_directory.join("video.mp4");
    let renderer_output_path = render_directory.join("video-rendered.mp4");
    let mut command = Command::new("node");
    command
        .arg(engine_root.join("core").join("render").join("video.mjs"))
        .arg(render_directory)
        .args([
            "--fps",
            "24",
            "--workers",
            "1",
            "--size",
            "1080x1920",
            "--out",
        ])
        .arg(&renderer_output_path)
        .current_dir(engine_root)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    if let Some(path) = path {
        command.env("PATH", path);
    }
    let mut child = command.spawn().map_err(|error| {
        format!("Could not start the Lemo-Opuscar renderer with Node.js. Check the engine path and Node.js installation: {error}")
    })?;
    let stdout = child
        .stdout
        .take()
        .ok_or_else(|| "Could not capture renderer progress.".to_string())?;
    let stderr = child
        .stderr
        .take()
        .ok_or_else(|| "Could not capture renderer diagnostics.".to_string())?;
    let stderr_reader = thread::spawn(move || {
        let mut tail = VecDeque::new();
        for line in BufReader::new(stderr).lines() {
            let line =
                line.map_err(|error| format!("Could not read renderer diagnostics: {error}"))?;
            tail.push_back(line);
            if tail.len() > 80 {
                tail.pop_front();
            }
        }
        Ok::<String, String>(tail.into_iter().collect::<Vec<_>>().join("\n"))
    });

    for line in BufReader::new(stdout).lines() {
        let line = match line {
            Ok(line) => line,
            Err(error) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(format!("Could not read renderer progress: {error}"));
            }
        };
        if let Some((current, total)) = parse_renderer_progress(&line) {
            emit_render_progress(
                app,
                project_id,
                "rendering",
                current,
                total,
                format!("Rendered {current} of {total} frames."),
            );
        }
    }
    let status = child
        .wait()
        .map_err(|error| format!("Could not wait for the renderer to finish: {error}"))?;
    let diagnostics = stderr_reader
        .join()
        .map_err(|_| "The renderer diagnostics reader stopped unexpectedly.".to_string())??;
    if !status.success() {
        let detail = diagnostics.trim();
        return Err(if detail.is_empty() {
            format!("The Cinematic Engine renderer exited with status {status}.")
        } else {
            format!("The Cinematic Engine renderer failed:\n{detail}")
        });
    }
    let metadata = fs::metadata(&renderer_output_path)
        .map_err(|error| format!("The renderer did not create an MP4 file: {error}"))?;
    if metadata.len() == 0 {
        return Err("The renderer created an empty MP4 file.".to_string());
    }

    let finalize_message = if audio.voice_over.is_some() || audio.music.is_some() {
        "Mixing audio and preparing the MP4 for in-app preview…"
    } else {
        "Preparing the MP4 for in-app preview…"
    };
    emit_render_progress(
        app,
        project_id,
        "rendering",
        total_frames,
        total_frames,
        finalize_message,
    );
    let finalized = finalize_render_mp4(
        &renderer_output_path,
        &output_path,
        total_frames / 24,
        audio,
        path,
    );
    let cleanup = if renderer_output_path.exists() {
        fs::remove_file(&renderer_output_path)
            .map_err(|error| format!("Could not remove the renderer's intermediate MP4: {error}"))
    } else {
        Ok(())
    };
    let has_audio = match finalized {
        Ok(has_audio) => {
            cleanup?;
            has_audio
        }
        Err(error) => {
            let output_cleanup = if output_path.exists() {
                fs::remove_file(&output_path).map_err(|cleanup_error| {
                    format!("Could not remove the incomplete MP4: {cleanup_error}")
                })
            } else {
                Ok(())
            };
            let errors = [cleanup.err(), output_cleanup.err()]
                .into_iter()
                .flatten()
                .collect::<Vec<_>>();
            if errors.is_empty() {
                return Err(error);
            }
            return Err(format!("{error}; {}", errors.join("; ")));
        }
    };

    let created_at = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|error| format!("Could not determine render completion time: {error}"))?
        .as_millis()
        .try_into()
        .map_err(|_| "Render completion time is out of range.".to_string())?;
    let result = AffiliateRenderResult {
        output_path: output_path.to_string_lossy().into_owned(),
        output_directory: render_directory.to_string_lossy().into_owned(),
        width: 1080,
        height: 1920,
        fps: 24,
        duration_seconds: total_frames / 24,
        has_audio,
        created_at,
    };
    let manifest = serde_json::to_vec_pretty(&result)
        .map_err(|error| format!("Could not save render details: {error}"))?;
    fs::write(render_directory.join("render-result.json"), manifest)
        .map_err(|error| format!("Could not save render details: {error}"))?;
    Ok(result)
}

fn latest_render_for_project(
    app_data: &Path,
    project_id: i64,
) -> Result<Option<AffiliateRenderResult>, String> {
    let project_directory = app_data
        .join("affiliate-renders")
        .join(project_id.to_string());
    if !project_directory.exists() {
        return Ok(None);
    }
    let entries = fs::read_dir(&project_directory)
        .map_err(|error| format!("Could not read the project's render folder: {error}"))?;
    let mut latest = None;
    for entry in entries {
        let entry = entry.map_err(|error| format!("Could not read a render entry: {error}"))?;
        if !entry
            .file_type()
            .map_err(|error| format!("Could not inspect a render entry: {error}"))?
            .is_dir()
        {
            continue;
        }
        let directory = entry.path();
        let manifest_path = directory.join("render-result.json");
        if !manifest_path.is_file() {
            continue;
        }
        let contents = fs::read(&manifest_path)
            .map_err(|error| format!("Could not read saved render details: {error}"))?;
        let result: AffiliateRenderResult = serde_json::from_slice(&contents)
            .map_err(|error| format!("Saved render details are invalid: {error}"))?;
        if Path::new(&result.output_directory) != directory
            || Path::new(&result.output_path) != directory.join("video.mp4")
            || !Path::new(&result.output_path).is_file()
        {
            continue;
        }
        if latest
            .as_ref()
            .is_none_or(|current: &AffiliateRenderResult| current.created_at < result.created_at)
        {
            latest = Some(result);
        }
    }
    Ok(latest)
}

fn production_specifications_in(
    connection: &Connection,
) -> Result<Vec<(i64, production_specification::ProductionSpecification)>, String> {
    let mut statement = connection
        .prepare("SELECT project_id, data_json FROM production_specifications ORDER BY project_id")
        .map_err(|error| format!("Could not read saved production specifications: {error}"))?;
    let rows = statement
        .query_map([], |row| {
            Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?))
        })
        .map_err(|error| format!("Could not read saved production specifications: {error}"))?;
    let mut specifications = Vec::new();
    for row in rows {
        let (project_id, data_json) = row
            .map_err(|error| format!("Could not read a saved production specification: {error}"))?;
        let specification: production_specification::ProductionSpecification =
            serde_json::from_str(&data_json).map_err(|error| {
                format!(
                    "Saved production specification for project {project_id} is invalid: {error}"
                )
            })?;
        if specification.project.project_id != project_id {
            return Err(format!(
                "Saved production specification for project {project_id} belongs to another project."
            ));
        }
        specifications.push((project_id, specification));
    }
    Ok(specifications)
}

fn validate_production_render_record(
    render_root: &Path,
    render_directory: &Path,
    record: &ProductionSpecificationRenderRecord,
) -> Result<bool, String> {
    if record.project_id <= 0
        || record.specification_updated_at_unix_ms == 0
        || render_directory.parent() != Some(render_root)
        || !render_directory
            .file_name()
            .and_then(|name| name.to_str())
            .is_some_and(|name| name.starts_with("render-"))
        || Path::new(&record.result.output_directory) != render_directory
        || Path::new(&record.result.output_path) != render_directory.join("video.mp4")
        || record.result.width == 0
        || record.result.height == 0
        || record.result.fps == 0
        || !record.result.duration_seconds.is_finite()
        || record.result.duration_seconds <= 0.0
        || record.result.created_at == 0
        || !record.result.codec.eq_ignore_ascii_case("h264")
    {
        return Err("Saved production render metadata is invalid.".to_string());
    }
    let directory_metadata = match fs::symlink_metadata(render_directory) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(false),
        Err(error) => return Err(format!("Could not inspect a saved render folder: {error}")),
    };
    if !directory_metadata.file_type().is_dir() {
        return Ok(false);
    }
    let output_path = render_directory.join("video.mp4");
    let output_metadata = match fs::symlink_metadata(&output_path) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(false),
        Err(error) => return Err(format!("Could not inspect a saved MP4: {error}")),
    };
    Ok(output_metadata.file_type().is_file() && output_metadata.len() > 0)
}

fn save_production_render_record(
    render_root: &Path,
    record: &ProductionSpecificationRenderRecord,
) -> Result<(), String> {
    let render_directory = Path::new(&record.result.output_directory);
    if !validate_production_render_record(render_root, render_directory, record)? {
        return Err(
            "The production MP4 is missing or is not in managed render storage.".to_string(),
        );
    }
    let manifest = serde_json::to_vec_pretty(record)
        .map_err(|error| format!("Could not serialize production render details: {error}"))?;
    fs::write(render_directory.join(PRODUCTION_RENDER_MANIFEST), manifest)
        .map_err(|error| format!("Could not save production render details: {error}"))
}

fn latest_production_render_for_project(
    app_data: &Path,
    project_id: i64,
    specifications: &[(i64, production_specification::ProductionSpecification)],
) -> Result<Option<ProductionSpecificationRenderRecord>, String> {
    let render_root = app_data.join("motion-graphics-renders");
    let root_metadata = match fs::symlink_metadata(&render_root) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(format!("Could not inspect managed render storage: {error}")),
    };
    if !root_metadata.file_type().is_dir() {
        return Err("Managed render storage is not a directory.".to_string());
    }

    let entries = fs::read_dir(&render_root)
        .map_err(|error| format!("Could not read managed production renders: {error}"))?;
    let mut latest: Option<ProductionSpecificationRenderRecord> = None;
    for entry in entries {
        let entry =
            entry.map_err(|error| format!("Could not read a managed render entry: {error}"))?;
        if !entry
            .file_type()
            .map_err(|error| format!("Could not inspect a managed render entry: {error}"))?
            .is_dir()
        {
            continue;
        }
        let render_directory = entry.path();
        let manifest_path = render_directory.join(PRODUCTION_RENDER_MANIFEST);
        match fs::symlink_metadata(&manifest_path) {
            Ok(metadata) if metadata.file_type().is_file() => {
                let contents = fs::read(&manifest_path).map_err(|error| {
                    format!("Could not read saved production render details: {error}")
                })?;
                let record: ProductionSpecificationRenderRecord = serde_json::from_slice(&contents)
                    .map_err(|error| {
                        format!("Saved production render details are invalid: {error}")
                    })?;
                if record.project_id != project_id {
                    continue;
                }
                if validate_production_render_record(&render_root, &render_directory, &record)? {
                    if latest
                        .as_ref()
                        .is_none_or(|current| current.result.created_at < record.result.created_at)
                    {
                        latest = Some(record);
                    }
                }
                continue;
            }
            Ok(_) => {
                return Err("A production render manifest is not a regular file.".to_string());
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => {
                return Err(format!(
                    "Could not inspect saved production render details: {error}"
                ));
            }
        }

        let scene_path = render_directory.join("scene.json");
        let output_path = render_directory.join("video.mp4");
        let scene_contents = match fs::read(&scene_path) {
            Ok(contents) => contents,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => continue,
            Err(error) => return Err(format!("Could not read legacy render scene data: {error}")),
        };
        let scene_value: serde_json::Value = match serde_json::from_slice(&scene_contents) {
            Ok(value) => value,
            Err(_) => continue,
        };
        if scene_value.get("kind").and_then(serde_json::Value::as_str)
            != Some("production-specification")
        {
            continue;
        }
        let document: production_render::ProductionRenderDocument =
            serde_json::from_value(scene_value).map_err(|error| {
                format!("Legacy production render scene data is invalid: {error}")
            })?;
        let output_metadata = match fs::symlink_metadata(&output_path) {
            Ok(metadata) if metadata.file_type().is_file() && metadata.len() > 0 => metadata,
            Ok(_) => continue,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => continue,
            Err(error) => {
                return Err(format!(
                    "Could not inspect a legacy production MP4: {error}"
                ));
            }
        };

        let matching_projects =
            production_render::matching_project_specifications(&document, specifications)?;
        if matching_projects.len() != 1 {
            if matching_projects
                .iter()
                .any(|(candidate_id, _)| *candidate_id == project_id)
            {
                return Err(
                    "A legacy production render matches multiple projects and cannot be safely restored."
                        .to_string(),
                );
            }
            continue;
        }

        let (matched_project_id, specification_updated_at_unix_ms) = matching_projects[0];
        let created_at = output_metadata
            .modified()
            .map_err(|error| format!("Could not determine legacy render time: {error}"))?
            .duration_since(UNIX_EPOCH)
            .map_err(|error| format!("Legacy render time is invalid: {error}"))?
            .as_millis()
            .try_into()
            .map_err(|_| "Legacy render time is out of range.".to_string())?;
        let record = ProductionSpecificationRenderRecord {
            project_id: matched_project_id,
            specification_updated_at_unix_ms,
            result: crate::motion_graphics::MotionGraphicsRenderResult {
                output_path: output_path.to_string_lossy().into_owned(),
                output_directory: render_directory.to_string_lossy().into_owned(),
                width: document.canvas.width,
                height: document.canvas.height,
                fps: document.canvas.fps,
                duration_seconds: document.duration_seconds,
                codec: "h264".to_string(),
                created_at,
            },
        };
        if !validate_production_render_record(&render_root, &render_directory, &record)? {
            continue;
        }
        save_production_render_record(&render_root, &record)?;
        if matched_project_id == project_id
            && latest
                .as_ref()
                .is_none_or(|current| current.result.created_at < record.result.created_at)
        {
            latest = Some(record);
        }
    }
    Ok(latest)
}

fn validate_project(name: &str, production_type: &str, description: &str) -> Result<(), String> {
    let name = name.trim();
    if name.is_empty() {
        return Err("Project name is required.".to_string());
    }
    if name.chars().count() > 80 {
        return Err("Project name must be 80 characters or fewer.".to_string());
    }
    if !matches!(production_type, "general" | "documentary" | "affiliate") {
        return Err("Choose a supported production type.".to_string());
    }
    if description.chars().count() > 1200 {
        return Err("Project description must be 1,200 characters or fewer.".to_string());
    }
    Ok(())
}

fn create_project_in(
    connection: &Connection,
    name: &str,
    production_type: &str,
    description: &str,
) -> Result<Project, String> {
    validate_project(name, production_type, description)?;
    connection
        .execute(
            "INSERT INTO projects (name, production_type, description)
             VALUES (?1, ?2, ?3)",
            params![name.trim(), production_type, description.trim()],
        )
        .map_err(|error| error.to_string())?;
    let id = connection.last_insert_rowid();
    connection
        .query_row(
            "SELECT id, name, production_type, description, created_at
             FROM projects WHERE id = ?1",
            [id],
            project_from_row,
        )
        .map_err(|error| error.to_string())
}

fn list_projects_in(connection: &Connection) -> rusqlite::Result<Vec<Project>> {
    let mut statement = connection.prepare(
        "SELECT id, name, production_type, description, created_at
         FROM projects ORDER BY id DESC",
    )?;
    statement
        .query_map([], project_from_row)?
        .collect::<rusqlite::Result<Vec<_>>>()
}

#[tauri::command]
fn create_project(
    store: State<'_, ProjectStore>,
    name: String,
    production_type: String,
    description: String,
) -> Result<Project, String> {
    let mut connection = store
        .0
        .lock()
        .map_err(|error| format!("Project storage is unavailable: {error}"))?;
    create_project_in(&connection, &name, &production_type, &description)
}

#[tauri::command]
fn list_projects(store: State<'_, ProjectStore>) -> Result<Vec<Project>, String> {
    let mut connection = store
        .0
        .lock()
        .map_err(|error| format!("Project storage is unavailable: {error}"))?;
    list_projects_in(&connection).map_err(|error| error.to_string())
}

#[tauri::command]
fn generate_local_production_specification(
    store: State<'_, ProjectStore>,
    mut request: production_specification::GenerateSpecificationRequest,
) -> Result<production_specification::ProductionSpecification, String> {
    let connection = store
        .0
        .lock()
        .map_err(|error| format!("Project storage is unavailable: {error}"))?;
    request.project_name = connection
        .query_row(
            "SELECT name FROM projects WHERE id = ?1",
            [request.project_id],
            |row| row.get::<_, String>(0),
        )
        .optional()
        .map_err(|error| error.to_string())?
        .ok_or_else(|| "The selected project does not exist.".to_string())?;
    production_specification::generate_local(&request)
}

#[tauri::command]
fn resequence_production_specification(
    specification: production_specification::ProductionSpecification,
    manual_scene_frames: Vec<Option<u32>>,
) -> Result<production_specification::ProductionSpecification, String> {
    production_specification::resequence(&specification, manual_scene_frames)
}

#[tauri::command]
fn validate_production_specification(
    specification: production_specification::ProductionSpecification,
) -> Result<(), String> {
    production_specification::validate_specification(&specification)
}

#[tauri::command]
fn save_production_specification(
    app: AppHandle,
    store: State<'_, ProjectStore>,
    project_id: i64,
    specification: production_specification::ProductionSpecification,
    uploads: Vec<ProductionSpecificationImageUpload>,
) -> Result<production_specification::ProductionSpecification, String> {
    production_specification::validate_specification(&specification)?;
    if specification.project.project_id != project_id {
        return Err("The production specification belongs to a different project.".to_string());
    }
    if uploads.len() > 8 {
        return Err("Save at most 8 production images at once.".to_string());
    }
    {
        let connection = store
            .0
            .lock()
            .map_err(|error| format!("Project storage is unavailable: {error}"))?;
        let exists: bool = connection
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM projects WHERE id = ?1)",
                [project_id],
                |row| row.get(0),
            )
            .map_err(|error| error.to_string())?;
        if !exists {
            return Err("The selected project does not exist.".to_string());
        }
    }
    let asset_root = app
        .path()
        .app_data_dir()
        .map_err(|error| format!("Could not locate local project storage: {error}"))?;
    let mut uploaded_ids = HashSet::new();
    let mut total_bytes = 0usize;
    for upload in uploads {
        if !uploaded_ids.insert(upload.image_id.clone()) {
            return Err("A production image was uploaded more than once.".to_string());
        }
        let image = specification
            .product_images
            .iter()
            .find(|image| image.id == upload.image_id)
            .ok_or_else(|| {
                "An uploaded image is not referenced by this specification.".to_string()
            })?;
        if image.content_type != upload.content_type {
            return Err("An uploaded image type does not match its saved reference.".to_string());
        }
        let bytes = BASE64
            .decode(&upload.base64_data)
            .map_err(|_| format!("Could not read the uploaded image “{}”.", image.file_name))?;
        total_bytes = total_bytes
            .checked_add(bytes.len())
            .ok_or_else(|| "The production image upload size overflowed.".to_string())?;
        if total_bytes > MAX_PRODUCTION_IMAGE_TOTAL_BYTES {
            return Err("Keep total production image uploads below 100 MB per save.".to_string());
        }
        save_production_specification_image_in(&asset_root, project_id, image, &bytes)?;
    }
    let mut connection = store
        .0
        .lock()
        .map_err(|error| format!("Project storage is unavailable: {error}"))?;
    let transaction = connection
        .transaction()
        .map_err(|error| format!("Could not begin the specification save: {error}"))?;
    let saved = production_specification::save_in(&transaction, project_id, &specification)?;
    creative_treatment::invalidate_approval_in(&transaction, project_id)?;
    transaction
        .commit()
        .map_err(|error| format!("Could not finish saving the specification: {error}"))?;
    Ok(saved)
}

#[tauri::command]
fn read_production_specification_image(
    app: AppHandle,
    store: State<'_, ProjectStore>,
    project_id: i64,
    image_id: String,
) -> Result<Option<String>, String> {
    let image = {
        let connection = store
            .0
            .lock()
            .map_err(|error| format!("Project storage is unavailable: {error}"))?;
        let Some(specification) = production_specification::get_in(&connection, project_id)? else {
            return Ok(None);
        };
        specification
            .product_images
            .into_iter()
            .find(|image| image.id == image_id)
            .ok_or_else(|| {
                "The requested image is not part of this project specification.".to_string()
            })?
    };
    let asset_root = app
        .path()
        .app_data_dir()
        .map_err(|error| format!("Could not locate local project storage: {error}"))?;
    read_production_specification_image_in(&asset_root, project_id, &image)
}

#[tauri::command]
fn get_production_specification(
    store: State<'_, ProjectStore>,
    project_id: i64,
) -> Result<Option<production_specification::ProductionSpecification>, String> {
    let connection = store
        .0
        .lock()
        .map_err(|error| format!("Project storage is unavailable: {error}"))?;
    production_specification::get_in(&connection, project_id)
}

#[tauri::command]
fn create_creative_treatment(
    store: State<'_, ProjectStore>,
    project_id: i64,
) -> Result<creative_treatment::CreativeTreatment, String> {
    let connection = store
        .0
        .lock()
        .map_err(|error| format!("Project storage is unavailable: {error}"))?;
    let specification = production_specification::get_in(&connection, project_id)?
        .ok_or_else(|| "Save a Production Specification before creating a treatment.".to_string())?;
    creative_treatment::from_specification(&specification)
}

#[tauri::command]
fn get_creative_treatment(
    store: State<'_, ProjectStore>,
    project_id: i64,
) -> Result<Option<creative_treatment::CreativeTreatment>, String> {
    let connection = store
        .0
        .lock()
        .map_err(|error| format!("Project storage is unavailable: {error}"))?;
    creative_treatment::get_in(&connection, project_id)
}

fn validate_creative_treatment_assets(
    asset_root: &Path,
    treatment: &creative_treatment::CreativeTreatment,
    specification: &production_specification::ProductionSpecification,
) -> Result<(), String> {
    let mut validated_ids = HashSet::new();
    for scene in &treatment.scenes {
        for slot in &scene.asset_slots {
            if !validated_ids.insert(slot.asset_id.as_str()) {
                continue;
            }
            let image = specification
                .product_images
                .iter()
                .find(|image| image.id == slot.asset_id)
                .ok_or_else(|| {
                    format!(
                        "Asset “{}” in scene “{}” is not a managed image in this project.",
                        slot.asset_id, scene.title
                    )
                })?;
            let path = production_specification_image_path(
                asset_root,
                treatment.project_id,
                image,
            )?;
            let metadata = fs::symlink_metadata(&path).map_err(|error| {
                format!(
                    "Managed image “{}” is unavailable: {error}",
                    image.file_name
                )
            })?;
            if !metadata.file_type().is_file()
                || metadata.len() == 0
                || metadata.len() > MAX_PRODUCTION_IMAGE_BYTES as u64
            {
                return Err(format!(
                    "Managed image “{}” is missing, invalid, or exceeds 25 MB.",
                    image.file_name
                ));
            }
            let bytes = fs::read(&path).map_err(|error| {
                format!("Could not read managed image “{}”: {error}", image.file_name)
            })?;
            if !image_has_expected_format(&bytes, &image.content_type) {
                return Err(format!(
                    "Managed image “{}” is damaged or has the wrong format.",
                    image.file_name
                ));
            }
        }
    }
    Ok(())
}

#[tauri::command]
fn save_creative_treatment(
    app: AppHandle,
    store: State<'_, ProjectStore>,
    project_id: i64,
    treatment: creative_treatment::CreativeTreatment,
) -> Result<creative_treatment::CreativeTreatment, String> {
    let asset_root = app
        .path()
        .app_data_dir()
        .map_err(|error| format!("Could not locate local project storage: {error}"))?;
    let connection = store
        .0
        .lock()
        .map_err(|error| format!("Project storage is unavailable: {error}"))?;
    let specification = production_specification::get_in(&connection, project_id)?
        .ok_or_else(|| "Save a Production Specification before saving its treatment.".to_string())?;
    creative_treatment::validate_for_specification(&treatment, &specification)?;
    validate_creative_treatment_assets(&asset_root, &treatment, &specification)?;
    creative_treatment::save_in(&connection, project_id, &treatment, &specification)
}

#[tauri::command]
fn approve_creative_treatment(
    app: AppHandle,
    store: State<'_, ProjectStore>,
    project_id: i64,
) -> Result<creative_treatment::TreatmentApprovalResult, String> {
    let asset_root = app
        .path()
        .app_data_dir()
        .map_err(|error| format!("Could not locate local project storage: {error}"))?;
    let mut connection = store
        .0
        .lock()
        .map_err(|error| format!("Project storage is unavailable: {error}"))?;
    let transaction = connection
        .transaction()
        .map_err(|error| format!("Could not begin treatment approval: {error}"))?;
    let treatment = creative_treatment::get_in(&transaction, project_id)?
        .ok_or_else(|| "Save a Creative Treatment before approving it.".to_string())?;
    let specification = production_specification::get_in(&transaction, project_id)?
        .ok_or_else(|| "The project has no saved Production Specification.".to_string())?;
    creative_treatment::validate_for_specification(&treatment, &specification)?;
    validate_creative_treatment_assets(&asset_root, &treatment, &specification)?;
    let converted =
        creative_treatment::convert_to_specification(&treatment, &specification)?;
    let saved_specification =
        production_specification::save_in(&transaction, project_id, &converted)?;
    let approved = creative_treatment::approve_in(
        &transaction,
        &treatment,
        saved_specification.metadata.updated_at_unix_ms,
    )?;
    transaction
        .commit()
        .map_err(|error| format!("Could not finish treatment approval: {error}"))?;
    Ok(creative_treatment::TreatmentApprovalResult {
        treatment: approved,
        specification: saved_specification,
    })
}

#[tauri::command]
fn get_latest_production_render(
    app: AppHandle,
    store: State<'_, ProjectStore>,
    project_id: i64,
) -> Result<Option<ProductionSpecificationRenderRecord>, String> {
    if project_id <= 0 {
        return Err("The selected project has an invalid ID.".to_string());
    }
    let specifications = {
        let connection = store
            .0
            .lock()
            .map_err(|error| format!("Project storage is unavailable: {error}"))?;
        production_specifications_in(&connection)?
    };
    if !specifications
        .iter()
        .any(|(saved_project_id, _)| *saved_project_id == project_id)
    {
        return Ok(None);
    }
    let app_data = app
        .path()
        .app_data_dir()
        .map_err(|error| format!("Could not locate local project storage: {error}"))?;
    latest_production_render_for_project(&app_data, project_id, &specifications)
}

#[tauri::command]
fn get_affiliate_workflow(
    store: State<'_, ProjectStore>,
    project_id: i64,
) -> Result<Option<AffiliateWorkflow>, String> {
    let connection = store
        .0
        .lock()
        .map_err(|error| format!("Project storage is unavailable: {error}"))?;
    get_affiliate_workflow_in(&connection, project_id)
}

#[tauri::command]
fn save_affiliate_workflow(
    app: AppHandle,
    store: State<'_, ProjectStore>,
    project_id: i64,
    workflow: AffiliateWorkflow,
    uploads: Vec<ProductPhotoUpload>,
    audio_uploads: Vec<AffiliateAudioUpload>,
) -> Result<AffiliateWorkflow, String> {
    let asset_root = app
        .path()
        .app_data_dir()
        .map_err(|error| format!("Could not locate local project storage: {error}"))?;
    let mut connection = store
        .0
        .lock()
        .map_err(|error| format!("Project storage is unavailable: {error}"))?;
    save_affiliate_workflow_in(
        &mut connection,
        &asset_root,
        project_id,
        &workflow,
        &uploads,
        &audio_uploads,
    )
}

#[tauri::command]
fn read_affiliate_photo(
    app: AppHandle,
    store: State<'_, ProjectStore>,
    project_id: i64,
    image_id: String,
) -> Result<String, String> {
    let asset_root = app
        .path()
        .app_data_dir()
        .map_err(|error| format!("Could not locate local project storage: {error}"))?;
    let connection = store
        .0
        .lock()
        .map_err(|error| format!("Project storage is unavailable: {error}"))?;
    read_affiliate_photo_in(&connection, &asset_root, project_id, &image_id)
}

/// Native background removal ("Lepas latar"). Runs the ISNet model
/// in-process via ONNX Runtime instead of inside the webview, whose
/// WASM build cannot run on WebKitGTK. Accepts either a saved photo
/// (`project_id` + `photo_id`) or a not-yet-saved photo as base64
/// (`source_base64`), and returns the transparent cut-out as base64
/// PNG so the frontend can keep using its staged-upload flow.
#[tauri::command]
async fn remove_photo_background(
    app: AppHandle,
    store: State<'_, ProjectStore>,
    project_id: Option<i64>,
    photo_id: Option<String>,
    source_base64: Option<String>,
) -> Result<String, String> {
    let app_data_dir = app
        .path()
        .app_data_dir()
        .map_err(|error| format!("Could not locate local project storage: {error}"))?;
    let source_bytes: Vec<u8> = match (project_id, photo_id, source_base64) {
        (Some(project_id), Some(photo_id), _) => {
            let connection = store
                .0
                .lock()
                .map_err(|error| format!("Project storage is unavailable: {error}"))?;
            let (bytes, _content_type) =
                read_affiliate_photo_bytes_in(&connection, &app_data_dir, project_id, &photo_id)?;
            bytes
        }
        (_, _, Some(source_base64)) => {
            // Accept both plain base64 and a full data: URL.
            let encoded = source_base64
                .strip_prefix("data:")
                .and_then(|rest| rest.split_once(',').map(|(_, data)| data))
                .unwrap_or(&source_base64);
            BASE64
                .decode(encoded)
                .map_err(|error| format!("Foto sumber tidak valid: {error}"))?
        }
        _ => {
            return Err(
                "Tentukan foto tersimpan (projectId + photoId) atau foto baru (sourceBase64)."
                    .to_string(),
            );
        }
    };
    if source_bytes.is_empty() || source_bytes.len() > 8 * 1024 * 1024 {
        return Err("Foto sumber kosong atau melebihi 8 MB.".to_string());
    }
    if sniff_image_content_type(&source_bytes).is_none() {
        return Err("Format foto sumber tidak didukung (pakai JPEG, PNG, atau WebP).".to_string());
    }
    let png_bytes = tauri::async_runtime::spawn_blocking(move || {
        background_removal::remove_background(&app_data_dir, &source_bytes)
    })
    .await
    .map_err(|error| format!("Proses lepas latar berhenti: {error}"))??;
    Ok(BASE64.encode(png_bytes))
}

#[tauri::command]
async fn render_affiliate_video(
    app: AppHandle,
    store: State<'_, ProjectStore>,
    renders: State<'_, RenderManager>,
    project_id: i64,
    engine_path: String,
    ffmpeg_directory: String,
) -> Result<AffiliateRenderResult, String> {
    let app_data = app
        .path()
        .app_data_dir()
        .map_err(|error| format!("Could not locate local project storage: {error}"))?;
    let (workflow, saved_audio_paths) = {
        let connection = store
            .0
            .lock()
            .map_err(|error| format!("Project storage is unavailable: {error}"))?;
        let workflow = get_affiliate_workflow_in(&connection, project_id)?
            .ok_or_else(|| "Save the affiliate workflow before rendering.".to_string())?;
        let mut audio_paths = std::collections::HashMap::new();
        if let Some(asset) = workflow.audio.voice_over.as_ref() {
            audio_paths.insert(
                "voiceOver".to_string(),
                registered_audio_path_in(&connection, &app_data, project_id, "voiceOver", asset)?,
            );
        }
        if let Some(asset) = workflow.audio.music.as_ref() {
            audio_paths.insert(
                "music".to_string(),
                registered_audio_path_in(&connection, &app_data, project_id, "music", asset)?,
            );
        }
        (workflow, audio_paths)
    };
    let active_render = renders.claim()?;
    let require_audio = workflow.audio.voice_over.is_some() || workflow.audio.music.is_some();
    let render_app = app.clone();
    let result = tauri::async_runtime::spawn_blocking(move || {
        let _active_render = active_render;
        emit_render_progress(
            &render_app,
            project_id,
            "preparing",
            0,
            0,
            "Checking dependencies and preparing project assets…",
        );
        let (engine_root, path) = validate_renderer_paths(&engine_path, &ffmpeg_directory)?;
        verify_renderer_dependencies(&engine_root, path.as_deref(), require_audio)?;
        let mut audio_sources = std::collections::HashMap::new();
        for (kind, audio_path) in saved_audio_paths {
            let duration = probe_audio_duration(&audio_path, path.as_deref())?;
            audio_sources.insert(kind, (audio_path, duration));
        }
        let (render_directory, total_frames, audio) =
            prepare_render_job(&app_data, project_id, &workflow, &audio_sources)?;
        emit_render_progress(
            &render_app,
            project_id,
            "preparing",
            0,
            total_frames,
            "Assets are ready. Starting the cinematic renderer…",
        );
        let render_result = run_renderer(
            &render_app,
            project_id,
            &engine_root,
            &render_directory,
            total_frames,
            &audio,
            path.as_deref(),
        );
        match render_result {
            Ok(render) => Ok(render),
            Err(error) => {
                if render_directory.exists() {
                    fs::remove_dir_all(&render_directory).map_err(|cleanup_error| {
                        format!("{error}; could not clean the failed render job: {cleanup_error}")
                    })?;
                }
                Err(error)
            }
        }
    })
    .await
    .map_err(|error| format!("The render worker stopped unexpectedly: {error}"))?;

    match result {
        Ok(render) => {
            emit_render_progress(
                &app,
                project_id,
                "complete",
                render.duration_seconds * u32::from(render.fps),
                render.duration_seconds * u32::from(render.fps),
                "MP4 render completed.",
            );
            Ok(render)
        }
        Err(error) => {
            emit_render_progress(&app, project_id, "failed", 0, 0, error.clone());
            Err(error)
        }
    }
}

#[tauri::command]
fn get_motion_graphics_demo_scene() -> Result<motion_graphics::MotionGraphicsScene, String> {
    motion_graphics::demo_scene()
}

#[tauri::command]
async fn render_motion_graphics_video(
    app: AppHandle,
    renders: State<'_, RenderManager>,
    scene: motion_graphics::MotionGraphicsScene,
    engine_path: String,
    ffmpeg_directory: String,
) -> Result<motion_graphics::MotionGraphicsRenderResult, String> {
    motion_graphics::validate_scene(&scene)?;
    let app_data = app
        .path()
        .app_data_dir()
        .map_err(|error| format!("Could not locate local project storage: {error}"))?;
    let active_render = renders.claim()?;
    let render_app = app.clone();
    let result = tauri::async_runtime::spawn_blocking(move || {
        let _active_render = active_render;
        emit_motion_graphics_progress(
            &render_app,
            "preparing",
            0,
            0,
            "Checking local renderer tools and preparing the demo scene…",
        );
        let (engine_root, path) = validate_renderer_paths(&engine_path, &ffmpeg_directory)?;
        verify_renderer_dependencies(&engine_root, path.as_deref(), false)?;
        let total_frames = (scene.duration_seconds * f64::from(scene.canvas.fps)).round() as u32;
        emit_motion_graphics_progress(
            &render_app,
            "rendering",
            0,
            total_frames,
            "Rendering the 2D motion graphics scene…",
        );
        motion_graphics::render(
            &scene,
            &engine_root,
            path.as_deref(),
            &app_data.join("motion-graphics-renders"),
            |current_frame, total_frames| {
                emit_motion_graphics_progress(
                    &render_app,
                    "rendering",
                    current_frame,
                    total_frames,
                    "Rendering deterministic frames and encoding H.264…",
                );
            },
        )
    })
    .await
    .map_err(|error| format!("The motion graphics render worker stopped unexpectedly: {error}"))?;

    match result {
        Ok(render) => {
            emit_motion_graphics_progress(
                &app,
                "complete",
                (render.duration_seconds * f64::from(render.fps)).round() as u32,
                (render.duration_seconds * f64::from(render.fps)).round() as u32,
                "MP4 export passed FFprobe and full-decode validation.",
            );
            Ok(render)
        }
        Err(error) => {
            emit_motion_graphics_progress(&app, "failed", 0, 0, error.clone());
            Err(error)
        }
    }
}

#[tauri::command]
async fn render_production_specification_video(
    app: AppHandle,
    store: State<'_, ProjectStore>,
    renders: State<'_, RenderManager>,
    project_id: i64,
    expected_updated_at_unix_ms: u64,
    renderer: String,
    engine_path: String,
    ffmpeg_directory: String,
) -> Result<motion_graphics::MotionGraphicsRenderResult, String> {
    if project_id <= 0 {
        return Err("The selected project has an invalid ID.".to_string());
    }
    let use_opuscar = match renderer.as_str() {
        "opuscar" => true,
        "phase6f-fallback" => false,
        _ => return Err("Choose Lemo-Opuscar or the Phase 6F fallback renderer.".to_string()),
    };
    let active_render = renders.claim()?;
    let (specification, treatment) = {
        let connection = store
            .0
            .lock()
            .map_err(|error| format!("Project storage is unavailable: {error}"))?;
        let specification = production_specification::get_in(&connection, project_id)?
            .ok_or_else(|| "This project has no saved production specification.".to_string())?;
        let treatment = creative_treatment::get_in(&connection, project_id)?;
        (specification, treatment)
    };
    if specification.project.project_id != project_id {
        return Err(
            "The saved production specification belongs to a different project.".to_string(),
        );
    }
    if specification.metadata.updated_at_unix_ms != expected_updated_at_unix_ms {
        return Err(
            "The saved production specification changed since it was reviewed. Reopen it, review the latest version, and validate it before rendering."
                .to_string(),
        );
    }
    production_specification::validate_specification(&specification)?;
    let app_data = app
        .path()
        .app_data_dir()
        .map_err(|error| format!("Could not locate local project storage: {error}"))?;
    let studio_root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .ok_or_else(|| "Could not locate the Lemo Studio project directory.".to_string())?;
    let fallback_root = studio_root.to_path_buf();
    let playwright_package = studio_root
        .join("node_modules")
        .join("playwright-core")
        .join("package.json");
    let render_root = app_data.join("motion-graphics-renders");
    let worker_render_root = render_root.clone();
    let render_app = app.clone();
    let result = tauri::async_runtime::spawn_blocking(move || {
        let _active_render = active_render;
        emit_motion_graphics_progress(
            &render_app,
            "preparing",
            0,
            specification.video_format.total_frames,
            "Checking saved production data and preparing managed project images…",
        );
        let (engine_root, path) = validate_production_renderer_paths(
            &engine_path,
            &ffmpeg_directory,
            &fallback_root,
            use_opuscar,
        )?;
        let renderer_playwright_package = if use_opuscar {
            engine_root
                .join("node_modules")
                .join("playwright-core")
                .join("package.json")
        } else {
            playwright_package
        };
        verify_production_renderer_dependencies(
            path.as_deref(),
            false,
            &renderer_playwright_package,
        )?;
        let (document, assets) = production_render::adapt(&specification, &app_data)?;
        let narration = approved_treatment_narration_cues(treatment, &specification)?;
        emit_motion_graphics_progress(
            &render_app,
            "rendering",
            0,
            document.total_frames,
            if use_opuscar {
                "Rendering the approved production specification with Lemo-Opuscar…"
            } else {
                "Rendering the approved production specification with the Phase 6F fallback…"
            },
        );
        let mut report_progress = |current_frame, total_frames| {
            emit_motion_graphics_progress(
                &render_app,
                "rendering",
                current_frame,
                total_frames,
                if use_opuscar {
                    "Lemo-Opuscar is rendering scene frames and encoding H.264…"
                } else {
                    "Phase 6F is rendering scene frames and encoding H.264…"
                },
            );
        };
        if use_opuscar {
            motion_graphics::render_production_with_opuscar(
                &document,
                &assets,
                &narration,
                &engine_root,
                path.as_deref(),
                &worker_render_root,
                &mut report_progress,
            )
        } else {
            motion_graphics::render_production(
                &document,
                &assets,
                &engine_root,
                &renderer_playwright_package,
                path.as_deref(),
                &worker_render_root,
                &mut report_progress,
            )
        }
    })
    .await
    .map_err(|error| format!("The production render worker stopped unexpectedly: {error}"))?;

    match result {
        Ok(render) => {
            let record = ProductionSpecificationRenderRecord {
                project_id,
                specification_updated_at_unix_ms: expected_updated_at_unix_ms,
                result: render.clone(),
            };
            save_production_render_record(&render_root, &record).map_err(|error| {
                format!("The MP4 rendered, but its project link could not be saved: {error}")
            })?;
            let total_frames = (render.duration_seconds * f64::from(render.fps)).round() as u32;
            emit_motion_graphics_progress(
                &app,
                "complete",
                total_frames,
                total_frames,
                if use_opuscar {
                    "Lemo-Opuscar production MP4 passed FFprobe and full-decode validation."
                } else {
                    "Phase 6F fallback MP4 passed FFprobe and full-decode validation."
                },
            );
            Ok(render)
        }
        Err(error) => {
            emit_motion_graphics_progress(&app, "failed", 0, 0, error.clone());
            Err(error)
        }
    }
}

fn approved_treatment_narration_cues(
    treatment: Option<creative_treatment::CreativeTreatment>,
    specification: &production_specification::ProductionSpecification,
) -> Result<Vec<motion_graphics::OpuscarNarrationCue>, String> {
    let Some(treatment) = treatment else {
        return Ok(Vec::new());
    };
    if treatment.status != creative_treatment::TreatmentStatus::Approved
        || treatment.approved_specification_updated_at_unix_ms
            != Some(specification.metadata.updated_at_unix_ms)
    {
        return Ok(Vec::new());
    }
    creative_treatment::validate_for_specification(&treatment, specification)?;
    treatment
        .scenes
        .iter()
        .filter(|scene| !scene.narration_text.trim().is_empty())
        .map(|scene| {
            let saved_scene = specification
                .storyboard
                .iter()
                .find(|saved_scene| saved_scene.id == scene.id)
                .ok_or_else(|| {
                    format!(
                        "Approved narration refers to missing storyboard scene “{}”.",
                        scene.title
                    )
                })?;
            if scene.order != saved_scene.order
                || scene.start_frame != saved_scene.start_frame
                || scene.end_frame != saved_scene.end_frame
            {
                return Err(format!(
                    "Approved narration timing for “{}” does not match the saved storyboard.",
                    scene.title
                ));
            }
            Ok(motion_graphics::OpuscarNarrationCue {
                scene_id: scene.id.clone(),
                start_frame: scene.start_frame,
                end_frame: scene.end_frame,
                text: scene.narration_text.clone(),
            })
        })
        .collect()
}

#[tauri::command]
fn analyze_smart_composition(
    request: smart_composition::CompositionRequest,
) -> Result<smart_composition::CompositionResult, String> {
    smart_composition::analyze(&request)
}

#[tauri::command]
fn build_smart_timeline(
    request: smart_timeline::TimelineRequest,
) -> Result<smart_timeline::SmartTimeline, String> {
    smart_timeline::sequence(&request)
}

#[tauri::command]
fn get_latest_affiliate_render(
    app: AppHandle,
    store: State<'_, ProjectStore>,
    project_id: i64,
) -> Result<Option<AffiliateRenderResult>, String> {
    let connection = store
        .0
        .lock()
        .map_err(|error| format!("Project storage is unavailable: {error}"))?;
    get_affiliate_workflow_in(&connection, project_id)?
        .ok_or_else(|| "Save the affiliate workflow before opening render results.".to_string())?;
    let app_data = app
        .path()
        .app_data_dir()
        .map_err(|error| format!("Could not locate local project storage: {error}"))?;
    latest_render_for_project(&app_data, project_id)
}

#[tauri::command]
fn open_affiliate_render_folder(
    app: AppHandle,
    store: State<'_, ProjectStore>,
    project_id: i64,
) -> Result<(), String> {
    let connection = store
        .0
        .lock()
        .map_err(|error| format!("Project storage is unavailable: {error}"))?;
    get_affiliate_workflow_in(&connection, project_id)?
        .ok_or_else(|| "Save the affiliate workflow before opening render results.".to_string())?;
    let app_data = app
        .path()
        .app_data_dir()
        .map_err(|error| format!("Could not locate local project storage: {error}"))?;
    let render = latest_render_for_project(&app_data, project_id)?
        .ok_or_else(|| "This project does not have a completed render yet.".to_string())?;
    #[cfg(target_os = "windows")]
    {
        Command::new("explorer.exe")
            .arg(render.output_directory)
            .spawn()
            .map_err(|error| format!("Could not open the render folder: {error}"))?;
        Ok(())
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = render;
        Err("Opening the render folder is currently supported on Windows.".to_string())
    }
}

fn resolve_generation_reference_image(
    connection: &Connection,
    storage_root: &Path,
    project_id: i64,
    image_id: &str,
) -> Result<PathBuf, String> {
    let workflow = get_affiliate_workflow_in(connection, project_id)?.ok_or_else(|| {
        "The reference image is not part of a saved affiliate workflow.".to_string()
    })?;
    let photo = workflow
        .photos
        .iter()
        .find(|photo| photo.id == image_id)
        .ok_or_else(|| "The selected reference image is not part of this project.".to_string())?;
    let extension = photo_extension(&photo.content_type)
        .ok_or_else(|| "The selected reference image type is unsupported.".to_string())?;
    let expected_relative = Path::new("product-images")
        .join(project_id.to_string())
        .join(format!("{image_id}.{extension}"));
    let stored_relative: String = connection
        .query_row(
            "SELECT relative_path FROM affiliate_photos WHERE project_id = ?1 AND id = ?2",
            params![project_id, image_id],
            |row| row.get(0),
        )
        .map_err(|error| format!("Could not find the saved reference image: {error}"))?;
    if Path::new(&stored_relative) != expected_relative {
        return Err("The saved reference image path is invalid.".to_string());
    }
    let path = expected_photo_path(storage_root, project_id, photo)?;
    let metadata = fs::symlink_metadata(&path)
        .map_err(|error| format!("Could not inspect the saved reference image: {error}"))?;
    if !metadata.file_type().is_file() {
        return Err("The saved reference image is not a regular file.".to_string());
    }
    Ok(path)
}

fn validate_generation_scene_reference(
    connection: &Connection,
    project_id: i64,
    scene_id: &str,
) -> Result<(), String> {
    let workflow = get_affiliate_workflow_in(connection, project_id)?.ok_or_else(|| {
        "The selected scene is not part of a saved affiliate workflow.".to_string()
    })?;
    if !workflow.scenes.iter().any(|scene| scene.id == scene_id) {
        return Err("The selected scene is not part of this project.".to_string());
    }
    Ok(())
}

#[tauri::command]
fn list_video_generation_providers(
    providers: State<'_, VideoProviderRegistry>,
) -> Result<Vec<video_generation::VideoProviderDescriptor>, String> {
    providers.list()
}

#[tauri::command]
fn list_compatible_video_generation_providers(
    providers: State<'_, VideoProviderRegistry>,
    requirements: GenerationRequirements,
) -> Result<Vec<video_generation::VideoProviderDescriptor>, String> {
    providers.compatible_providers(&requirements)
}

#[tauri::command]
fn create_video_generation_job(
    app: AppHandle,
    store: State<'_, ProjectStore>,
    request: GenerationJobRequest,
) -> Result<GenerationJob, String> {
    video_generation::validate_request(&request)?;
    let storage_root = app
        .path()
        .app_data_dir()
        .map_err(|error| format!("Could not locate local project storage: {error}"))?;
    let connection = store
        .0
        .lock()
        .map_err(|error| format!("Project storage is unavailable: {error}"))?;
    if let Some(scene_id) = request.scene_id.as_deref() {
        validate_generation_scene_reference(&connection, request.project_id, scene_id)?;
    }
    if let Some(image_id) = request.reference_image_id.as_deref() {
        resolve_generation_reference_image(
            &connection,
            &storage_root,
            request.project_id,
            image_id,
        )?;
    }
    video_generation::create_generation_job(&connection, &request)
}

#[tauri::command]
fn list_video_generation_jobs(
    store: State<'_, ProjectStore>,
    project_id: i64,
) -> Result<Vec<GenerationJob>, String> {
    if project_id <= 0 {
        return Err("A valid project is required to list video generation jobs.".to_string());
    }
    let connection = store
        .0
        .lock()
        .map_err(|error| format!("Project storage is unavailable: {error}"))?;
    video_generation::list_generation_jobs(&connection, project_id)
}

#[tauri::command]
fn queue_video_generation_job(
    app: AppHandle,
    store: State<'_, ProjectStore>,
    providers: State<'_, VideoProviderRegistry>,
    job_id: i64,
    user_approved_cost: bool,
) -> Result<GenerationJob, String> {
    let storage_root = app
        .path()
        .app_data_dir()
        .map_err(|error| format!("Could not locate local project storage: {error}"))?;
    let connection = store
        .0
        .lock()
        .map_err(|error| format!("Project storage is unavailable: {error}"))?;
    let job = video_generation::get_generation_job(&connection, job_id)?
        .ok_or_else(|| "Video generation job not found.".to_string())?;
    let reference_image = job
        .request
        .reference_image_id
        .as_deref()
        .map(|image_id| {
            resolve_generation_reference_image(
                &connection,
                &storage_root,
                job.request.project_id,
                image_id,
            )
        })
        .transpose()?;
    let queued = video_generation::queue_generation_job(
        &connection,
        &providers,
        job_id,
        user_approved_cost,
    )?;
    drop(connection);

    let database_path = storage_root.join("lemo-studio.db");
    let worker_storage_root = storage_root.clone();
    let worker_providers = providers.inner().clone();
    let worker_reference_image = reference_image.clone();
    let spawn_result = thread::Builder::new()
        .name(format!("video-generation-{job_id}"))
        .spawn(move || {
            let result = (|| {
                let connection = Connection::open(&database_path)
                    .map_err(|error| format!("Could not open project storage: {error}"))?;
                initialize_schema(&connection)
                    .map_err(|error| format!("Could not initialize project storage: {error}"))?;
                video_generation::process_queued_generation_job(
                    &connection,
                    &worker_providers,
                    job_id,
                    &worker_storage_root,
                    worker_reference_image.as_deref(),
                    OrchestratorConfig::default(),
                )
            })();
            if let Err(error) = result {
                eprintln!("[video-generation] job {job_id} failed: {error}");
            }
        });
    if let Err(error) = spawn_result {
        let message = format!("Could not start the video generation worker: {error}");
        let connection = store
            .0
            .lock()
            .map_err(|lock_error| format!("Project storage is unavailable: {lock_error}"))?;
        video_generation::fail_generation_job(
            &connection,
            job_id,
            "worker_start_failed",
            &message,
        )?;
        return Err(message);
    }
    Ok(queued)
}

#[tauri::command]
fn retry_video_generation_job(
    store: State<'_, ProjectStore>,
    job_id: i64,
) -> Result<GenerationJob, String> {
    let connection = store
        .0
        .lock()
        .map_err(|error| format!("Project storage is unavailable: {error}"))?;
    video_generation::retry_generation_job(&connection, job_id)
}

#[tauri::command]
async fn cancel_video_generation_job(
    app: AppHandle,
    providers: State<'_, VideoProviderRegistry>,
    job_id: i64,
) -> Result<GenerationJob, String> {
    let storage_root = app
        .path()
        .app_data_dir()
        .map_err(|error| format!("Could not locate local project storage: {error}"))?;
    let database_path = storage_root.join("lemo-studio.db");
    let registry = providers.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let connection = Connection::open(&database_path)
            .map_err(|error| format!("Could not open project storage: {error}"))?;
        initialize_schema(&connection)
            .map_err(|error| format!("Could not initialize project storage: {error}"))?;
        video_generation::cancel_generation_job(&connection, &registry, job_id)
    })
    .await
    .map_err(|error| format!("The cancellation worker stopped unexpectedly: {error}"))?
}

fn open_database(path: &Path) -> Result<Connection, Box<dyn std::error::Error>> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let connection = Connection::open(path)?;
    initialize_schema(&connection)?;
    Ok(connection)
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .setup(|app| {
            let database_path = app.path().app_data_dir()?.join("lemo-studio.db");
            let connection = open_database(&database_path)?;
            app.manage(ProjectStore(Mutex::new(connection)));
            app.manage(RenderManager::default());
            let providers = VideoProviderRegistry::default();
            providers.register(Arc::new(gemini_omni::GeminiOmniProvider::unconfigured()))?;
            providers.register(Arc::new(huggingface_wan22::HuggingFaceWan22Provider::new()))?;
            app.manage(providers.clone());
            let recovery_database_path = database_path.clone();
            let recovery_storage_root = app.path().app_data_dir()?;
            let recovery_providers = providers;
            thread::Builder::new()
                .name("video-generation-recovery".to_string())
                .spawn(move || {
                    let result = (|| {
                        let connection = Connection::open(&recovery_database_path)
                            .map_err(|error| error.to_string())?;
                        initialize_schema(&connection).map_err(|error| error.to_string())?;
                        video_generation::recover_interrupted_generation_jobs(
                            &connection,
                            &recovery_providers,
                            &recovery_storage_root,
                            OrchestratorConfig::default(),
                        )
                    })();
                    if let Err(error) = result {
                        eprintln!("[video-generation-recovery] {error}");
                    }
                })?;
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            create_project,
            list_projects,
            generate_local_production_specification,
            resequence_production_specification,
            validate_production_specification,
            save_production_specification,
            read_production_specification_image,
            get_production_specification,
            create_creative_treatment,
            get_creative_treatment,
            save_creative_treatment,
            approve_creative_treatment,
            get_latest_production_render,
            get_affiliate_workflow,
            save_affiliate_workflow,
            read_affiliate_photo,
            remove_photo_background,
            render_affiliate_video,
            get_latest_affiliate_render,
            open_affiliate_render_folder,
            get_motion_graphics_demo_scene,
            render_motion_graphics_video,
            render_production_specification_video,
            analyze_smart_composition,
            build_smart_timeline,
            list_video_generation_providers,
            list_compatible_video_generation_providers,
            create_video_generation_job,
            list_video_generation_jobs,
            queue_video_generation_job,
            retry_video_generation_job,
            cancel_video_generation_job
        ])
        .run(tauri::generate_context!())
        .expect("error while running Lemo Studio");
}

#[cfg(test)]
mod tests {
    use super::{
        AffiliateAudioAsset, AffiliateAudioSettings, AffiliateAudioUpload, AffiliateWorkflow,
        AudioRenderTrack, BASE64, MAX_PRODUCTION_IMAGE_BYTES, PreparedAudio, ProductBrief,
        ProductPhoto, ProductPhotoUpload, ProductionSpecificationRenderRecord, StoryboardScene,
        audio_has_expected_format, create_project_in, expected_audio_path, expected_photo_path,
        ffprobe_json, finalize_render_mp4, get_affiliate_workflow_in, initialize_schema,
        latest_production_render_for_project, list_projects_in, parse_frame_rate,
        parse_renderer_progress, prepare_render_job, probe_audio_duration,
        production_specification_image_path, read_affiliate_photo_in,
        read_production_specification_image_in, registered_audio_path_in,
        save_affiliate_workflow_in, save_production_render_record,
        save_production_specification_image_in,
    };
    use crate::production_specification;
    use base64::Engine;
    use rusqlite::Connection;
    use std::fs;
    use std::path::{Path, PathBuf};
    use std::process::Command;
    use std::sync::atomic::{AtomicU64, Ordering};

    static NEXT_TEST_DIRECTORY: AtomicU64 = AtomicU64::new(0);

    fn test_database() -> Connection {
        let connection = Connection::open_in_memory().expect("open in-memory database");
        initialize_schema(&connection).expect("initialize project schema");
        connection
    }

    fn test_directory() -> std::path::PathBuf {
        std::env::temp_dir().join(format!(
            "lemo-studio-affiliate-test-{}-{}",
            std::process::id(),
            NEXT_TEST_DIRECTORY.fetch_add(1, Ordering::Relaxed)
        ))
    }

    #[test]
    fn restores_only_render_records_owned_by_the_requested_project() {
        let app_data = test_directory();
        let render_root = app_data.join("motion-graphics-renders");
        let mut records = Vec::new();
        for project_id in [1, 2] {
            let directory = render_root.join(format!("render-{project_id}"));
            fs::create_dir_all(&directory).expect("create project render folder");
            let output_path = directory.join("video.mp4");
            fs::write(&output_path, b"fixture MP4").expect("write fixture render");
            records.push(ProductionSpecificationRenderRecord {
                project_id,
                specification_updated_at_unix_ms: 100 + project_id as u64,
                result: crate::motion_graphics::MotionGraphicsRenderResult {
                    output_path: output_path.to_string_lossy().into_owned(),
                    output_directory: directory.to_string_lossy().into_owned(),
                    width: 720,
                    height: 1280,
                    fps: 24,
                    duration_seconds: 15.0,
                    codec: "h264".to_string(),
                    created_at: 1000 + project_id as u64,
                },
            });
        }
        for record in &records {
            save_production_render_record(&render_root, record)
                .expect("save project-scoped render record");
        }

        for project_id in [1, 2] {
            let restored = latest_production_render_for_project(&app_data, project_id, &[])
                .expect("restore project render")
                .expect("project render exists");
            assert_eq!(restored.project_id, project_id);
            assert_eq!(
                restored.result.output_path,
                records[(project_id - 1) as usize].result.output_path
            );
        }
        assert!(
            latest_production_render_for_project(&app_data, 3, &[])
                .expect("query project without render")
                .is_none()
        );
        fs::remove_dir_all(app_data).expect("remove render fixture");
    }

    fn test_ffmpeg_path(directory: &Path) -> Option<std::ffi::OsString> {
        let current_path = std::env::var_os("PATH").unwrap_or_default();
        let mut paths = vec![directory.to_path_buf()];
        paths.extend(std::env::split_paths(&current_path));
        std::env::join_paths(paths).ok()
    }

    fn generate_test_tone(
        directory: &Path,
        file_name: &str,
        frequency: u16,
        duration: u16,
        path: &std::ffi::OsStr,
    ) -> PathBuf {
        let output_path = directory.join(file_name);
        let output = Command::new("ffmpeg")
            .args([
                "-hide_banner",
                "-loglevel",
                "error",
                "-y",
                "-f",
                "lavfi",
                "-i",
                &format!("sine=frequency={frequency}:duration={duration}"),
                "-c:a",
                "pcm_s16le",
            ])
            .arg(&output_path)
            .env("PATH", path)
            .output()
            .expect("start FFmpeg to create test tone");
        assert!(
            output.status.success(),
            "FFmpeg could not create test tone: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        output_path
    }

    fn test_audio_track(
        path: PathBuf,
        source_duration_seconds: f64,
        volume: u8,
        start_offset_ms: u32,
        fade_in_seconds: u16,
        fade_out_seconds: u16,
    ) -> AudioRenderTrack {
        AudioRenderTrack {
            path,
            volume,
            start_offset_ms,
            fade_in_seconds,
            fade_out_seconds,
            source_duration_seconds,
        }
    }

    fn assert_test_render(output_path: &Path, expected_audio: bool, path: &std::ffi::OsStr) {
        let media = ffprobe_json(output_path, Some(path)).expect("probe finalized test render");
        let streams = media["streams"].as_array().expect("streams array");
        let video = streams
            .iter()
            .find(|stream| stream["codec_type"].as_str() == Some("video"))
            .expect("video stream");
        assert_eq!(video["codec_name"].as_str(), Some("h264"));
        assert_eq!(video["width"].as_u64(), Some(1080));
        assert_eq!(video["height"].as_u64(), Some(1920));
        assert_eq!(
            video["avg_frame_rate"].as_str().and_then(parse_frame_rate),
            Some(24.0)
        );
        let duration = media["format"]["duration"]
            .as_str()
            .expect("format duration")
            .parse::<f64>()
            .expect("numeric format duration");
        assert!((duration - 15.0).abs() <= 0.25);
        let audio_streams: Vec<_> = streams
            .iter()
            .filter(|stream| stream["codec_type"].as_str() == Some("audio"))
            .collect();
        assert_eq!(audio_streams.len(), if expected_audio { 1 } else { 0 });
        if expected_audio {
            assert_eq!(audio_streams[0]["codec_name"].as_str(), Some("aac"));
        }
        let decoded = Command::new("ffmpeg")
            .args(["-hide_banner", "-loglevel", "error", "-i"])
            .arg(output_path)
            .args(["-f", "null", "-"])
            .env("PATH", path)
            .output()
            .expect("start FFmpeg to decode test render");
        assert!(
            decoded.status.success(),
            "FFmpeg could not decode test render: {}",
            String::from_utf8_lossy(&decoded.stderr)
        );
    }

    fn test_workflow() -> AffiliateWorkflow {
        AffiliateWorkflow {
            product: ProductBrief {
                product_name: "Ceramic cup".to_string(),
                category: "Homeware".to_string(),
                description: "A hand-finished ceramic cup.".to_string(),
                price: String::new(),
                features: "Hand-finished".to_string(),
                target_audience: String::new(),
                call_to_action: "See the full details".to_string(),
                duration: 30,
                aspect_ratio: "9:16".to_string(),
            },
            photos: vec![ProductPhoto {
                id: "image-1".to_string(),
                file_name: "cup.jpg".to_string(),
                content_type: "image/jpeg".to_string(),
            }],
            script: None,
            scenes: Vec::new(),
            audio: AffiliateAudioSettings::default(),
            status: "product".to_string(),
            motion_mode: "classic".to_string(),
        }
    }

    #[test]
    fn creates_and_lists_projects_in_newest_first_order() {
        let connection = test_database();
        let first = create_project_in(
            &connection,
            "First story",
            "documentary",
            "A quiet portrait.",
        )
        .expect("create first project");
        let second = create_project_in(&connection, "Second story", "affiliate", "")
            .expect("create second project");

        assert_eq!(first.production_type, "documentary");
        assert_eq!(second.name, "Second story");
        let projects = list_projects_in(&connection).expect("list projects");
        assert_eq!(projects.len(), 2);
        assert_eq!(projects[0].id, second.id);
        assert_eq!(projects[1].id, first.id);
    }

    #[test]
    fn rejects_blank_names_and_unsupported_types() {
        let connection = test_database();

        assert!(create_project_in(&connection, "  ", "general", "").is_err());
        assert!(create_project_in(&connection, "Story", "unknown", "").is_err());
        assert!(
            list_projects_in(&connection)
                .expect("list projects")
                .is_empty()
        );
    }

    #[test]
    fn migrates_existing_projects_without_losing_metadata() {
        let connection = Connection::open_in_memory().expect("open legacy database");
        connection
            .execute_batch(
                "CREATE TABLE projects (
                    id INTEGER PRIMARY KEY AUTOINCREMENT,
                    name TEXT NOT NULL,
                    production_type TEXT NOT NULL,
                    description TEXT NOT NULL DEFAULT '',
                    created_at TEXT NOT NULL DEFAULT '2026-01-01 00:00:00'
                );
                INSERT INTO projects (name, production_type, description)
                VALUES ('Existing project', 'general', 'Keep this project');",
            )
            .expect("create legacy projects table");

        initialize_schema(&connection).expect("apply workflow migration");
        initialize_schema(&connection).expect("apply migration again safely");

        let projects = list_projects_in(&connection).expect("read preserved projects");
        assert_eq!(projects.len(), 1);
        assert_eq!(projects[0].name, "Existing project");
        let version: i64 = connection
            .pragma_query_value(None, "user_version", |row| row.get(0))
            .expect("read schema version");
        assert_eq!(version, 7);
        let audio_table_exists: bool = connection
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = 'affiliate_audio_assets')",
                [],
                |row| row.get(0),
            )
            .expect("check audio migration");
        assert!(audio_table_exists);
        let generation_table_exists: bool = connection
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = 'video_generation_jobs')",
                [],
                |row| row.get(0),
            )
            .expect("check video generation migration");
        assert!(generation_table_exists);
        let specification_table_exists: bool = connection
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = 'production_specifications')",
                [],
                |row| row.get(0),
            )
            .expect("check production specification migration");
        assert!(specification_table_exists);
        let treatment_table_exists: bool = connection
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = 'creative_treatments')",
                [],
                |row| row.get(0),
            )
            .expect("check Creative Treatment migration");
        assert!(treatment_table_exists);
    }

    #[test]
    fn upgrades_v5_database_preserving_project_and_generation_job() {
        let connection = Connection::open_in_memory().expect("open version-five database");
        connection
            .execute_batch(
                // The v5 tables include cost columns; v6 adds specifications and v7 treatments.
                "CREATE TABLE projects (
                    id INTEGER PRIMARY KEY AUTOINCREMENT,
                    name TEXT NOT NULL,
                    production_type TEXT NOT NULL,
                    description TEXT NOT NULL DEFAULT '',
                    created_at TEXT NOT NULL DEFAULT '2026-01-01 00:00:00'
                );
                INSERT INTO projects (id, name, production_type, description)
                VALUES (1, 'Existing v5 project', 'general', 'Preserve this project');
                CREATE TABLE video_generation_jobs (
                    id INTEGER PRIMARY KEY AUTOINCREMENT,
                    project_id INTEGER NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
                    scene_id TEXT,
                    request_json TEXT NOT NULL,
                    provider_id TEXT NOT NULL,
                    model_id TEXT NOT NULL,
                    status TEXT NOT NULL,
                    progress INTEGER,
                    provider_job_id TEXT,
                    result_relative_path TEXT,
                    result_metadata_json TEXT,
                    error_code TEXT,
                    error_message TEXT,
                    retry_of_job_id INTEGER,
                    estimated_cost_usd REAL,
                    cost_currency TEXT,
                    cost_approved INTEGER NOT NULL DEFAULT 0,
                    created_at TEXT NOT NULL DEFAULT '2026-01-01 00:00:00',
                    updated_at TEXT NOT NULL DEFAULT '2026-01-01 00:00:00',
                    finished_at TEXT,
                    UNIQUE (provider_id, provider_job_id)
                );
                INSERT INTO video_generation_jobs
                    (id, project_id, request_json, provider_id, model_id, status,
                     estimated_cost_usd, cost_currency, cost_approved)
                VALUES (7, 1, '{\"prompt\":\"existing\"}', 'fixture', 'fixture-model',
                        'failed', 1.25, 'USD', 1);
                PRAGMA user_version = 5;",
            )
            .expect("create version-five schema and existing rows");

        let table_exists_before: bool = connection
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type = 'table'
                 AND name = 'production_specifications')",
                [],
                |row| row.get(0),
            )
            .expect("check v5 specification table");
        assert!(!table_exists_before);

        initialize_schema(&connection).expect("upgrade version-five schema");

        let version: i64 = connection
            .pragma_query_value(None, "user_version", |row| row.get(0))
            .expect("read upgraded schema version");
        assert_eq!(version, 7);
        let table_exists_after: bool = connection
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type = 'table'
                 AND name = 'production_specifications')",
                [],
                |row| row.get(0),
            )
            .expect("check v6 specification table");
        assert!(table_exists_after);
        let treatment_table_exists: bool = connection
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type = 'table'
                 AND name = 'creative_treatments')",
                [],
                |row| row.get(0),
            )
            .expect("check v7 treatment table");
        assert!(treatment_table_exists);

        let project: (String, String) = connection
            .query_row(
                "SELECT name, description FROM projects WHERE id = 1",
                [],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .expect("read preserved project");
        assert_eq!(
            project,
            (
                "Existing v5 project".to_string(),
                "Preserve this project".to_string()
            )
        );

        let job: (
            i64,
            String,
            String,
            String,
            String,
            Option<f64>,
            Option<String>,
            i64,
        ) = connection
            .query_row(
                "SELECT project_id, request_json, provider_id, model_id, status,
                            estimated_cost_usd, cost_currency, cost_approved
                     FROM video_generation_jobs WHERE id = 7",
                [],
                |row| {
                    Ok((
                        row.get(0)?,
                        row.get(1)?,
                        row.get(2)?,
                        row.get(3)?,
                        row.get(4)?,
                        row.get(5)?,
                        row.get(6)?,
                        row.get(7)?,
                    ))
                },
            )
            .expect("read preserved generation job");
        assert_eq!(
            job,
            (
                1,
                "{\"prompt\":\"existing\"}".to_string(),
                "fixture".to_string(),
                "fixture-model".to_string(),
                "failed".to_string(),
                Some(1.25),
                Some("USD".to_string()),
                1
            )
        );
    }

    #[test]
    fn upgrades_v4_generation_jobs_with_cost_approval_columns() {
        let connection = Connection::open_in_memory().expect("open version-four database");
        connection
            .execute_batch(
                "CREATE TABLE projects (
                    id INTEGER PRIMARY KEY AUTOINCREMENT,
                    name TEXT NOT NULL,
                    production_type TEXT NOT NULL,
                    description TEXT NOT NULL DEFAULT '',
                    created_at TEXT NOT NULL DEFAULT '2026-01-01 00:00:00'
                );
                INSERT INTO projects (name, production_type)
                VALUES ('Existing generation project', 'general');
                CREATE TABLE video_generation_jobs (
                    id INTEGER PRIMARY KEY AUTOINCREMENT,
                    project_id INTEGER NOT NULL,
                    scene_id TEXT,
                    request_json TEXT NOT NULL,
                    provider_id TEXT NOT NULL,
                    model_id TEXT NOT NULL,
                    status TEXT NOT NULL,
                    progress INTEGER,
                    provider_job_id TEXT,
                    result_relative_path TEXT,
                    result_metadata_json TEXT,
                    error_code TEXT,
                    error_message TEXT,
                    retry_of_job_id INTEGER,
                    created_at TEXT NOT NULL DEFAULT '2026-01-01 00:00:00',
                    updated_at TEXT NOT NULL DEFAULT '2026-01-01 00:00:00',
                    finished_at TEXT,
                    UNIQUE (provider_id, provider_job_id)
                );
                INSERT INTO video_generation_jobs
                    (project_id, request_json, provider_id, model_id, status)
                VALUES (1, '{}', 'legacy', 'legacy-model', 'draft');
                PRAGMA user_version = 4;",
            )
            .expect("create version-four schema");

        initialize_schema(&connection).expect("upgrade schema");
        let (estimate, currency, approved): (Option<f64>, Option<String>, i64) = connection
            .query_row(
                "SELECT estimated_cost_usd, cost_currency, cost_approved
                 FROM video_generation_jobs",
                [],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )
            .expect("read new cost fields");
        assert_eq!((estimate, currency, approved), (None, None, 0));
        let version: i64 = connection
            .pragma_query_value(None, "user_version", |row| row.get(0))
            .expect("read upgraded schema version");
        assert_eq!(version, 7);
    }

    #[test]
    fn saves_and_reopens_workflow_and_original_photo_copy() {
        let mut connection = test_database();
        let project =
            create_project_in(&connection, "Ceramic cup", "affiliate", "").expect("create project");
        let directory = test_directory();
        let image_bytes = b"\xff\xd8\xfftest image contents";
        let upload = ProductPhotoUpload {
            id: "image-1".to_string(),
            file_name: "cup.jpg".to_string(),
            content_type: "image/jpeg".to_string(),
            base64_data: base64::engine::general_purpose::STANDARD.encode(image_bytes),
        };
        let workflow = test_workflow();

        save_affiliate_workflow_in(
            &mut connection,
            &directory,
            project.id,
            &workflow,
            &[upload],
            &[],
        )
        .expect("save affiliate brief and photo");
        let reopened = get_affiliate_workflow_in(&connection, project.id)
            .expect("read workflow")
            .expect("workflow exists");
        assert_eq!(reopened, workflow);
        assert_eq!(
            read_affiliate_photo_in(&connection, &directory, project.id, "image-1")
                .expect("read saved photo"),
            format!(
                "data:image/jpeg;base64,{}",
                base64::engine::general_purpose::STANDARD.encode(image_bytes)
            )
        );

        fs::remove_dir_all(&directory).expect("clean test image directory");
    }

    #[test]
    fn saves_reopens_and_removes_audio_copies_without_touching_source_files() {
        let mut connection = test_database();
        let project =
            create_project_in(&connection, "Ceramic cup", "affiliate", "").expect("create project");
        let directory = test_directory();
        let source_path = directory.join("source.wav");
        let audio_bytes = b"RIFF0000WAVE test audio";
        fs::create_dir_all(&directory).expect("create test asset directory");
        fs::write(&source_path, audio_bytes).expect("write selected source audio");

        let mut workflow = test_workflow();
        let audio_asset = AffiliateAudioAsset {
            id: "voice-1".to_string(),
            file_name: "voice.wav".to_string(),
            content_type: "audio/wav".to_string(),
            size_bytes: audio_bytes.len() as u64,
            duration_seconds: Some(5),
        };
        workflow.audio.voice_over = Some(audio_asset.clone());
        let image_bytes = b"\xff\xd8\xfftest image contents";
        let photo_upload = ProductPhotoUpload {
            id: "image-1".to_string(),
            file_name: "cup.jpg".to_string(),
            content_type: "image/jpeg".to_string(),
            base64_data: base64::engine::general_purpose::STANDARD.encode(image_bytes),
        };
        let audio_upload = AffiliateAudioUpload {
            id: audio_asset.id.clone(),
            kind: "voiceOver".to_string(),
            file_name: audio_asset.file_name.clone(),
            content_type: audio_asset.content_type.clone(),
            base64_data: base64::engine::general_purpose::STANDARD.encode(audio_bytes),
        };

        save_affiliate_workflow_in(
            &mut connection,
            &directory,
            project.id,
            &workflow,
            &[photo_upload],
            &[audio_upload],
        )
        .expect("save workflow and audio copy");
        let reopened = get_affiliate_workflow_in(&connection, project.id)
            .expect("read workflow")
            .expect("workflow exists");
        assert_eq!(reopened, workflow);
        let stored_path = expected_audio_path(&directory, project.id, "voiceOver", &audio_asset)
            .expect("resolve managed audio copy");
        assert_eq!(
            fs::read(&stored_path).expect("read managed copy"),
            audio_bytes
        );
        assert_eq!(
            registered_audio_path_in(
                &connection,
                &directory,
                project.id,
                "voiceOver",
                &audio_asset
            )
            .expect("validate saved audio path"),
            stored_path
        );
        assert_eq!(
            fs::read(&source_path).expect("read original source"),
            audio_bytes
        );

        workflow.audio.voice_over = None;
        save_affiliate_workflow_in(&mut connection, &directory, project.id, &workflow, &[], &[])
            .expect("remove workflow audio selection");
        assert!(!stored_path.exists());
        assert_eq!(
            fs::read(&source_path).expect("original remains untouched"),
            audio_bytes
        );
        fs::remove_dir_all(&directory).expect("clean test audio directory");
    }

    #[test]
    fn accepts_legacy_workflow_json_without_audio_settings() {
        let mut value = serde_json::to_value(test_workflow()).expect("serialize workflow");
        value
            .as_object_mut()
            .expect("workflow object")
            .remove("audio");
        let reopened: AffiliateWorkflow =
            serde_json::from_value(value).expect("deserialize legacy workflow");
        assert_eq!(reopened.audio, AffiliateAudioSettings::default());
    }

    #[test]
    fn rejects_audio_with_mismatched_file_signature() {
        let mut connection = test_database();
        let project =
            create_project_in(&connection, "Ceramic cup", "affiliate", "").expect("create project");
        let directory = test_directory();
        let audio_bytes = b"not an audio file";
        let mut workflow = test_workflow();
        workflow.photos.clear();
        workflow.audio.voice_over = Some(AffiliateAudioAsset {
            id: "voice-1".to_string(),
            file_name: "voice.wav".to_string(),
            content_type: "audio/wav".to_string(),
            size_bytes: audio_bytes.len() as u64,
            duration_seconds: None,
        });
        let upload = AffiliateAudioUpload {
            id: "voice-1".to_string(),
            kind: "voiceOver".to_string(),
            file_name: "voice.wav".to_string(),
            content_type: "audio/wav".to_string(),
            base64_data: base64::engine::general_purpose::STANDARD.encode(audio_bytes),
        };

        assert!(
            save_affiliate_workflow_in(
                &mut connection,
                &directory,
                project.id,
                &workflow,
                &[],
                &[upload],
            )
            .is_err()
        );
        assert!(
            get_affiliate_workflow_in(&connection, project.id)
                .expect("read workflow")
                .is_none()
        );
        assert!(!directory.exists());
    }

    #[test]
    fn recognizes_supported_audio_file_signatures() {
        assert!(audio_has_expected_format(b"RIFF1234WAVE", "audio/wav"));
        assert!(audio_has_expected_format(b"ID3\x04\x00\x00", "audio/mpeg"));
        assert!(audio_has_expected_format(
            b"\x00\x00\x00\x18ftypM4A \x00\x00\x00\x00",
            "audio/mp4"
        ));
        assert!(audio_has_expected_format(b"\xff\xf1\x50\x80", "audio/aac"));
        assert!(!audio_has_expected_format(b"not audio", "audio/wav"));
    }

    #[test]
    fn rejects_invalid_photo_content_without_saving_workflow() {
        let mut connection = test_database();
        let project =
            create_project_in(&connection, "Ceramic cup", "affiliate", "").expect("create project");
        let directory = test_directory();
        let upload = ProductPhotoUpload {
            id: "image-1".to_string(),
            file_name: "cup.jpg".to_string(),
            content_type: "image/jpeg".to_string(),
            base64_data: base64::engine::general_purpose::STANDARD.encode(b"not an image"),
        };

        assert!(
            save_affiliate_workflow_in(
                &mut connection,
                &directory,
                project.id,
                &test_workflow(),
                &[upload],
                &[],
            )
            .is_err()
        );
        assert!(
            get_affiliate_workflow_in(&connection, project.id)
                .expect("read workflow")
                .is_none()
        );
        assert!(!directory.exists());
    }

    #[test]
    fn parses_only_measurable_renderer_frame_progress() {
        assert_eq!(parse_renderer_progress("w0 60/360 5s"), Some((60, 360)));
        assert_eq!(parse_renderer_progress("w0 360/360 14s"), Some((360, 360)));
        assert_eq!(
            parse_renderer_progress("done output.mp4 360 frames 14s"),
            None
        );
        assert_eq!(parse_renderer_progress("w0 361/360 14s"), None);
    }

    #[test]
    fn finalizes_audio_matrix_when_test_media_is_configured() {
        let Some(video_path) = std::env::var_os("LEMO_STUDIO_AUDIO_TEST_VIDEO") else {
            eprintln!("Set LEMO_STUDIO_AUDIO_TEST_VIDEO to run the FFmpeg audio matrix.");
            return;
        };
        let Some(ffmpeg_directory) = std::env::var_os("LEMO_STUDIO_FFMPEG_DIR") else {
            eprintln!("Set LEMO_STUDIO_FFMPEG_DIR to run the FFmpeg audio matrix.");
            return;
        };
        let ffmpeg_directory = PathBuf::from(ffmpeg_directory);
        assert!(ffmpeg_directory.is_dir(), "configured FFmpeg folder exists");
        let path = test_ffmpeg_path(&ffmpeg_directory).expect("prepare test FFmpeg PATH");
        let video_path = PathBuf::from(video_path);
        assert!(video_path.is_file(), "configured test video exists");
        let directory = test_directory();
        fs::create_dir_all(&directory).expect("create audio-matrix directory");

        let short_voice = generate_test_tone(&directory, "voice-short.wav", 440, 3, &path);
        let regular_voice = generate_test_tone(&directory, "voice-regular.wav", 440, 12, &path);
        let long_voice = generate_test_tone(&directory, "voice-long.wav", 440, 25, &path);
        let short_music = generate_test_tone(&directory, "music-short.wav", 220, 3, &path);
        let long_music = generate_test_tone(&directory, "music-long.wav", 220, 25, &path);

        let short_voice_duration =
            probe_audio_duration(&short_voice, Some(&path)).expect("probe short voice-over");
        let regular_voice_duration =
            probe_audio_duration(&regular_voice, Some(&path)).expect("probe regular voice-over");
        let long_voice_duration =
            probe_audio_duration(&long_voice, Some(&path)).expect("probe long voice-over");
        let short_music_duration =
            probe_audio_duration(&short_music, Some(&path)).expect("probe short music");
        let long_music_duration =
            probe_audio_duration(&long_music, Some(&path)).expect("probe long music");

        let cases = [
            (
                "voice-and-music",
                PreparedAudio {
                    voice_over: Some(test_audio_track(
                        short_voice.clone(),
                        short_voice_duration,
                        100,
                        250,
                        0,
                        0,
                    )),
                    music: Some(test_audio_track(
                        long_music.clone(),
                        long_music_duration,
                        18,
                        0,
                        2,
                        3,
                    )),
                },
                true,
            ),
            (
                "voice-only",
                PreparedAudio {
                    voice_over: Some(test_audio_track(
                        regular_voice,
                        regular_voice_duration,
                        100,
                        0,
                        0,
                        0,
                    )),
                    music: None,
                },
                true,
            ),
            (
                "music-only",
                PreparedAudio {
                    voice_over: None,
                    music: Some(test_audio_track(
                        long_music,
                        long_music_duration,
                        18,
                        0,
                        1,
                        2,
                    )),
                },
                true,
            ),
            ("video-only", PreparedAudio::default(), false),
            (
                "audio-shorter-than-video",
                PreparedAudio {
                    voice_over: None,
                    music: Some(test_audio_track(
                        short_music,
                        short_music_duration,
                        18,
                        0,
                        1,
                        1,
                    )),
                },
                true,
            ),
            (
                "audio-longer-than-video",
                PreparedAudio {
                    voice_over: Some(test_audio_track(
                        long_voice,
                        long_voice_duration,
                        100,
                        0,
                        0,
                        0,
                    )),
                    music: None,
                },
                true,
            ),
        ];

        for (case_name, audio, expected_audio) in cases {
            let output_path = directory.join(format!("{case_name}.mp4"));
            let has_audio = finalize_render_mp4(&video_path, &output_path, 15, &audio, Some(&path))
                .unwrap_or_else(|error| panic!("finalize {case_name}: {error}"));
            assert_eq!(has_audio, expected_audio, "{case_name} audio flag");
            assert_test_render(&output_path, expected_audio, &path);
        }

        fs::remove_dir_all(&directory).expect("clean audio-matrix directory");
    }

    #[test]
    fn prepares_render_job_with_ordered_scenes_and_unchanged_photo_copies() {
        let project_id = 7;
        let directory = test_directory();
        let image_bytes = base64::engine::general_purpose::STANDARD
            .decode("iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAIAAACQd1PeAAAADUlEQVR4nGP4z8AAAAMBAQDJ/pLvAAAAAElFTkSuQmCC")
            .expect("decode tiny PNG fixture");
        let photos: Vec<ProductPhoto> = (1..=3)
            .map(|index| ProductPhoto {
                id: format!("photo-{index}"),
                file_name: format!("vaseline-{index}.png"),
                content_type: "image/png".to_string(),
            })
            .collect();
        for photo in &photos {
            let source = expected_photo_path(&directory, project_id, photo)
                .expect("resolve project photo path");
            fs::create_dir_all(source.parent().expect("photo parent"))
                .expect("create project photo folder");
            fs::write(source, &image_bytes).expect("write product photo fixture");
        }

        let mut workflow = test_workflow();
        workflow.product.product_name = "Vaseline".to_string();
        workflow.product.duration = 15;
        workflow.product.aspect_ratio = "9:16".to_string();
        workflow.photos = photos;
        workflow.status = "preview".to_string();
        workflow.scenes = vec![
            StoryboardScene {
                id: "scene-1".to_string(),
                title: "Opening".to_string(),
                duration: 5,
                image_id: Some("photo-1".to_string()),
                visual_description: "Product image one".to_string(),
                camera_movement: "zoom".to_string(),
                on_screen_text: "Vaseline".to_string(),
                narration: String::new(),
                transition: "cut".to_string(),
                style: String::new(),
            },
            StoryboardScene {
                id: "scene-2".to_string(),
                title: "Detail".to_string(),
                duration: 5,
                image_id: Some("photo-2".to_string()),
                visual_description: "Product image two".to_string(),
                camera_movement: "pan".to_string(),
                on_screen_text: "Vaseline".to_string(),
                narration: String::new(),
                transition: "dissolve".to_string(),
                style: String::new(),
            },
            StoryboardScene {
                id: "scene-3".to_string(),
                title: "Closing".to_string(),
                duration: 5,
                image_id: Some("photo-3".to_string()),
                visual_description: "Product image three".to_string(),
                camera_movement: "static".to_string(),
                on_screen_text: "Vaseline".to_string(),
                narration: String::new(),
                transition: "fade".to_string(),
                style: String::new(),
            },
        ];

        let (render_directory, total_frames, audio) = prepare_render_job(
            &directory,
            project_id,
            &workflow,
            &std::collections::HashMap::new(),
        )
        .expect("prepare render job");
        assert_eq!(total_frames, 360);
        assert!(audio.voice_over.is_none());
        assert!(audio.music.is_none());
        let render_data: serde_json::Value = serde_json::from_slice(
            &fs::read(render_directory.join("render.json")).expect("read render data"),
        )
        .expect("parse render data");
        assert_eq!(render_data["durationSeconds"], 15);
        assert_eq!(
            render_data["scenes"][0]["image"],
            "assets/photo-photo-1.png"
        );
        assert_eq!(render_data["scenes"][1]["cameraMovement"], "pan");
        assert_eq!(render_data["scenes"][1]["transition"], "dissolve");
        assert_eq!(render_data["scenes"][2]["onScreenText"], "Vaseline");
        assert!(render_directory.join("index.html").is_file());
        for index in 1..=3 {
            assert_eq!(
                fs::read(
                    render_directory
                        .join("assets")
                        .join(format!("photo-photo-{index}.png"))
                )
                .expect("read copied photo"),
                image_bytes
            );
        }

        fs::remove_dir_all(&directory).expect("clean render fixture directory");
    }

    #[test]
    fn production_specification_images_persist_outside_sqlite_and_restore_on_reopen() {
        let directory = test_directory();
        let image = production_specification::ProductImageReference {
            id: "image-1-product".to_string(),
            file_name: "product.png".to_string(),
            content_type: "image/png".to_string(),
            width: 1,
            height: 1,
        };
        let bytes = b"\x89PNG\r\n\x1a\nimage-fixture";

        save_production_specification_image_in(&directory, 7, &image, bytes)
            .expect("save managed production image");
        let restored = read_production_specification_image_in(&directory, 7, &image)
            .expect("read managed production image")
            .expect("saved image exists");
        assert_eq!(
            BASE64.decode(restored).expect("decode restored image"),
            bytes
        );
        assert!(
            production_specification_image_path(&directory, 7, &image)
                .expect("resolve managed image")
                .is_file()
        );

        fs::remove_dir_all(&directory).expect("clean managed image fixture");
    }

    #[test]
    fn missing_production_specification_image_is_a_recoverable_preview_state() {
        let directory = test_directory();
        let image = production_specification::ProductImageReference {
            id: "image-1-product".to_string(),
            file_name: "product.png".to_string(),
            content_type: "image/png".to_string(),
            width: 1,
            height: 1,
        };
        assert_eq!(
            read_production_specification_image_in(&directory, 7, &image)
                .expect("missing image is not an I/O failure"),
            None
        );
        assert!(!directory.exists());
    }

    #[test]
    fn production_specification_image_upload_enforces_file_size_and_path_safe_ids() {
        let directory = test_directory();
        let mut image = production_specification::ProductImageReference {
            id: "../outside".to_string(),
            file_name: "product.png".to_string(),
            content_type: "image/png".to_string(),
            width: 1,
            height: 1,
        };
        assert!(production_specification_image_path(&directory, 7, &image).is_err());
        image.id = "image-1-product".to_string();
        let oversized = vec![0; MAX_PRODUCTION_IMAGE_BYTES + 1];
        assert!(
            save_production_specification_image_in(&directory, 7, &image, &oversized)
                .unwrap_err()
                .contains("25 MB")
        );
        assert!(!directory.exists());
    }
}
