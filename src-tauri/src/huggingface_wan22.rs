use crate::video_generation::{
    GenerationJobRequest, GenerationMode, ProviderAvailability, ProviderConfigurationStatus,
    ProviderCostPolicy, ProviderError, ProviderJobStatus, VideoGenerationProvider,
    VideoOutputMetadata, VideoProviderCapabilities, VideoProviderDescriptor,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Duration;

const MODEL_NAME: &str = "Dream Motion Pro WAN 2.2 FP8 AOTI Lightning";
const SUBMISSION_TIMEOUT: Duration = Duration::from_secs(30 * 60);
const DEFAULT_PROMPT: &str = "Make this image come alive with smooth, realistic motion.";
const DEFAULT_NEGATIVE_PROMPT: &str = "overexposed, oversaturated, static frame, blurry details, low quality, worst quality, jpeg artifacts, text, subtitles, watermark, logo, deformed face, identity drift, bad anatomy, malformed limbs, extra fingers, fused fingers, duplicated person, warped body, flicker, jitter, unstable background, abrupt camera movement, reverse walking, 色调艳丽, 过曝, 静态, 细节模糊不清, 字幕, 最差质量, 低质量, 多余的手指, 画得不好的手部, 画得不好的脸部, 畸形的, 静止不动的画面, 杂乱的背景";

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub struct Wan22GenerationRequest {
    pub first_image: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_image: Option<String>,
    pub generation_mode: Wan22GenerationMode,
    pub prompt: String,
    pub motion_style: Wan22MotionStyle,
    pub camera_motion: Wan22CameraMotion,
    pub motion_strength: Wan22MotionStrength,
    pub preserve_identity: bool,
    pub enhance_prompt: bool,
    pub aspect_ratio: Wan22AspectRatio,
    pub duration_seconds: f64,
    pub output_fps: Wan22OutputFps,
    pub quality_profile: Wan22QualityProfile,
    pub steps: u8,
    pub negative_prompt: String,
    pub video_quality: u8,
    pub seed: u32,
    pub randomize_seed: bool,
    pub guidance_scale: f64,
    pub guidance_scale_2: f64,
    pub scheduler_name: Wan22Scheduler,
    pub flow_shift: f64,
    pub safe_mode: bool,
    pub show_preview: bool,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
pub enum Wan22GenerationMode {
    #[serde(rename = "Single Image")]
    SingleImage,
    #[serde(rename = "First + Last Frame")]
    FirstAndLastFrame,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
pub enum Wan22MotionStyle {
    Natural,
    Cinematic,
    Portrait,
    #[serde(rename = "Product Ad")]
    ProductAd,
    Dynamic,
    Anime,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
pub enum Wan22CameraMotion {
    Static,
    #[serde(rename = "Slow Push In")]
    SlowPushIn,
    #[serde(rename = "Slow Pull Back")]
    SlowPullBack,
    #[serde(rename = "Pan Left")]
    PanLeft,
    #[serde(rename = "Pan Right")]
    PanRight,
    Orbit,
    Handheld,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
pub enum Wan22MotionStrength {
    Low,
    Medium,
    High,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
pub enum Wan22AspectRatio {
    #[serde(rename = "Auto (keep source ratio)")]
    Auto,
    #[serde(rename = "Landscape 16:9")]
    Landscape16x9,
    #[serde(rename = "Portrait 9:16")]
    Portrait9x16,
    #[serde(rename = "Square 1:1")]
    Square1x1,
    #[serde(rename = "Portrait 4:5")]
    Portrait4x5,
    #[serde(rename = "Landscape 3:2")]
    Landscape3x2,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
pub enum Wan22OutputFps {
    #[serde(rename = "16")]
    Fps16,
    #[serde(rename = "32")]
    Fps32,
    #[serde(rename = "64")]
    Fps64,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
pub enum Wan22QualityProfile {
    #[serde(rename = "Fast Preview")]
    FastPreview,
    Balanced,
    #[serde(rename = "High Quality")]
    HighQuality,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
pub enum Wan22Scheduler {
    FlowMatchEulerDiscrete,
    SASolver,
    DEISMultistep,
    DPMSolverMultistepInverse,
    UniPCMultistep,
    DPMSolverMultistep,
    DPMSolverSinglestep,
}

impl Wan22GenerationRequest {
    pub fn validate(&self) -> Result<(), String> {
        validate_image_url(&self.first_image)?;
        if self.last_image.is_some() {
            return Err(
                "WAN 2.2 mock mode supports Single Image only; last_image is disabled.".to_string(),
            );
        }
        if self.generation_mode != Wan22GenerationMode::SingleImage {
            return Err("WAN 2.2 mock mode supports Single Image only.".to_string());
        }
        if !self.duration_seconds.is_finite()
            || !(0.5..=10.0).contains(&self.duration_seconds)
            || !is_step_value(self.duration_seconds, 0.5, 0.5)
        {
            return Err(
                "duration_seconds must be between 0.5 and 10 seconds in 0.5-second steps."
                    .to_string(),
            );
        }
        if !(1..=10).contains(&self.steps) {
            return Err("steps must be between 1 and 10.".to_string());
        }
        if !(1..=10).contains(&self.video_quality) {
            return Err("video_quality must be between 1 and 10.".to_string());
        }
        if self.seed > 2_147_483_647 {
            return Err("seed must be between 0 and 2147483647.".to_string());
        }
        if !is_step_value(self.guidance_scale, 0.0, 0.5)
            || !(0.0..=6.0).contains(&self.guidance_scale)
            || !is_step_value(self.guidance_scale_2, 0.0, 0.5)
            || !(0.0..=6.0).contains(&self.guidance_scale_2)
        {
            return Err("guidance scales must be between 0 and 6 in 0.5 steps.".to_string());
        }
        if !self.flow_shift.is_finite()
            || !(0.5..=12.0).contains(&self.flow_shift)
            || !is_step_value(self.flow_shift, 0.5, 0.1)
        {
            return Err("flow_shift must be between 0.5 and 12 in 0.1 steps.".to_string());
        }
        Ok(())
    }

    fn from_job(job: &GenerationJobRequest, first_image: String) -> Result<Self, String> {
        let aspect_ratio = match job.aspect_ratio.as_str() {
            "Auto (keep source ratio)" => Wan22AspectRatio::Auto,
            "Landscape 16:9" => Wan22AspectRatio::Landscape16x9,
            "Portrait 9:16" => Wan22AspectRatio::Portrait9x16,
            "Square 1:1" => Wan22AspectRatio::Square1x1,
            "Portrait 4:5" => Wan22AspectRatio::Portrait4x5,
            "Landscape 3:2" => Wan22AspectRatio::Landscape3x2,
            _ => return Err("The requested WAN 2.2 aspect ratio is unsupported.".to_string()),
        };
        let request = Self {
            first_image,
            last_image: None,
            generation_mode: Wan22GenerationMode::SingleImage,
            prompt: if job.prompt.trim().is_empty() {
                DEFAULT_PROMPT.to_string()
            } else {
                job.prompt.clone()
            },
            motion_style: Wan22MotionStyle::Cinematic,
            camera_motion: Wan22CameraMotion::SlowPushIn,
            motion_strength: Wan22MotionStrength::Medium,
            preserve_identity: true,
            enhance_prompt: true,
            aspect_ratio,
            duration_seconds: f64::from(job.duration_seconds),
            output_fps: Wan22OutputFps::Fps16,
            quality_profile: Wan22QualityProfile::Balanced,
            steps: 6,
            negative_prompt: job
                .negative_prompt
                .clone()
                .unwrap_or_else(|| DEFAULT_NEGATIVE_PROMPT.to_string()),
            video_quality: 7,
            seed: 42,
            randomize_seed: true,
            guidance_scale: 1.0,
            guidance_scale_2: 1.0,
            scheduler_name: Wan22Scheduler::UniPCMultistep,
            flow_shift: 3.0,
            safe_mode: true,
            show_preview: true,
        };
        request.validate()?;
        Ok(request)
    }
}

fn is_step_value(value: f64, start: f64, step: f64) -> bool {
    value.is_finite() && (((value - start) / step) - ((value - start) / step).round()).abs() < 1e-6
}

fn validate_image_url(value: &str) -> Result<(), String> {
    let Some((scheme, remainder)) = value.split_once("://") else {
        return Err(
            "first_image must be an HTTP(S) URL; local image upload is disabled.".to_string(),
        );
    };
    if !matches!(scheme, "http" | "https")
        || remainder.trim().is_empty()
        || remainder.chars().any(char::is_whitespace)
    {
        return Err(
            "first_image must be a non-empty HTTP(S) URL; local image upload is disabled."
                .to_string(),
        );
    }
    Ok(())
}

pub fn serialize_tool_arguments(request: &Wan22GenerationRequest) -> Result<Vec<u8>, String> {
    request.validate()?;
    serde_json::to_vec(request)
        .map_err(|error| format!("Could not serialize WAN 2.2 tool arguments: {error}"))
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
pub struct Wan22FileData {
    pub path: String,
    #[serde(default)]
    pub url: Option<String>,
    #[serde(default)]
    pub size: Option<u64>,
    #[serde(default)]
    pub orig_name: Option<String>,
    #[serde(default)]
    pub mime_type: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Wan22ResponseParse {
    File(Wan22FileData),
    ProviderError(String),
    Malformed(String),
    UnknownWrapper,
}

pub fn parse_call_tool_result(result: &Value) -> Wan22ResponseParse {
    if result.get("isError").and_then(Value::as_bool) == Some(true) {
        return Wan22ResponseParse::ProviderError(extract_text(result));
    }
    if !result.is_object() {
        return Wan22ResponseParse::Malformed("MCP tool result must be an object.".to_string());
    }

    if let Some(structured) = result.get("structuredContent") {
        return parse_output_object(structured);
    }

    let Some(contents) = result.get("content").and_then(Value::as_array) else {
        return Wan22ResponseParse::UnknownWrapper;
    };
    for item in contents {
        let Some(text) = item.get("text").and_then(Value::as_str) else {
            continue;
        };
        match serde_json::from_str::<Value>(text) {
            Ok(value) => {
                let parsed = if value.get("structuredContent").is_some() {
                    parse_output_object(&value["structuredContent"])
                } else {
                    parse_output_object(&value)
                };
                if parsed != Wan22ResponseParse::UnknownWrapper {
                    return parsed;
                }
            }
            Err(_) if text.trim_start().starts_with('{') || text.trim_start().starts_with('[') => {
                return Wan22ResponseParse::Malformed(
                    "MCP text content contains malformed JSON.".to_string(),
                );
            }
            Err(_) => {}
        }
    }
    Wan22ResponseParse::UnknownWrapper
}

fn parse_output_object(output: &Value) -> Wan22ResponseParse {
    let Some(output) = output.as_object() else {
        return Wan22ResponseParse::Malformed(
            "MCP structured output must be an object.".to_string(),
        );
    };
    let Some(value) = output
        .get("Download Original MP4")
        .or_else(|| output.get("Generated Video"))
    else {
        return Wan22ResponseParse::UnknownWrapper;
    };
    let Some(file) = value.as_object() else {
        return Wan22ResponseParse::Malformed(
            "WAN 2.2 file output is not a FileData object.".to_string(),
        );
    };
    let Some(path) = file.get("path").and_then(Value::as_str) else {
        return Wan22ResponseParse::Malformed(
            "WAN 2.2 FileData is missing its server path.".to_string(),
        );
    };
    if path.trim().is_empty() {
        return Wan22ResponseParse::Malformed(
            "WAN 2.2 FileData has an empty server path.".to_string(),
        );
    }
    let url = match file.get("url") {
        Some(Value::String(value)) => Some(value.clone()),
        Some(Value::Null) | None => None,
        Some(_) => {
            return Wan22ResponseParse::Malformed(
                "WAN 2.2 FileData URL must be a string or null.".to_string(),
            );
        }
    };
    if file
        .get("mime_type")
        .and_then(Value::as_str)
        .is_some_and(|mime| mime != "video/mp4")
    {
        return Wan22ResponseParse::Malformed(
            "WAN 2.2 file output is not labeled as an MP4.".to_string(),
        );
    }
    Wan22ResponseParse::File(Wan22FileData {
        path: path.to_string(),
        url,
        size: file.get("size").and_then(Value::as_u64),
        orig_name: file
            .get("orig_name")
            .and_then(Value::as_str)
            .map(str::to_string),
        mime_type: file
            .get("mime_type")
            .and_then(Value::as_str)
            .map(str::to_string),
    })
}

fn extract_text(result: &Value) -> String {
    result
        .get("content")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|item| item.get("text").and_then(Value::as_str))
        .collect::<Vec<_>>()
        .join("\n")
}

trait Wan22MockTransport: Send + Sync {
    fn call_generate(&self, arguments: &[u8], timeout: Duration) -> Result<Value, ProviderError>;

    fn download_file(
        &self,
        file: &Wan22FileData,
        destination: &Path,
        timeout: Duration,
    ) -> Result<VideoOutputMetadata, ProviderError>;
}

struct DisabledWan22Transport;

impl Wan22MockTransport for DisabledWan22Transport {
    fn call_generate(&self, _arguments: &[u8], _timeout: Duration) -> Result<Value, ProviderError> {
        Err(provider_error(
            "live_generation_disabled",
            "WAN 2.2 live generation is unavailable; this build has no network transport.",
        ))
    }

    fn download_file(
        &self,
        _file: &Wan22FileData,
        _destination: &Path,
        _timeout: Duration,
    ) -> Result<VideoOutputMetadata, ProviderError> {
        Err(provider_error(
            "live_download_disabled",
            "WAN 2.2 live result downloads are unavailable in this mock-only build.",
        ))
    }
}

#[derive(Clone)]
struct OperationState {
    file: Wan22FileData,
    poll_count: u8,
}

pub struct HuggingFaceWan22Provider {
    descriptor: VideoProviderDescriptor,
    transport: Arc<dyn Wan22MockTransport>,
    mock_request_template: Option<Wan22GenerationRequest>,
    operations: Mutex<HashMap<String, OperationState>>,
}

impl HuggingFaceWan22Provider {
    pub fn new() -> Self {
        Self {
            descriptor: descriptor(ProviderAvailability::Unavailable),
            transport: Arc::new(DisabledWan22Transport),
            mock_request_template: None,
            operations: Mutex::new(HashMap::new()),
        }
    }
}

impl Default for HuggingFaceWan22Provider {
    fn default() -> Self {
        Self::new()
    }
}

impl VideoGenerationProvider for HuggingFaceWan22Provider {
    fn descriptor(&self) -> VideoProviderDescriptor {
        self.descriptor.clone()
    }

    fn submit(
        &self,
        request: &GenerationJobRequest,
        reference_image: Option<&Path>,
    ) -> Result<String, ProviderError> {
        if self.descriptor.availability != ProviderAvailability::Available {
            return Err(provider_error(
                "live_generation_disabled",
                "WAN 2.2 is registered for discovery only. Live generation and image upload are disabled.",
            ));
        }
        if request.provider_id != "huggingface_wan22"
            || request.model_id != MODEL_NAME
            || request.mode != GenerationMode::ImageToVideo
        {
            return Err(provider_error(
                "unsupported_generation_request",
                "WAN 2.2 mock supports only its registered model in image-to-video mode.",
            ));
        }
        if reference_image.is_none() {
            return Err(provider_error(
                "reference_image_missing",
                "WAN 2.2 image-to-video requires a selected image; this mock does not upload it.",
            ));
        }
        let template = self.mock_request_template.as_ref().ok_or_else(|| {
            provider_error(
                "live_generation_disabled",
                "No mock generation request fixture is configured.",
            )
        })?;
        let mut wan_request =
            Wan22GenerationRequest::from_job(request, template.first_image.clone())
                .map_err(|message| provider_error("invalid_generation_request", message))?;
        wan_request.motion_style = template.motion_style.clone();
        wan_request.camera_motion = template.camera_motion.clone();
        wan_request.motion_strength = template.motion_strength.clone();
        wan_request.preserve_identity = template.preserve_identity;
        wan_request.enhance_prompt = template.enhance_prompt;
        wan_request.output_fps = template.output_fps.clone();
        wan_request.quality_profile = template.quality_profile.clone();
        wan_request.steps = template.steps;
        wan_request.video_quality = template.video_quality;
        wan_request.seed = template.seed;
        wan_request.randomize_seed = template.randomize_seed;
        wan_request.guidance_scale = template.guidance_scale;
        wan_request.guidance_scale_2 = template.guidance_scale_2;
        wan_request.scheduler_name = template.scheduler_name.clone();
        wan_request.flow_shift = template.flow_shift;
        wan_request.safe_mode = template.safe_mode;
        wan_request.show_preview = template.show_preview;
        let arguments = serialize_tool_arguments(&wan_request)
            .map_err(|message| provider_error("invalid_generation_request", message))?;
        let response = self
            .transport
            .call_generate(&arguments, SUBMISSION_TIMEOUT)
            .map_err(|error| {
                if error.code == "transport_timeout" {
                    provider_error(
                        "submission_outcome_unknown",
                        "The synchronous WAN operation timed out; its remote outcome is unknown. It was not resubmitted.",
                    )
                } else {
                    error
                }
            })?;
        let file = match parse_call_tool_result(&response) {
            Wan22ResponseParse::File(file) => file,
            Wan22ResponseParse::ProviderError(message) => {
                return Err(provider_error("provider_error", message));
            }
            Wan22ResponseParse::Malformed(message) => {
                return Err(provider_error("malformed_response", message));
            }
            Wan22ResponseParse::UnknownWrapper => {
                return Err(provider_error(
                    "unknown_response_wrapper",
                    "The WAN MCP response wrapper is not recognized; no file path was used or retried.",
                ));
            }
        };
        let operation_id = format!("wan22-mock-operation-{}", next_mock_operation_id());
        self.operations
            .lock()
            .map_err(|_| {
                provider_error("mock_state_unavailable", "WAN mock state is unavailable.")
            })?
            .insert(
                operation_id.clone(),
                OperationState {
                    file,
                    poll_count: 0,
                },
            );
        Ok(operation_id)
    }

    fn poll(&self, provider_job_id: &str) -> Result<ProviderJobStatus, ProviderError> {
        let mut operations = self.operations.lock().map_err(|_| {
            provider_error("mock_state_unavailable", "WAN mock state is unavailable.")
        })?;
        let operation = operations.get_mut(provider_job_id).ok_or_else(|| {
            provider_error(
                "unknown_operation",
                "The WAN operation is not present in this process; automatic resubmission is disabled.",
            )
        })?;
        if operation.poll_count == 0 {
            operation.poll_count = 1;
            Ok(ProviderJobStatus::Processing { progress: Some(50) })
        } else {
            Ok(ProviderJobStatus::Succeeded)
        }
    }

    fn cancel(&self, _provider_job_id: &str) -> Result<(), ProviderError> {
        Err(provider_error(
            "cancellation_unsupported",
            "WAN 2.2 remote inference cancellation is not verified and is not supported.",
        ))
    }

    fn download_result(
        &self,
        provider_job_id: &str,
        _request: &GenerationJobRequest,
        destination: &Path,
    ) -> Result<VideoOutputMetadata, ProviderError> {
        let file = self
            .operations
            .lock()
            .map_err(|_| {
                provider_error("mock_state_unavailable", "WAN mock state is unavailable.")
            })?
            .get(provider_job_id)
            .map(|operation| operation.file.clone())
            .ok_or_else(|| {
                provider_error(
                    "unknown_operation",
                    "The WAN operation has no retained result reference.",
                )
            })?;
        self.transport
            .download_file(&file, destination, SUBMISSION_TIMEOUT)
    }
}

fn descriptor(availability: ProviderAvailability) -> VideoProviderDescriptor {
    VideoProviderDescriptor {
        id: "huggingface_wan22".to_string(),
        display_name: "WAN 2.2 – Hugging Face".to_string(),
        availability,
        configuration_status: ProviderConfigurationStatus::NotRequired,
        capabilities: VideoProviderCapabilities {
            models: vec![MODEL_NAME.to_string()],
            modes: vec![GenerationMode::ImageToVideo],
            aspect_ratios: vec![
                "Auto (keep source ratio)".to_string(),
                "Landscape 16:9".to_string(),
                "Portrait 9:16".to_string(),
                "Square 1:1".to_string(),
                "Portrait 4:5".to_string(),
                "Landscape 3:2".to_string(),
            ],
            min_duration_seconds: 1,
            max_duration_seconds: 10,
            resolutions: vec![
                "832x480".to_string(),
                "480x832".to_string(),
                "640x640".to_string(),
                "512x640".to_string(),
                "768x512".to_string(),
            ],
            supports_cancellation: false,
            supports_audio_generation: false,
        },
        cost_policy: ProviderCostPolicy::Free,
        cost_quota: None,
        pricing: None,
        mock_only: true,
    }
}

fn provider_error(code: &str, message: impl Into<String>) -> ProviderError {
    ProviderError {
        code: code.to_string(),
        message: message.into(),
        retryable: false,
    }
}

fn next_mock_operation_id() -> u64 {
    static NEXT_ID: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    NEXT_ID.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::video_generation::{
        GenerationJobStatus, GenerationRequirements, OrchestratorConfig, create_generation_job,
        get_generation_job, process_queued_generation_job, queue_generation_job,
        recover_interrupted_generation_jobs, retry_generation_job,
    };
    use rusqlite::Connection;
    use serde_json::json;
    use std::sync::atomic::{AtomicUsize, Ordering};

    const MOCK_INPUT_URL: &str = "https://example.invalid/mock-input.png";
    const SERVER_TEMP_PATH: &str = "/tmp/gradio-cache/mock-output.mp4";
    const TEST_MP4: &[u8] = b"\0\0\0\x10ftypisom\0\0\0\0";

    struct MockTransport {
        result: Value,
        submission_error: Option<ProviderError>,
        submissions: AtomicUsize,
        downloads: AtomicUsize,
    }

    impl MockTransport {
        fn success() -> Self {
            Self {
                result: json!({
                    "content": [{
                        "type": "text",
                        "text": "{\"Download Original MP4\":{\"path\":\"/tmp/gradio-cache/mock-output.mp4\",\"mime_type\":\"video/mp4\"}}"
                    }],
                    "isError": false
                }),
                submission_error: None,
                submissions: AtomicUsize::new(0),
                downloads: AtomicUsize::new(0),
            }
        }

        fn error(error: ProviderError) -> Self {
            let mut transport = Self::success();
            transport.submission_error = Some(error);
            transport
        }
    }

    impl Wan22MockTransport for MockTransport {
        fn call_generate(
            &self,
            arguments: &[u8],
            timeout: Duration,
        ) -> Result<Value, ProviderError> {
            assert_eq!(timeout, SUBMISSION_TIMEOUT);
            self.submissions.fetch_add(1, Ordering::SeqCst);
            let request: Value = serde_json::from_slice(arguments).expect("serialized request");
            assert_eq!(request["first_image"], MOCK_INPUT_URL);
            assert_eq!(request["generation_mode"], "Single Image");
            assert!(request.get("last_image").is_none());
            if let Some(error) = &self.submission_error {
                return Err(error.clone());
            }
            Ok(self.result.clone())
        }

        fn download_file(
            &self,
            file: &Wan22FileData,
            destination: &Path,
            timeout: Duration,
        ) -> Result<VideoOutputMetadata, ProviderError> {
            assert_eq!(timeout, SUBMISSION_TIMEOUT);
            assert_eq!(file.path, SERVER_TEMP_PATH);
            self.downloads.fetch_add(1, Ordering::SeqCst);
            std::fs::write(destination, TEST_MP4).map_err(|error| {
                provider_error(
                    "mock_download_failed",
                    format!("Mock fixture could not write output: {error}"),
                )
            })?;
            Ok(VideoOutputMetadata {
                content_type: "video/mp4".to_string(),
                file_size_bytes: TEST_MP4.len() as u64,
                duration_seconds: 3,
                width: 832,
                height: 480,
            })
        }
    }

    impl HuggingFaceWan22Provider {
        fn with_mock_transport(transport: Arc<MockTransport>) -> Self {
            Self {
                descriptor: descriptor(ProviderAvailability::Available),
                transport,
                mock_request_template: Some(fixture_wan_request()),
                operations: Mutex::new(HashMap::new()),
            }
        }
    }

    fn fixture_wan_request() -> Wan22GenerationRequest {
        Wan22GenerationRequest {
            first_image: MOCK_INPUT_URL.to_string(),
            last_image: None,
            generation_mode: Wan22GenerationMode::SingleImage,
            prompt: "Fixture prompt".to_string(),
            motion_style: Wan22MotionStyle::Cinematic,
            camera_motion: Wan22CameraMotion::SlowPushIn,
            motion_strength: Wan22MotionStrength::Medium,
            preserve_identity: true,
            enhance_prompt: true,
            aspect_ratio: Wan22AspectRatio::Landscape16x9,
            duration_seconds: 3.0,
            output_fps: Wan22OutputFps::Fps16,
            quality_profile: Wan22QualityProfile::Balanced,
            steps: 6,
            negative_prompt: DEFAULT_NEGATIVE_PROMPT.to_string(),
            video_quality: 7,
            seed: 42,
            randomize_seed: true,
            guidance_scale: 1.0,
            guidance_scale_2: 1.0,
            scheduler_name: Wan22Scheduler::UniPCMultistep,
            flow_shift: 3.0,
            safe_mode: true,
            show_preview: true,
        }
    }

    fn fixture_job_request() -> GenerationJobRequest {
        GenerationJobRequest {
            project_id: 1,
            scene_id: Some("scene-1".to_string()),
            prompt: "A paper boat moves across a still pond".to_string(),
            negative_prompt: None,
            reference_image_id: Some("image-1".to_string()),
            duration_seconds: 3,
            aspect_ratio: "Landscape 16:9".to_string(),
            resolution: "832x480".to_string(),
            mode: GenerationMode::ImageToVideo,
            provider_id: "huggingface_wan22".to_string(),
            model_id: MODEL_NAME.to_string(),
        }
    }

    fn database() -> Connection {
        let connection = Connection::open_in_memory().expect("open fixture database");
        crate::initialize_schema(&connection).expect("initialize fixture database");
        connection
            .execute(
                "INSERT INTO projects (name, production_type, description)
                 VALUES ('WAN mock fixture project', 'general', '')",
                [],
            )
            .expect("insert fixture project");
        connection
    }

    fn registry(
        provider: Arc<HuggingFaceWan22Provider>,
    ) -> crate::video_generation::VideoProviderRegistry {
        let registry = crate::video_generation::VideoProviderRegistry::default();
        registry.register(provider).expect("register WAN provider");
        registry
    }

    fn config() -> OrchestratorConfig {
        OrchestratorConfig {
            poll_interval: Duration::ZERO,
            timeout: Duration::from_secs(5),
        }
    }

    fn queue_fixture_job(
        connection: &Connection,
        registry: &crate::video_generation::VideoProviderRegistry,
    ) -> i64 {
        let job = create_generation_job(connection, &fixture_job_request()).expect("create job");
        queue_generation_job(connection, registry, job.id, false).expect("queue mock job");
        job.id
    }

    #[test]
    fn registers_unavailable_mock_provider_and_excludes_it_from_live_matching() {
        let provider = Arc::new(HuggingFaceWan22Provider::new());
        let unavailable_registry = registry(provider);
        let descriptor = unavailable_registry
            .list()
            .expect("list providers")
            .remove(0);
        assert_eq!(descriptor.id, "huggingface_wan22");
        assert_eq!(descriptor.display_name, "WAN 2.2 – Hugging Face");
        assert_eq!(descriptor.availability, ProviderAvailability::Unavailable);
        assert!(descriptor.mock_only);
        assert!(!descriptor.capabilities.supports_cancellation);
        assert_eq!(
            descriptor.capabilities.modes,
            vec![GenerationMode::ImageToVideo]
        );
        let matches = unavailable_registry
            .compatible_providers(&GenerationRequirements {
                mode: GenerationMode::ImageToVideo,
                duration_seconds: 3,
                aspect_ratio: "Landscape 16:9".to_string(),
                resolution: "832x480".to_string(),
            })
            .expect("query provider capabilities");
        assert!(matches.is_empty());

        let transport = Arc::new(MockTransport::success());
        let mock_registry = registry(Arc::new(HuggingFaceWan22Provider::with_mock_transport(
            transport,
        )));
        assert_eq!(
            mock_registry
                .compatible_providers(&GenerationRequirements {
                    mode: GenerationMode::ImageToVideo,
                    duration_seconds: 3,
                    aspect_ratio: "Landscape 16:9".to_string(),
                    resolution: "832x480".to_string(),
                })
                .expect("match mock provider capabilities")
                .len(),
            1
        );
    }

    #[test]
    fn validates_and_serializes_documented_request_fields_without_uploading() {
        let request = fixture_wan_request();
        request.validate().expect("valid fixture");
        let serialized: Value =
            serde_json::from_slice(&serialize_tool_arguments(&request).expect("serialize"))
                .expect("parse serialized arguments");
        assert_eq!(serialized["first_image"], MOCK_INPUT_URL);
        assert!(serialized.get("last_image").is_none());
        assert_eq!(serialized["generation_mode"], "Single Image");
        assert_eq!(serialized["output_fps"], "16");
        assert_eq!(serialized["duration_seconds"], 3.0);
        assert_eq!(serialized["motion_style"], "Cinematic");
        assert_eq!(serialized["camera_motion"], "Slow Push In");
        assert_eq!(serialized["scheduler_name"], "UniPCMultistep");
        assert!(!serialized.to_string().contains("local-image-path"));
    }

    #[test]
    fn rejects_invalid_image_modes_and_documented_numeric_ranges() {
        let mut request = fixture_wan_request();
        request.first_image = "C:\\Users\\user\\photo.png".to_string();
        assert!(request.validate().unwrap_err().contains("HTTP(S)"));
        request = fixture_wan_request();
        request.last_image = Some("https://example.invalid/last.png".to_string());
        assert!(request.validate().unwrap_err().contains("Single Image"));
        request = fixture_wan_request();
        request.duration_seconds = 10.5;
        assert!(request.validate().is_err());
        request = fixture_wan_request();
        request.duration_seconds = 3.25;
        assert!(request.validate().is_err());
        request = fixture_wan_request();
        request.steps = 0;
        assert!(request.validate().is_err());
        request = fixture_wan_request();
        request.seed = 2_147_483_648;
        assert!(request.validate().is_err());
        request = fixture_wan_request();
        request.flow_shift = 12.1;
        assert!(request.validate().is_err());
    }

    #[test]
    fn parses_structured_and_text_filedata_without_treating_server_path_as_local() {
        let structured = json!({
            "structuredContent": {
                "Generated Video": {
                    "path": SERVER_TEMP_PATH,
                    "url": null,
                    "mime_type": "video/mp4"
                }
            },
            "isError": false
        });
        let expected = Wan22FileData {
            path: SERVER_TEMP_PATH.to_string(),
            url: None,
            size: None,
            orig_name: None,
            mime_type: Some("video/mp4".to_string()),
        };
        assert_eq!(
            parse_call_tool_result(&structured),
            Wan22ResponseParse::File(expected.clone())
        );
        let text = json!({
            "content": [{
                "type": "text",
                "text": "{\"Download Original MP4\":{\"path\":\"/tmp/gradio-cache/mock-output.mp4\",\"mime_type\":\"video/mp4\"}}"
            }]
        });
        assert_eq!(
            parse_call_tool_result(&text),
            Wan22ResponseParse::File(expected)
        );
    }

    #[test]
    fn distinguishes_provider_error_malformed_and_unknown_wrappers() {
        assert_eq!(
            parse_call_tool_result(&json!({
                "isError": true,
                "content": [{"type": "text", "text": "fixture provider failure"}]
            })),
            Wan22ResponseParse::ProviderError("fixture provider failure".to_string())
        );
        assert!(matches!(
            parse_call_tool_result(&json!({
                "structuredContent": {
                    "Download Original MP4": {"url": "https://example.invalid/file.mp4"}
                }
            })),
            Wan22ResponseParse::Malformed(_)
        ));
        assert_eq!(
            parse_call_tool_result(&json!({
                "content": [{"type": "text", "text": "unrecognized output"}]
            })),
            Wan22ResponseParse::UnknownWrapper
        );
        assert!(matches!(
            parse_call_tool_result(&json!({
                "content": [{"type": "text", "text": "{\"unclosed\":"}]
            })),
            Wan22ResponseParse::Malformed(_)
        ));
    }

    #[test]
    fn mock_transport_completes_existing_job_lifecycle_and_deduplicates_submission() {
        let transport = Arc::new(MockTransport::success());
        let provider = Arc::new(HuggingFaceWan22Provider::with_mock_transport(
            transport.clone(),
        ));
        let registry = registry(provider);
        let connection = database();
        let job_id = queue_fixture_job(&connection, &registry);
        let output_dir = std::env::temp_dir().join(format!("lemo-wan22-mock-{job_id}"));
        let result = process_queued_generation_job(
            &connection,
            &registry,
            job_id,
            &output_dir,
            Some(Path::new("local-image-path-never-read-or-uploaded.png")),
            config(),
        )
        .expect("process fixture job");
        assert_eq!(result.status, GenerationJobStatus::Succeeded);
        assert_eq!(transport.submissions.load(Ordering::SeqCst), 1);
        assert_eq!(transport.downloads.load(Ordering::SeqCst), 1);
        assert!(result.result_relative_path.is_some());
        assert!(
            process_queued_generation_job(
                &connection,
                &registry,
                job_id,
                &output_dir,
                Some(Path::new("local-image-path-never-read-or-uploaded.png")),
                config(),
            )
            .is_err()
        );
        assert_eq!(transport.submissions.load(Ordering::SeqCst), 1);
        let _ = std::fs::remove_dir_all(output_dir);
    }

    #[test]
    fn handles_provider_error_timeout_and_malformed_response_as_failed_jobs() {
        let cases = [
            (
                MockTransport::error(provider_error("fixture_error", "fixture provider error")),
                "fixture_error",
            ),
            (
                MockTransport::error(provider_error("transport_timeout", "fixture timeout")),
                "submission_outcome_unknown",
            ),
        ];
        for (transport, expected_code) in cases {
            let transport = Arc::new(transport);
            let provider = Arc::new(HuggingFaceWan22Provider::with_mock_transport(
                transport.clone(),
            ));
            let registry = registry(provider);
            let connection = database();
            let job_id = queue_fixture_job(&connection, &registry);
            assert!(
                process_queued_generation_job(
                    &connection,
                    &registry,
                    job_id,
                    &std::env::temp_dir().join(format!("lemo-wan22-error-{job_id}")),
                    Some(Path::new("fixture.png")),
                    config(),
                )
                .is_err()
            );
            let failed = get_generation_job(&connection, job_id)
                .expect("load failed job")
                .expect("job exists");
            assert_eq!(failed.status, GenerationJobStatus::Failed);
            assert_eq!(failed.error.expect("failure details").code, expected_code);
            assert_eq!(transport.submissions.load(Ordering::SeqCst), 1);
            assert_eq!(transport.downloads.load(Ordering::SeqCst), 0);
        }

        let transport = Arc::new(MockTransport {
            result: json!({
                "structuredContent": {
                    "Download Original MP4": {"url": "https://example.invalid/no-path.mp4"}
                }
            }),
            submission_error: None,
            submissions: AtomicUsize::new(0),
            downloads: AtomicUsize::new(0),
        });
        let provider = Arc::new(HuggingFaceWan22Provider::with_mock_transport(transport));
        let registry = registry(provider);
        let connection = database();
        let job_id = queue_fixture_job(&connection, &registry);
        assert!(
            process_queued_generation_job(
                &connection,
                &registry,
                job_id,
                &std::env::temp_dir().join(format!("lemo-wan22-malformed-{job_id}")),
                Some(Path::new("fixture.png")),
                config(),
            )
            .is_err()
        );
        let failed = get_generation_job(&connection, job_id)
            .expect("load malformed job")
            .expect("job exists");
        assert_eq!(
            failed.error.expect("failure details").code,
            "malformed_response"
        );
    }

    #[test]
    fn interrupted_submission_is_failed_without_resubmission() {
        let transport = Arc::new(MockTransport::success());
        let provider = Arc::new(HuggingFaceWan22Provider::with_mock_transport(
            transport.clone(),
        ));
        let registry = registry(provider);
        let connection = database();
        let job = create_generation_job(&connection, &fixture_job_request()).expect("create job");
        connection
            .execute(
                "UPDATE video_generation_jobs SET status = 'submitting' WHERE id = ?1",
                [job.id],
            )
            .expect("simulate interrupted submission");
        let recovered = recover_interrupted_generation_jobs(
            &connection,
            &registry,
            &std::env::temp_dir(),
            config(),
        )
        .expect("recover interrupted job");
        assert_eq!(recovered[0].status, GenerationJobStatus::Failed);
        assert_eq!(
            recovered[0].error.as_ref().expect("failure details").code,
            "submission_interrupted"
        );
        assert_eq!(transport.submissions.load(Ordering::SeqCst), 0);
    }

    #[test]
    fn explicit_retry_creates_a_new_job_and_preserves_failed_history() {
        let transport = Arc::new(MockTransport::error(provider_error(
            "fixture_error",
            "fixture provider error",
        )));
        let provider = Arc::new(HuggingFaceWan22Provider::with_mock_transport(transport));
        let registry = registry(provider);
        let connection = database();
        let original_id = queue_fixture_job(&connection, &registry);
        let _ = process_queued_generation_job(
            &connection,
            &registry,
            original_id,
            &std::env::temp_dir().join(format!("lemo-wan22-retry-{original_id}")),
            Some(Path::new("fixture.png")),
            config(),
        );
        let retry = retry_generation_job(&connection, original_id).expect("create explicit retry");
        assert_ne!(retry.id, original_id);
        assert_eq!(retry.retry_of_job_id, Some(original_id));
        assert_eq!(retry.status, GenerationJobStatus::Draft);
        assert_eq!(
            get_generation_job(&connection, original_id)
                .expect("load original")
                .expect("original remains")
                .status,
            GenerationJobStatus::Failed
        );
    }

    #[test]
    fn live_provider_and_cancellation_are_disabled_without_any_network_transport() {
        let provider = HuggingFaceWan22Provider::new();
        let error = provider
            .submit(&fixture_job_request(), Some(Path::new("fixture.png")))
            .expect_err("live generation disabled");
        assert_eq!(error.code, "live_generation_disabled");
        assert_eq!(
            provider.cancel("not-a-remote-operation").unwrap_err().code,
            "cancellation_unsupported"
        );
    }
}
