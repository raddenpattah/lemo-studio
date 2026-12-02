use rusqlite::{Connection, OptionalExtension, Row, params};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs::{self, File};
use std::io::Read;
use std::path::Path;
use std::sync::{Arc, RwLock};
use std::thread;
use std::time::{Duration, Instant};

const MAX_PROMPT_LENGTH: usize = 10_000;
const MAX_OUTPUT_BYTES: u64 = 2 * 1024 * 1024 * 1024;
const MAX_POLL_RETRIES: u8 = 3;

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum GenerationMode {
    TextToVideo,
    ImageToVideo,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum GenerationJobStatus {
    Draft,
    Queued,
    Submitting,
    Processing,
    Downloading,
    Succeeded,
    Failed,
    Cancelled,
}

impl GenerationJobStatus {
    fn as_str(&self) -> &'static str {
        match self {
            Self::Draft => "draft",
            Self::Queued => "queued",
            Self::Submitting => "submitting",
            Self::Processing => "processing",
            Self::Downloading => "downloading",
            Self::Succeeded => "succeeded",
            Self::Failed => "failed",
            Self::Cancelled => "cancelled",
        }
    }

    fn parse(value: &str) -> Result<Self, String> {
        match value {
            "draft" => Ok(Self::Draft),
            "queued" => Ok(Self::Queued),
            "submitting" => Ok(Self::Submitting),
            "processing" => Ok(Self::Processing),
            "downloading" => Ok(Self::Downloading),
            "succeeded" => Ok(Self::Succeeded),
            "failed" => Ok(Self::Failed),
            "cancelled" => Ok(Self::Cancelled),
            _ => Err(format!("Unknown video generation job status: {value}")),
        }
    }

    fn is_terminal(&self) -> bool {
        matches!(self, Self::Succeeded | Self::Failed | Self::Cancelled)
    }
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct GenerationJobRequest {
    pub project_id: i64,
    pub scene_id: Option<String>,
    pub prompt: String,
    pub negative_prompt: Option<String>,
    pub reference_image_id: Option<String>,
    pub duration_seconds: u32,
    pub aspect_ratio: String,
    pub resolution: String,
    pub mode: GenerationMode,
    pub provider_id: String,
    pub model_id: String,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct GenerationJob {
    pub id: i64,
    pub request: GenerationJobRequest,
    pub status: GenerationJobStatus,
    pub progress: Option<u8>,
    pub provider_job_id: Option<String>,
    pub result_relative_path: Option<String>,
    pub result_metadata: Option<VideoOutputMetadata>,
    pub error: Option<GenerationJobError>,
    pub retry_of_job_id: Option<i64>,
    pub estimated_cost_usd: Option<f64>,
    pub cost_currency: Option<String>,
    pub cost_approved: bool,
    pub created_at: String,
    pub updated_at: String,
    pub finished_at: Option<String>,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct GenerationJobError {
    pub code: String,
    pub message: String,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct VideoOutputMetadata {
    pub content_type: String,
    pub file_size_bytes: u64,
    pub duration_seconds: u32,
    pub width: u32,
    pub height: u32,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ProviderCostQuota {
    pub estimated_cost: Option<f64>,
    pub currency: Option<String>,
    pub quota_remaining: Option<u64>,
    pub quota_unit: Option<String>,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ProviderPriceRate {
    pub resolution: String,
    pub usd_per_second: f64,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ProviderPricing {
    pub rates_per_second: Vec<ProviderPriceRate>,
    pub source_url: String,
    pub verified_on: String,
    pub note: String,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ProviderCostPolicy {
    Free,
    MayIncurCost,
    Unknown,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ProviderAvailability {
    Available,
    Unavailable,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ProviderConfigurationStatus {
    Ready,
    NeedsConfiguration,
    NotRequired,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct VideoProviderCapabilities {
    pub models: Vec<String>,
    pub modes: Vec<GenerationMode>,
    pub aspect_ratios: Vec<String>,
    pub min_duration_seconds: u32,
    pub max_duration_seconds: u32,
    pub resolutions: Vec<String>,
    pub supports_cancellation: bool,
    pub supports_audio_generation: bool,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct VideoProviderDescriptor {
    pub id: String,
    pub display_name: String,
    pub availability: ProviderAvailability,
    pub configuration_status: ProviderConfigurationStatus,
    pub capabilities: VideoProviderCapabilities,
    pub cost_policy: ProviderCostPolicy,
    pub cost_quota: Option<ProviderCostQuota>,
    pub pricing: Option<ProviderPricing>,
    pub mock_only: bool,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct GenerationRequirements {
    pub mode: GenerationMode,
    pub duration_seconds: u32,
    pub aspect_ratio: String,
    pub resolution: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProviderError {
    pub code: String,
    pub message: String,
    pub retryable: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ProviderJobStatus {
    Queued,
    Processing { progress: Option<u8> },
    Succeeded,
    Failed { code: String, message: String },
    Cancelled,
}

pub trait VideoGenerationProvider: Send + Sync {
    fn descriptor(&self) -> VideoProviderDescriptor;
    fn submit(
        &self,
        request: &GenerationJobRequest,
        reference_image: Option<&Path>,
    ) -> Result<String, ProviderError>;
    fn poll(&self, provider_job_id: &str) -> Result<ProviderJobStatus, ProviderError>;
    fn cancel(&self, provider_job_id: &str) -> Result<(), ProviderError>;
    fn download_result(
        &self,
        provider_job_id: &str,
        request: &GenerationJobRequest,
        destination: &Path,
    ) -> Result<VideoOutputMetadata, ProviderError>;
}

#[derive(Clone, Default)]
pub struct VideoProviderRegistry(Arc<RwLock<HashMap<String, Arc<dyn VideoGenerationProvider>>>>);

impl VideoProviderRegistry {
    pub fn register(&self, provider: Arc<dyn VideoGenerationProvider>) -> Result<(), String> {
        let descriptor = provider.descriptor();
        validate_descriptor(&descriptor)?;
        let mut providers = self
            .0
            .write()
            .map_err(|error| format!("Video provider registry is unavailable: {error}"))?;
        if providers.contains_key(&descriptor.id) {
            return Err(format!(
                "Video provider “{}” is already registered.",
                descriptor.id
            ));
        }
        providers.insert(descriptor.id, provider);
        Ok(())
    }

    pub fn list(&self) -> Result<Vec<VideoProviderDescriptor>, String> {
        let providers = self
            .0
            .read()
            .map_err(|error| format!("Video provider registry is unavailable: {error}"))?;
        let mut descriptors = providers
            .values()
            .map(|provider| provider.descriptor())
            .collect::<Vec<_>>();
        descriptors.sort_by(|left, right| left.id.cmp(&right.id));
        Ok(descriptors)
    }

    pub fn compatible_providers(
        &self,
        requirements: &GenerationRequirements,
    ) -> Result<Vec<VideoProviderDescriptor>, String> {
        let providers = self
            .0
            .read()
            .map_err(|error| format!("Video provider registry is unavailable: {error}"))?;
        let mut descriptors = providers
            .values()
            .map(|provider| provider.descriptor())
            .filter(|descriptor| {
                let capabilities = &descriptor.capabilities;
                descriptor.availability == ProviderAvailability::Available
                    && descriptor.configuration_status
                        != ProviderConfigurationStatus::NeedsConfiguration
                    && capabilities.modes.contains(&requirements.mode)
                    && capabilities
                        .aspect_ratios
                        .contains(&requirements.aspect_ratio)
                    && capabilities.resolutions.contains(&requirements.resolution)
                    && (capabilities.min_duration_seconds..=capabilities.max_duration_seconds)
                        .contains(&requirements.duration_seconds)
            })
            .collect::<Vec<_>>();
        descriptors.sort_by(|left, right| left.id.cmp(&right.id));
        Ok(descriptors)
    }

    fn get(&self, provider_id: &str) -> Result<Arc<dyn VideoGenerationProvider>, String> {
        self.0
            .read()
            .map_err(|error| format!("Video provider registry is unavailable: {error}"))?
            .get(provider_id)
            .cloned()
            .ok_or_else(|| format!("Video provider “{provider_id}” is not registered."))
    }
}

#[derive(Clone, Copy, Debug)]
pub struct OrchestratorConfig {
    pub poll_interval: Duration,
    pub timeout: Duration,
}

impl Default for OrchestratorConfig {
    fn default() -> Self {
        Self {
            poll_interval: Duration::from_secs(2),
            timeout: Duration::from_secs(30 * 60),
        }
    }
}

struct RawGenerationJob {
    id: i64,
    request_json: String,
    status: String,
    progress: Option<i64>,
    provider_job_id: Option<String>,
    result_relative_path: Option<String>,
    result_metadata_json: Option<String>,
    error_code: Option<String>,
    error_message: Option<String>,
    retry_of_job_id: Option<i64>,
    estimated_cost_usd: Option<f64>,
    cost_currency: Option<String>,
    cost_approved: bool,
    created_at: String,
    updated_at: String,
    finished_at: Option<String>,
}

fn raw_job_from_row(row: &Row<'_>) -> rusqlite::Result<RawGenerationJob> {
    Ok(RawGenerationJob {
        id: row.get(0)?,
        request_json: row.get(1)?,
        status: row.get(2)?,
        progress: row.get(3)?,
        provider_job_id: row.get(4)?,
        result_relative_path: row.get(5)?,
        result_metadata_json: row.get(6)?,
        error_code: row.get(7)?,
        error_message: row.get(8)?,
        retry_of_job_id: row.get(9)?,
        estimated_cost_usd: row.get(10)?,
        cost_currency: row.get(11)?,
        cost_approved: row.get(12)?,
        created_at: row.get(13)?,
        updated_at: row.get(14)?,
        finished_at: row.get(15)?,
    })
}

fn decode_job(raw: RawGenerationJob) -> Result<GenerationJob, String> {
    let request = serde_json::from_str(&raw.request_json)
        .map_err(|error| format!("Stored generation request is invalid: {error}"))?;
    let result_metadata = raw
        .result_metadata_json
        .map(|json| {
            serde_json::from_str(&json)
                .map_err(|error| format!("Stored video metadata is invalid: {error}"))
        })
        .transpose()?;
    let progress = raw
        .progress
        .map(|value| {
            u8::try_from(value).map_err(|error| format!("Stored progress is invalid: {error}"))
        })
        .transpose()?;
    let error = match (raw.error_code, raw.error_message) {
        (Some(code), Some(message)) => Some(GenerationJobError { code, message }),
        (None, None) => None,
        _ => return Err("Stored generation error details are incomplete.".to_string()),
    };
    Ok(GenerationJob {
        id: raw.id,
        request,
        status: GenerationJobStatus::parse(&raw.status)?,
        progress,
        provider_job_id: raw.provider_job_id,
        result_relative_path: raw.result_relative_path,
        result_metadata,
        error,
        retry_of_job_id: raw.retry_of_job_id,
        estimated_cost_usd: raw.estimated_cost_usd,
        cost_currency: raw.cost_currency,
        cost_approved: raw.cost_approved,
        created_at: raw.created_at,
        updated_at: raw.updated_at,
        finished_at: raw.finished_at,
    })
}

pub fn validate_request(request: &GenerationJobRequest) -> Result<(), String> {
    if request.project_id <= 0 {
        return Err("A valid project is required for video generation.".to_string());
    }
    if request.prompt.trim().is_empty() || request.prompt.len() > MAX_PROMPT_LENGTH {
        return Err(format!(
            "The prompt must contain 1 to {MAX_PROMPT_LENGTH} characters."
        ));
    }
    if request
        .negative_prompt
        .as_ref()
        .is_some_and(|prompt| prompt.len() > MAX_PROMPT_LENGTH)
    {
        return Err(format!(
            "The negative prompt cannot exceed {MAX_PROMPT_LENGTH} characters."
        ));
    }
    if request.duration_seconds == 0
        || request.aspect_ratio.trim().is_empty()
        || request.resolution.trim().is_empty()
        || request.provider_id.trim().is_empty()
        || request.model_id.trim().is_empty()
    {
        return Err("Duration, format, provider, and model are required.".to_string());
    }
    if request
        .scene_id
        .as_ref()
        .is_some_and(|id| !is_safe_identifier(id))
        || request
            .reference_image_id
            .as_ref()
            .is_some_and(|id| !is_safe_identifier(id))
    {
        return Err(
            "Scene and reference image identifiers must be valid local asset IDs.".to_string(),
        );
    }
    if request.mode == GenerationMode::ImageToVideo && request.reference_image_id.is_none() {
        return Err("Image-to-video jobs require a saved reference image.".to_string());
    }
    Ok(())
}

fn is_safe_identifier(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 64
        && value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
}

fn is_safe_provider_id(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 64
        && value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
}

fn validate_descriptor(descriptor: &VideoProviderDescriptor) -> Result<(), String> {
    if !is_safe_provider_id(&descriptor.id) || descriptor.display_name.trim().is_empty() {
        return Err("A video provider needs a valid ID and display name.".to_string());
    }
    let capabilities = &descriptor.capabilities;
    if capabilities.min_duration_seconds == 0
        || capabilities.max_duration_seconds < capabilities.min_duration_seconds
        || capabilities.models.is_empty()
        || capabilities.modes.is_empty()
        || capabilities.aspect_ratios.is_empty()
        || capabilities.resolutions.is_empty()
    {
        return Err(format!(
            "Video provider “{}” has incomplete capabilities.",
            descriptor.id
        ));
    }
    if descriptor
        .cost_quota
        .as_ref()
        .and_then(|cost| cost.estimated_cost)
        .is_some_and(|amount| !amount.is_finite() || amount < 0.0)
    {
        return Err("Provider cost estimates must be finite and non-negative.".to_string());
    }
    Ok(())
}

fn validate_capability_match(
    request: &GenerationJobRequest,
    descriptor: &VideoProviderDescriptor,
) -> Result<(), String> {
    if descriptor.availability != ProviderAvailability::Available {
        return Err(format!(
            "Video provider “{}” is unavailable.",
            descriptor.id
        ));
    }
    if descriptor.configuration_status == ProviderConfigurationStatus::NeedsConfiguration {
        return Err(format!(
            "Video provider “{}” needs configuration before it can be used.",
            descriptor.id
        ));
    }
    let capabilities = &descriptor.capabilities;
    if !capabilities.models.contains(&request.model_id)
        || !capabilities.modes.contains(&request.mode)
        || !capabilities.aspect_ratios.contains(&request.aspect_ratio)
        || !capabilities.resolutions.contains(&request.resolution)
        || request.duration_seconds < capabilities.min_duration_seconds
        || request.duration_seconds > capabilities.max_duration_seconds
    {
        return Err(format!(
            "Video provider “{}” does not support this model or generation request.",
            descriptor.id
        ));
    }
    Ok(())
}

fn transition_is_allowed(from: &GenerationJobStatus, to: &GenerationJobStatus) -> bool {
    matches!(
        (from, to),
        (GenerationJobStatus::Draft, GenerationJobStatus::Queued)
            | (GenerationJobStatus::Draft, GenerationJobStatus::Cancelled)
            | (GenerationJobStatus::Queued, GenerationJobStatus::Submitting)
            | (GenerationJobStatus::Queued, GenerationJobStatus::Failed)
            | (GenerationJobStatus::Queued, GenerationJobStatus::Cancelled)
            | (
                GenerationJobStatus::Submitting,
                GenerationJobStatus::Processing
            )
            | (GenerationJobStatus::Submitting, GenerationJobStatus::Failed)
            | (
                GenerationJobStatus::Submitting,
                GenerationJobStatus::Cancelled
            )
            | (
                GenerationJobStatus::Processing,
                GenerationJobStatus::Processing
            )
            | (
                GenerationJobStatus::Processing,
                GenerationJobStatus::Downloading
            )
            | (GenerationJobStatus::Processing, GenerationJobStatus::Failed)
            | (
                GenerationJobStatus::Processing,
                GenerationJobStatus::Cancelled
            )
            | (
                GenerationJobStatus::Downloading,
                GenerationJobStatus::Succeeded
            )
            | (
                GenerationJobStatus::Downloading,
                GenerationJobStatus::Failed
            )
            | (
                GenerationJobStatus::Downloading,
                GenerationJobStatus::Cancelled
            )
    )
}

pub fn create_generation_job(
    connection: &Connection,
    request: &GenerationJobRequest,
) -> Result<GenerationJob, String> {
    insert_generation_job(connection, request, None)
}

fn insert_generation_job(
    connection: &Connection,
    request: &GenerationJobRequest,
    retry_of_job_id: Option<i64>,
) -> Result<GenerationJob, String> {
    validate_request(request)?;
    let project_exists: bool = connection
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM projects WHERE id = ?1)",
            [request.project_id],
            |row| row.get(0),
        )
        .map_err(|error| error.to_string())?;
    if !project_exists {
        return Err("The selected project does not exist.".to_string());
    }
    let request_json = serde_json::to_string(request)
        .map_err(|error| format!("Could not encode generation request: {error}"))?;
    connection
        .execute(
            "INSERT INTO video_generation_jobs
             (project_id, scene_id, request_json, provider_id, model_id, status, retry_of_job_id)
             VALUES (?1, ?2, ?3, ?4, ?5, 'draft', ?6)",
            params![
                request.project_id,
                request.scene_id,
                request_json,
                request.provider_id,
                request.model_id,
                retry_of_job_id,
            ],
        )
        .map_err(|error| format!("Could not save video generation job: {error}"))?;
    get_generation_job(connection, connection.last_insert_rowid())?
        .ok_or_else(|| "The new video generation job could not be loaded.".to_string())
}

pub fn get_generation_job(
    connection: &Connection,
    job_id: i64,
) -> Result<Option<GenerationJob>, String> {
    let raw = connection
        .query_row(
            "SELECT id, request_json, status, progress, provider_job_id,
                    result_relative_path, result_metadata_json, error_code, error_message,
                    retry_of_job_id, estimated_cost_usd, cost_currency, cost_approved,
                    created_at, updated_at, finished_at
             FROM video_generation_jobs WHERE id = ?1",
            [job_id],
            raw_job_from_row,
        )
        .optional()
        .map_err(|error| error.to_string())?;
    raw.map(decode_job).transpose()
}

pub fn list_generation_jobs(
    connection: &Connection,
    project_id: i64,
) -> Result<Vec<GenerationJob>, String> {
    let mut statement = connection
        .prepare(
            "SELECT id, request_json, status, progress, provider_job_id,
                    result_relative_path, result_metadata_json, error_code, error_message,
                    retry_of_job_id, estimated_cost_usd, cost_currency, cost_approved,
                    created_at, updated_at, finished_at
             FROM video_generation_jobs WHERE project_id = ?1 ORDER BY id DESC",
        )
        .map_err(|error| error.to_string())?;
    let rows = statement
        .query_map([project_id], raw_job_from_row)
        .map_err(|error| error.to_string())?;
    rows.map(|row| row.map_err(|error| error.to_string()).and_then(decode_job))
        .collect()
}

pub fn queue_generation_job(
    connection: &Connection,
    registry: &VideoProviderRegistry,
    job_id: i64,
    user_approved_cost: bool,
) -> Result<GenerationJob, String> {
    let job = get_generation_job(connection, job_id)?
        .ok_or_else(|| "Video generation job not found.".to_string())?;
    if job.status != GenerationJobStatus::Draft {
        return Err("Only a draft generation job can be queued.".to_string());
    }
    validate_request(&job.request)?;
    let provider = registry.get(&job.request.provider_id)?;
    let descriptor = provider.descriptor();
    validate_capability_match(&job.request, &descriptor)?;
    let estimated_cost_usd = estimate_generation_cost(&job.request, &descriptor);
    let approval_required = match descriptor.cost_policy {
        ProviderCostPolicy::Free => estimated_cost_usd.is_some_and(|amount| amount > 0.0),
        ProviderCostPolicy::MayIncurCost | ProviderCostPolicy::Unknown => true,
    };
    if !user_approved_cost && approval_required {
        return Err(
            "Explicit user approval is required before this provider can incur a cost.".to_string(),
        );
    }
    let currency = descriptor.pricing.as_ref().map(|_| "USD").or_else(|| {
        descriptor
            .cost_quota
            .as_ref()
            .and_then(|cost| cost.currency.as_deref())
    });
    connection
        .execute(
            "UPDATE video_generation_jobs
             SET estimated_cost_usd = ?1, cost_approved = ?2
             WHERE id = ?3 AND status = 'draft'",
            params![estimated_cost_usd, user_approved_cost, job_id,],
        )
        .map_err(|error| format!("Could not save cost approval: {error}"))?;
    if let Some(currency) = currency {
        connection
            .execute(
                "UPDATE video_generation_jobs SET cost_currency = ?1 WHERE id = ?2 AND status = 'draft'",
                params![currency, job_id],
            )
            .map_err(|error| format!("Could not save cost currency: {error}"))?;
    }
    set_job_status(
        connection,
        job_id,
        GenerationJobStatus::Queued,
        None,
        None,
        None,
        None,
        None,
    )
}

pub fn estimate_generation_cost(
    request: &GenerationJobRequest,
    descriptor: &VideoProviderDescriptor,
) -> Option<f64> {
    let rate = descriptor
        .pricing
        .as_ref()?
        .rates_per_second
        .iter()
        .find(|rate| rate.resolution == request.resolution)?;
    Some(rate.usd_per_second * f64::from(request.duration_seconds))
}

pub fn retry_generation_job(connection: &Connection, job_id: i64) -> Result<GenerationJob, String> {
    let previous = get_generation_job(connection, job_id)?
        .ok_or_else(|| "Video generation job not found.".to_string())?;
    if previous.status != GenerationJobStatus::Failed {
        return Err("Only a failed generation job can be retried.".to_string());
    }
    insert_generation_job(connection, &previous.request, Some(previous.id))
}

fn set_job_status(
    connection: &Connection,
    job_id: i64,
    next: GenerationJobStatus,
    progress: Option<u8>,
    provider_job_id: Option<&str>,
    result_relative_path: Option<&str>,
    result_metadata: Option<&VideoOutputMetadata>,
    error: Option<&GenerationJobError>,
) -> Result<GenerationJob, String> {
    let current = get_generation_job(connection, job_id)?
        .ok_or_else(|| "Video generation job not found.".to_string())?;
    if !transition_is_allowed(&current.status, &next) {
        return Err(format!(
            "Invalid video generation transition: {} → {}.",
            current.status.as_str(),
            next.as_str()
        ));
    }
    let metadata_json = result_metadata
        .map(serde_json::to_string)
        .transpose()
        .map_err(|error| format!("Could not encode output metadata: {error}"))?;
    let changed = connection
        .execute(
            "UPDATE video_generation_jobs
             SET status = ?1,
                 progress = COALESCE(?2, progress),
                 provider_job_id = COALESCE(?3, provider_job_id),
                 result_relative_path = COALESCE(?4, result_relative_path),
                 result_metadata_json = COALESCE(?5, result_metadata_json),
                 error_code = ?6,
                 error_message = ?7,
                 updated_at = strftime('%Y-%m-%d %H:%M:%S', 'now'),
                 finished_at = CASE
                     WHEN ?1 IN ('succeeded', 'failed', 'cancelled')
                     THEN strftime('%Y-%m-%d %H:%M:%S', 'now')
                     ELSE finished_at
                 END
             WHERE id = ?8 AND status = ?9",
            params![
                next.as_str(),
                progress.map(i64::from),
                provider_job_id,
                result_relative_path,
                metadata_json,
                error.map(|value| value.code.as_str()),
                error.map(|value| value.message.as_str()),
                job_id,
                current.status.as_str(),
            ],
        )
        .map_err(|error| error.to_string())?;
    if changed != 1 {
        return Err(
            "The video generation job changed before this update could be saved.".to_string(),
        );
    }
    get_generation_job(connection, job_id)?
        .ok_or_else(|| "Video generation job not found after its update.".to_string())
}

pub fn fail_generation_job(
    connection: &Connection,
    job_id: i64,
    code: &str,
    message: &str,
) -> Result<GenerationJob, String> {
    let current = get_generation_job(connection, job_id)?
        .ok_or_else(|| "Video generation job not found.".to_string())?;
    if current.status.is_terminal() {
        return Ok(current);
    }
    set_job_status(
        connection,
        job_id,
        GenerationJobStatus::Failed,
        None,
        None,
        None,
        None,
        Some(&GenerationJobError {
            code: code.to_string(),
            message: message.to_string(),
        }),
    )
}

pub fn cancel_generation_job(
    connection: &Connection,
    registry: &VideoProviderRegistry,
    job_id: i64,
) -> Result<GenerationJob, String> {
    let job = get_generation_job(connection, job_id)?
        .ok_or_else(|| "Video generation job not found.".to_string())?;
    match job.status {
        GenerationJobStatus::Draft | GenerationJobStatus::Queued => set_job_status(
            connection,
            job_id,
            GenerationJobStatus::Cancelled,
            None,
            None,
            None,
            None,
            None,
        ),
        GenerationJobStatus::Submitting
        | GenerationJobStatus::Processing
        | GenerationJobStatus::Downloading => {
            let provider = registry.get(&job.request.provider_id)?;
            if !provider.descriptor().capabilities.supports_cancellation {
                return Err("This provider does not support cancellation.".to_string());
            }
            if let Some(provider_job_id) = job.provider_job_id.as_deref() {
                provider
                    .cancel(provider_job_id)
                    .map_err(|error| format!("Provider cancellation failed: {}", error.message))?;
            }
            set_job_status(
                connection,
                job_id,
                GenerationJobStatus::Cancelled,
                None,
                None,
                None,
                None,
                None,
            )
        }
        GenerationJobStatus::Succeeded
        | GenerationJobStatus::Failed
        | GenerationJobStatus::Cancelled => {
            Err("A finished video generation job cannot be cancelled.".to_string())
        }
    }
}

pub fn process_queued_generation_job(
    connection: &Connection,
    registry: &VideoProviderRegistry,
    job_id: i64,
    storage_root: &Path,
    reference_image: Option<&Path>,
    config: OrchestratorConfig,
) -> Result<GenerationJob, String> {
    let queued = get_generation_job(connection, job_id)?
        .ok_or_else(|| "Video generation job not found.".to_string())?;
    if queued.status != GenerationJobStatus::Queued {
        return Err("Only a queued generation job can be submitted.".to_string());
    }
    let provider = registry.get(&queued.request.provider_id)?;
    let descriptor = provider.descriptor();
    validate_request(&queued.request)?;
    validate_capability_match(&queued.request, &descriptor)?;
    if queued.request.reference_image_id.is_some() && reference_image.is_none() {
        return Err("The saved reference image could not be resolved.".to_string());
    }
    let submitting = set_job_status(
        connection,
        job_id,
        GenerationJobStatus::Submitting,
        None,
        None,
        None,
        None,
        None,
    )?;
    let provider_job_id = match provider.submit(&submitting.request, reference_image) {
        Ok(provider_job_id) if !provider_job_id.trim().is_empty() => provider_job_id,
        Ok(_) => {
            fail_generation_job(
                connection,
                job_id,
                "provider_invalid_job_id",
                "The provider returned an empty job ID.",
            )?;
            return Err("The provider returned an empty job ID.".to_string());
        }
        Err(error) => {
            fail_generation_job(connection, job_id, &error.code, &error.message)?;
            return Err(error.message);
        }
    };
    let after_submit = get_generation_job(connection, job_id)?
        .ok_or_else(|| "Video generation job not found after submission.".to_string())?;
    if after_submit.status == GenerationJobStatus::Cancelled {
        if descriptor.capabilities.supports_cancellation {
            provider
                .cancel(&provider_job_id)
                .map_err(|error| format!("Provider cancellation failed: {}", error.message))?;
        }
        return Ok(after_submit);
    }
    if let Err(error) = set_job_status(
        connection,
        job_id,
        GenerationJobStatus::Processing,
        Some(0),
        Some(&provider_job_id),
        None,
        None,
        None,
    ) {
        let current = get_generation_job(connection, job_id)?
            .ok_or_else(|| "Video generation job not found after submission.".to_string())?;
        if current.status == GenerationJobStatus::Cancelled {
            return Ok(current);
        }
        fail_generation_job(connection, job_id, "job_state_update_failed", &error)?;
        return Err(error);
    }

    wait_for_generation_result(
        connection,
        &*provider,
        &provider_job_id,
        job_id,
        &submitting.request,
        storage_root,
        config,
    )
}

pub fn recover_interrupted_generation_jobs(
    connection: &Connection,
    registry: &VideoProviderRegistry,
    storage_root: &Path,
    config: OrchestratorConfig,
) -> Result<Vec<GenerationJob>, String> {
    let mut statement = connection
        .prepare(
            "SELECT id FROM video_generation_jobs
             WHERE status IN ('submitting', 'processing', 'downloading')
             ORDER BY id",
        )
        .map_err(|error| error.to_string())?;
    let job_ids = statement
        .query_map([], |row| row.get::<_, i64>(0))
        .map_err(|error| error.to_string())?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|error| error.to_string())?;
    drop(statement);

    let mut recovered_jobs = Vec::with_capacity(job_ids.len());
    for job_id in job_ids {
        let job = get_generation_job(connection, job_id)?
            .ok_or_else(|| "Interrupted video generation job disappeared.".to_string())?;
        let result = if job.status == GenerationJobStatus::Submitting
            && job.provider_job_id.is_none()
        {
            fail_generation_job(
                connection,
                job_id,
                "submission_interrupted",
                "The app stopped during provider submission. The request was not retried to avoid a duplicate charge.",
            )
        } else {
            resume_generation_job(connection, registry, job_id, storage_root, config)
        };
        match result {
            Ok(recovered) => recovered_jobs.push(recovered),
            Err(error) => {
                let current = get_generation_job(connection, job_id)?
                    .ok_or_else(|| "Interrupted video generation job disappeared.".to_string())?;
                if current.status.is_terminal() {
                    recovered_jobs.push(current);
                } else {
                    recovered_jobs.push(fail_generation_job(
                        connection,
                        job_id,
                        "recovery_failed",
                        &error,
                    )?);
                }
            }
        }
    }
    Ok(recovered_jobs)
}

fn resume_generation_job(
    connection: &Connection,
    registry: &VideoProviderRegistry,
    job_id: i64,
    storage_root: &Path,
    config: OrchestratorConfig,
) -> Result<GenerationJob, String> {
    let job = get_generation_job(connection, job_id)?
        .ok_or_else(|| "Video generation job not found.".to_string())?;
    if !matches!(
        job.status,
        GenerationJobStatus::Processing | GenerationJobStatus::Downloading
    ) {
        return Err(
            "Only an interrupted processing or downloading job can be resumed.".to_string(),
        );
    }
    let provider_job_id = job
        .provider_job_id
        .as_deref()
        .ok_or_else(|| "The interrupted job has no provider operation ID.".to_string())?;
    let provider = registry.get(&job.request.provider_id)?;
    if job.status == GenerationJobStatus::Downloading {
        return download_and_finish(
            connection,
            &*provider,
            provider_job_id,
            job_id,
            &job.request,
            storage_root,
        );
    }
    wait_for_generation_result(
        connection,
        &*provider,
        provider_job_id,
        job_id,
        &job.request,
        storage_root,
        config,
    )
}

fn wait_for_generation_result(
    connection: &Connection,
    provider: &dyn VideoGenerationProvider,
    provider_job_id: &str,
    job_id: i64,
    request: &GenerationJobRequest,
    storage_root: &Path,
    config: OrchestratorConfig,
) -> Result<GenerationJob, String> {
    let started = Instant::now();
    let mut poll_retries = 0;
    loop {
        let current = get_generation_job(connection, job_id)?
            .ok_or_else(|| "Video generation job not found.".to_string())?;
        if current.status == GenerationJobStatus::Cancelled {
            return Ok(current);
        }
        if started.elapsed() >= config.timeout {
            fail_generation_job(
                connection,
                job_id,
                "provider_timeout",
                "The video provider did not finish before the configured timeout.",
            )?;
            return Err(
                "The video provider did not finish before the configured timeout.".to_string(),
            );
        }
        match provider.poll(provider_job_id) {
            Err(error) if error.retryable && poll_retries < MAX_POLL_RETRIES => {
                poll_retries += 1;
                thread::sleep(config.poll_interval);
            }
            Err(error) => {
                fail_generation_job(connection, job_id, &error.code, &error.message)?;
                return Err(error.message);
            }
            Ok(ProviderJobStatus::Queued) => {
                thread::sleep(config.poll_interval);
            }
            Ok(ProviderJobStatus::Processing { progress }) => {
                if progress.is_some_and(|value| value > 100) {
                    fail_generation_job(
                        connection,
                        job_id,
                        "provider_invalid_progress",
                        "The provider returned progress outside the 0–100 range.",
                    )?;
                    return Err("The provider returned invalid progress.".to_string());
                }
                let previous_progress = current.progress.unwrap_or(0);
                let next_progress = progress.map(|value| value.max(previous_progress));
                set_job_status(
                    connection,
                    job_id,
                    GenerationJobStatus::Processing,
                    next_progress,
                    None,
                    None,
                    None,
                    None,
                )?;
                thread::sleep(config.poll_interval);
            }
            Ok(ProviderJobStatus::Succeeded) => {
                set_job_status(
                    connection,
                    job_id,
                    GenerationJobStatus::Downloading,
                    Some(100),
                    None,
                    None,
                    None,
                    None,
                )?;
                return download_and_finish(
                    connection,
                    provider,
                    provider_job_id,
                    job_id,
                    request,
                    storage_root,
                );
            }
            Ok(ProviderJobStatus::Failed { code, message }) => {
                fail_generation_job(connection, job_id, &code, &message)?;
                return Err(message);
            }
            Ok(ProviderJobStatus::Cancelled) => {
                return set_job_status(
                    connection,
                    job_id,
                    GenerationJobStatus::Cancelled,
                    None,
                    None,
                    None,
                    None,
                    None,
                );
            }
        }
    }
}

fn download_and_finish(
    connection: &Connection,
    provider: &dyn VideoGenerationProvider,
    provider_job_id: &str,
    job_id: i64,
    request: &GenerationJobRequest,
    storage_root: &Path,
) -> Result<GenerationJob, String> {
    let relative_directory = Path::new("generation-assets")
        .join(request.project_id.to_string())
        .join(job_id.to_string());
    let output_directory = storage_root.join(&relative_directory);
    if let Err(error) = fs::create_dir_all(&output_directory) {
        let message = format!("Could not create the video output folder: {error}");
        fail_generation_job(connection, job_id, "output_storage_failed", &message)?;
        return Err(message);
    }
    let partial_path = output_directory.join("video.mp4.part");
    let final_path = output_directory.join("video.mp4");
    let metadata = match provider.download_result(provider_job_id, request, &partial_path) {
        Ok(metadata) => metadata,
        Err(error) => {
            let _ = fs::remove_file(&partial_path);
            fail_generation_job(connection, job_id, &error.code, &error.message)?;
            return Err(error.message);
        }
    };
    if let Err(error) = validate_downloaded_video(&partial_path, &metadata) {
        let _ = fs::remove_file(&partial_path);
        fail_generation_job(connection, job_id, "invalid_provider_output", &error)?;
        return Err(error);
    }
    if let Err(error) = fs::rename(&partial_path, &final_path) {
        let message = format!("Could not finalize the downloaded video: {error}");
        let _ = fs::remove_file(&partial_path);
        fail_generation_job(connection, job_id, "output_storage_failed", &message)?;
        return Err(message);
    }
    let relative_path = relative_directory.join("video.mp4");
    set_job_status(
        connection,
        job_id,
        GenerationJobStatus::Succeeded,
        Some(100),
        None,
        Some(&relative_path.to_string_lossy()),
        Some(&metadata),
        None,
    )
}

pub fn validate_downloaded_video(
    path: &Path,
    metadata: &VideoOutputMetadata,
) -> Result<(), String> {
    if metadata.content_type != "video/mp4"
        || metadata.duration_seconds == 0
        || metadata.width == 0
        || metadata.height == 0
    {
        return Err("The provider returned invalid MP4 metadata.".to_string());
    }
    let file_metadata = fs::symlink_metadata(path)
        .map_err(|error| format!("Could not inspect downloaded video: {error}"))?;
    if !file_metadata.file_type().is_file()
        || file_metadata.len() < 12
        || file_metadata.len() > MAX_OUTPUT_BYTES
        || metadata.file_size_bytes != file_metadata.len()
    {
        return Err("The downloaded video has an invalid file type or size.".to_string());
    }
    if path.extension().and_then(|extension| extension.to_str()) != Some("part")
        && path.extension().and_then(|extension| extension.to_str()) != Some("mp4")
    {
        return Err("The downloaded video has an unexpected file extension.".to_string());
    }
    let mut header = [0; 8];
    File::open(path)
        .and_then(|mut file| file.read_exact(&mut header))
        .map_err(|error| format!("Could not read the downloaded video header: {error}"))?;
    if &header[4..8] != b"ftyp" {
        return Err("The downloaded file does not have an MP4 container signature.".to_string());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use rusqlite::Connection;
    use std::collections::VecDeque;
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicUsize, Ordering};

    struct FakeProvider {
        descriptor: VideoProviderDescriptor,
        submit_count: AtomicUsize,
        poll_count: AtomicUsize,
        poll_failures_remaining: AtomicUsize,
        cancel_count: AtomicUsize,
        statuses: Mutex<VecDeque<ProviderJobStatus>>,
        valid_output: bool,
    }

    impl FakeProvider {
        fn new(statuses: Vec<ProviderJobStatus>, valid_output: bool) -> Self {
            Self {
                descriptor: VideoProviderDescriptor {
                    id: "fake-fixture".to_string(),
                    display_name: "Fake provider test fixture".to_string(),
                    availability: ProviderAvailability::Available,
                    configuration_status: ProviderConfigurationStatus::NotRequired,
                    capabilities: VideoProviderCapabilities {
                        models: vec!["fake-model".to_string()],
                        modes: vec![GenerationMode::TextToVideo, GenerationMode::ImageToVideo],
                        aspect_ratios: vec!["16:9".to_string(), "9:16".to_string()],
                        min_duration_seconds: 1,
                        max_duration_seconds: 30,
                        resolutions: vec!["720p".to_string()],
                        supports_cancellation: true,
                        supports_audio_generation: false,
                    },
                    cost_policy: ProviderCostPolicy::Free,
                    cost_quota: None,
                    pricing: None,
                    mock_only: true,
                },
                submit_count: AtomicUsize::new(0),
                poll_count: AtomicUsize::new(0),
                poll_failures_remaining: AtomicUsize::new(0),
                cancel_count: AtomicUsize::new(0),
                statuses: Mutex::new(statuses.into()),
                valid_output,
            }
        }
    }

    impl VideoGenerationProvider for FakeProvider {
        fn descriptor(&self) -> VideoProviderDescriptor {
            self.descriptor.clone()
        }

        fn submit(
            &self,
            _request: &GenerationJobRequest,
            _reference_image: Option<&Path>,
        ) -> Result<String, ProviderError> {
            self.submit_count.fetch_add(1, Ordering::SeqCst);
            Ok("fake-job-1".to_string())
        }

        fn poll(&self, _provider_job_id: &str) -> Result<ProviderJobStatus, ProviderError> {
            self.poll_count.fetch_add(1, Ordering::SeqCst);
            let mut remaining = self.poll_failures_remaining.load(Ordering::SeqCst);
            let mut should_fail = false;
            while remaining > 0 {
                match self.poll_failures_remaining.compare_exchange_weak(
                    remaining,
                    remaining - 1,
                    Ordering::SeqCst,
                    Ordering::SeqCst,
                ) {
                    Ok(_) => {
                        should_fail = true;
                        break;
                    }
                    Err(updated) => remaining = updated,
                }
            }
            if should_fail {
                return Err(ProviderError {
                    code: "temporary_fixture_error".to_string(),
                    message: "Expected transient fake-provider error".to_string(),
                    retryable: true,
                });
            }
            Ok(self
                .statuses
                .lock()
                .map_err(|error| provider_error("fake_lock", error.to_string()))?
                .pop_front()
                .unwrap_or(ProviderJobStatus::Succeeded))
        }

        fn cancel(&self, _provider_job_id: &str) -> Result<(), ProviderError> {
            self.cancel_count.fetch_add(1, Ordering::SeqCst);
            Ok(())
        }

        fn download_result(
            &self,
            _provider_job_id: &str,
            _request: &GenerationJobRequest,
            destination: &Path,
        ) -> Result<VideoOutputMetadata, ProviderError> {
            let bytes: &[u8] = if self.valid_output {
                b"\0\0\0\x18ftypisomfake"
            } else {
                b"not-an-mp4-file"
            };
            fs::write(destination, bytes)
                .map_err(|error| provider_error("fake_download", error.to_string()))?;
            Ok(VideoOutputMetadata {
                content_type: "video/mp4".to_string(),
                file_size_bytes: bytes.len() as u64,
                duration_seconds: 5,
                width: 1280,
                height: 720,
            })
        }
    }

    fn test_database() -> Connection {
        let connection = Connection::open_in_memory().expect("open fixture database");
        super::super::initialize_schema(&connection).expect("initialize fixture database");
        connection
            .execute(
                "INSERT INTO projects (name, production_type, description)
                 VALUES ('Generation fixture project', 'affiliate', '')",
                [],
            )
            .expect("insert fixture project");
        connection
    }

    fn test_request() -> GenerationJobRequest {
        GenerationJobRequest {
            project_id: 1,
            scene_id: None,
            prompt: "A quiet ocean at sunrise".to_string(),
            negative_prompt: None,
            reference_image_id: None,
            duration_seconds: 5,
            aspect_ratio: "16:9".to_string(),
            resolution: "720p".to_string(),
            mode: GenerationMode::TextToVideo,
            provider_id: "fake-fixture".to_string(),
            model_id: "fake-model".to_string(),
        }
    }

    fn test_registry(provider: Arc<FakeProvider>) -> VideoProviderRegistry {
        let registry = VideoProviderRegistry::default();
        registry
            .register(provider)
            .expect("register fake provider fixture");
        registry
    }

    fn test_config() -> OrchestratorConfig {
        OrchestratorConfig {
            poll_interval: Duration::ZERO,
            timeout: Duration::from_secs(1),
        }
    }

    fn provider_error(code: &str, message: String) -> ProviderError {
        ProviderError {
            code: code.to_string(),
            message,
            retryable: false,
        }
    }

    #[test]
    fn registers_provider_and_reports_provider_identity() {
        let provider = Arc::new(FakeProvider::new(vec![], true));
        let registry = test_registry(provider.clone());
        let listed = registry.list().expect("list providers");
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].id, "fake-fixture");
        assert!(registry.register(provider).is_err());
    }

    #[test]
    fn validates_requests_against_provider_capabilities() {
        let provider = FakeProvider::new(vec![], true);
        let request = test_request();
        validate_request(&request).expect("validate request");
        validate_capability_match(&request, &provider.descriptor).expect("match capabilities");
        let registry = test_registry(Arc::new(provider));
        let requirements = GenerationRequirements {
            mode: request.mode.clone(),
            duration_seconds: request.duration_seconds,
            aspect_ratio: request.aspect_ratio.clone(),
            resolution: request.resolution.clone(),
        };
        assert_eq!(
            registry
                .compatible_providers(&requirements)
                .expect("list compatible providers")[0]
                .id,
            "fake-fixture"
        );

        let mut unsupported = request;
        unsupported.resolution = "8k".to_string();
        assert!(
            registry
                .compatible_providers(&GenerationRequirements {
                    mode: unsupported.mode,
                    duration_seconds: unsupported.duration_seconds,
                    aspect_ratio: unsupported.aspect_ratio,
                    resolution: unsupported.resolution,
                })
                .expect("list providers for unsupported requirements")
                .is_empty()
        );
    }

    #[test]
    fn rejects_invalid_requests_and_image_jobs_without_reference_images() {
        let mut request = test_request();
        request.prompt = "  ".to_string();
        assert!(validate_request(&request).is_err());

        let mut image_request = test_request();
        image_request.mode = GenerationMode::ImageToVideo;
        assert!(validate_request(&image_request).is_err());
    }

    #[test]
    fn enforces_job_state_transitions() {
        assert!(transition_is_allowed(
            &GenerationJobStatus::Draft,
            &GenerationJobStatus::Queued
        ));
        assert!(transition_is_allowed(
            &GenerationJobStatus::Processing,
            &GenerationJobStatus::Downloading
        ));
        assert!(!transition_is_allowed(
            &GenerationJobStatus::Draft,
            &GenerationJobStatus::Succeeded
        ));
        assert!(!transition_is_allowed(
            &GenerationJobStatus::Succeeded,
            &GenerationJobStatus::Queued
        ));
    }

    #[test]
    fn queues_and_submits_a_job_only_once() {
        let connection = test_database();
        let provider = Arc::new(FakeProvider::new(vec![ProviderJobStatus::Succeeded], true));
        provider.poll_failures_remaining.store(1, Ordering::SeqCst);
        let registry = test_registry(provider.clone());
        let job = create_generation_job(&connection, &test_request()).expect("create job");
        queue_generation_job(&connection, &registry, job.id, false).expect("queue job");
        assert!(queue_generation_job(&connection, &registry, job.id, false).is_err());

        let directory = std::env::temp_dir().join(format!("lemo-generation-test-{}", job.id));
        let result = process_queued_generation_job(
            &connection,
            &registry,
            job.id,
            &directory,
            None,
            test_config(),
        )
        .expect("process fixture job");
        assert_eq!(result.status, GenerationJobStatus::Succeeded);
        assert_eq!(provider.submit_count.load(Ordering::SeqCst), 1);
        assert_eq!(provider.poll_count.load(Ordering::SeqCst), 2);
        assert!(result.result_relative_path.is_some());
        let _ = fs::remove_dir_all(directory);
    }

    #[test]
    fn preserves_failed_jobs_and_retries_as_a_new_draft() {
        let connection = test_database();
        let provider = Arc::new(FakeProvider::new(
            vec![ProviderJobStatus::Failed {
                code: "fixture_failure".to_string(),
                message: "Expected fake-provider failure".to_string(),
            }],
            true,
        ));
        let registry = test_registry(provider);
        let job = create_generation_job(&connection, &test_request()).expect("create job");
        queue_generation_job(&connection, &registry, job.id, false).expect("queue job");
        assert!(
            process_queued_generation_job(
                &connection,
                &registry,
                job.id,
                &std::env::temp_dir(),
                None,
                test_config(),
            )
            .is_err()
        );
        let failed = get_generation_job(&connection, job.id)
            .expect("read failed job")
            .expect("failed job exists");
        assert_eq!(failed.status, GenerationJobStatus::Failed);

        let retry = retry_generation_job(&connection, job.id).expect("create retry draft");
        assert_eq!(retry.status, GenerationJobStatus::Draft);
        assert_eq!(retry.retry_of_job_id, Some(job.id));
        assert_eq!(
            list_generation_jobs(&connection, job.request.project_id)
                .expect("list history")
                .len(),
            2
        );
    }

    #[test]
    fn cancels_queued_jobs_and_provider_jobs() {
        let connection = test_database();
        let provider = Arc::new(FakeProvider::new(vec![], true));
        let registry = test_registry(provider.clone());
        let queued_job =
            create_generation_job(&connection, &test_request()).expect("create queued job");
        queue_generation_job(&connection, &registry, queued_job.id, false)
            .expect("queue job for cancellation");
        let queued_cancelled = cancel_generation_job(&connection, &registry, queued_job.id)
            .expect("cancel queued job");
        assert_eq!(queued_cancelled.status, GenerationJobStatus::Cancelled);

        let job = create_generation_job(&connection, &test_request()).expect("create job");
        queue_generation_job(&connection, &registry, job.id, false).expect("queue job");
        let submitting = set_job_status(
            &connection,
            job.id,
            GenerationJobStatus::Submitting,
            None,
            None,
            None,
            None,
            None,
        )
        .expect("set submitting");
        let _ = submitting;
        set_job_status(
            &connection,
            job.id,
            GenerationJobStatus::Processing,
            Some(0),
            Some("fake-job-1"),
            None,
            None,
            None,
        )
        .expect("set processing");

        let cancelled =
            cancel_generation_job(&connection, &registry, job.id).expect("cancel provider job");
        assert_eq!(cancelled.status, GenerationJobStatus::Cancelled);
        assert_eq!(provider.cancel_count.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn rejects_invalid_downloaded_output_and_marks_job_failed() {
        let connection = test_database();
        let provider = Arc::new(FakeProvider::new(vec![ProviderJobStatus::Succeeded], false));
        let registry = test_registry(provider);
        let job = create_generation_job(&connection, &test_request()).expect("create job");
        queue_generation_job(&connection, &registry, job.id, false).expect("queue job");
        let directory = std::env::temp_dir().join(format!("lemo-generation-invalid-{}", job.id));
        assert!(
            process_queued_generation_job(
                &connection,
                &registry,
                job.id,
                &directory,
                None,
                test_config(),
            )
            .is_err()
        );
        let failed = get_generation_job(&connection, job.id)
            .expect("read invalid-output job")
            .expect("job exists");
        assert_eq!(failed.status, GenerationJobStatus::Failed);
        assert_eq!(
            failed.error.expect("validation error").code,
            "invalid_provider_output"
        );
        let _ = fs::remove_dir_all(directory);
    }

    #[test]
    fn requires_explicit_approval_for_paid_or_unknown_cost_providers() {
        let connection = test_database();
        let mut provider = FakeProvider::new(vec![], true);
        provider.descriptor.cost_policy = ProviderCostPolicy::Unknown;
        let registry = test_registry(Arc::new(provider));
        let job = create_generation_job(&connection, &test_request()).expect("create job");
        assert!(queue_generation_job(&connection, &registry, job.id, false).is_err());
        assert_eq!(
            get_generation_job(&connection, job.id)
                .expect("read draft")
                .expect("job exists")
                .status,
            GenerationJobStatus::Draft
        );
        assert_eq!(
            queue_generation_job(&connection, &registry, job.id, true)
                .expect("queue approved job")
                .status,
            GenerationJobStatus::Queued
        );
    }
}
