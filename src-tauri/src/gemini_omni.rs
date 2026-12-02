use crate::video_generation::{
    GenerationJobRequest, GenerationMode, ProviderAvailability, ProviderConfigurationStatus,
    ProviderCostPolicy, ProviderError, ProviderJobStatus, ProviderPriceRate, ProviderPricing,
    VideoGenerationProvider, VideoOutputMetadata, VideoProviderCapabilities,
    VideoProviderDescriptor,
};
use base64::Engine;
use base64::engine::general_purpose::STANDARD as BASE64;
use serde::Deserialize;
use serde_json::json;
use std::fs;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

const API_ROOT: &str = "https://generativelanguage.googleapis.com/v1beta";
const MODEL_ID: &str = "gemini-omni-1.2-flash";
const PRICING_SOURCE: &str = "https://ai.google.dev/gemini-api/docs/pricing#gemini-omni-1.2-flash";
const REQUEST_TIMEOUT: Duration = Duration::from_secs(15 * 60);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GeminiHttpMethod {
    Get,
    Post,
}

pub struct GeminiHttpRequest {
    pub method: GeminiHttpMethod,
    pub url: String,
    pub headers: Vec<(String, String)>,
    pub body: Option<Vec<u8>>,
}

#[derive(Debug)]
pub struct GeminiHttpResponse {
    pub status: u16,
    pub body: Vec<u8>,
}

pub trait GeminiHttpTransport: Send + Sync {
    fn execute(
        &self,
        request: GeminiHttpRequest,
        timeout: Duration,
    ) -> Result<GeminiHttpResponse, ProviderError>;
}

pub trait GeminiCredentialStore: Send + Sync {
    fn with_api_key(
        &self,
        use_key: &mut dyn FnMut(&str) -> Result<(), ProviderError>,
    ) -> Result<(), ProviderError>;
}

struct DisabledGeminiTransport;

impl GeminiHttpTransport for DisabledGeminiTransport {
    fn execute(
        &self,
        _request: GeminiHttpRequest,
        _timeout: Duration,
    ) -> Result<GeminiHttpResponse, ProviderError> {
        Err(provider_error(
            "real_requests_disabled",
            "Gemini real requests are disabled until backend OS credential storage and an approved live transport are implemented.",
            false,
        ))
    }
}

pub struct GeminiOmniProvider {
    descriptor: VideoProviderDescriptor,
    transport: Arc<dyn GeminiHttpTransport>,
}

impl GeminiOmniProvider {
    pub fn unconfigured() -> Self {
        Self {
            descriptor: descriptor(
                ProviderAvailability::Unavailable,
                ProviderConfigurationStatus::NeedsConfiguration,
            ),
            transport: Arc::new(DisabledGeminiTransport),
        }
    }

    fn execute(&self, request: GeminiHttpRequest) -> Result<GeminiHttpResponse, ProviderError> {
        self.transport.execute(request, REQUEST_TIMEOUT)
    }
}

impl VideoGenerationProvider for GeminiOmniProvider {
    fn descriptor(&self) -> VideoProviderDescriptor {
        self.descriptor.clone()
    }

    fn submit(
        &self,
        request: &GenerationJobRequest,
        reference_image: Option<&Path>,
    ) -> Result<String, ProviderError> {
        if self.descriptor.configuration_status != ProviderConfigurationStatus::Ready
            || self.descriptor.availability != ProviderAvailability::Available
        {
            return Err(provider_error(
                "provider_not_configured",
                "Gemini real generation is disabled; only mocked transport tests are configured.",
                false,
            ));
        }
        if request.model_id != MODEL_ID {
            return Err(provider_error(
                "unsupported_model",
                "This adapter does not switch models and only recognizes Gemini Omni 1.2 Flash.",
                false,
            ));
        }
        if request
            .negative_prompt
            .as_ref()
            .is_some_and(|prompt| prompt.trim().is_empty())
        {
            return Err(provider_error(
                "invalid_negative_prompt",
                "A supplied negative prompt cannot be blank.",
                false,
            ));
        }
        let body = serialize_interaction_request(request, reference_image)?;
        let response = self.execute(GeminiHttpRequest {
            method: GeminiHttpMethod::Post,
            url: format!("{API_ROOT}/interactions"),
            headers: vec![("Content-Type".to_string(), "application/json".to_string())],
            body: Some(body),
        })?;
        ensure_success(response)
            .and_then(|response| {
                serde_json::from_slice::<RestInteraction>(&response.body).map_err(|error| {
                    provider_error(
                        "invalid_interaction_response",
                        format!("Gemini returned an unreadable interaction response: {error}"),
                        false,
                    )
                })
            })
            .and_then(|interaction| {
                if interaction.status != "completed" {
                    return Err(provider_error(
                        "generation_failed",
                        interaction
                            .error
                            .and_then(|error| error.message)
                            .unwrap_or_else(|| {
                                format!(
                                    "Gemini interaction ended with status {}.",
                                    interaction.status
                                )
                            }),
                        false,
                    ));
                }
                let video_uri = interaction
                    .steps
                    .into_iter()
                    .filter(|step| step.step_type == "model_output")
                    .flat_map(|step| step.content)
                    .find(|content| content.content_type == "video")
                    .and_then(|content| content.uri)
                    .ok_or_else(|| {
                        provider_error(
                            "missing_video_uri",
                            "Gemini completed the interaction without the requested video URI.",
                            false,
                        )
                    })?;
                file_id_from_uri(&video_uri)
            })
    }

    fn poll(&self, provider_job_id: &str) -> Result<ProviderJobStatus, ProviderError> {
        validate_file_id(provider_job_id)?;
        let response = self.execute(GeminiHttpRequest {
            method: GeminiHttpMethod::Get,
            url: format!("{API_ROOT}/files/{provider_job_id}"),
            headers: Vec::new(),
            body: None,
        })?;
        let response = ensure_success(response)?;
        let file: RestFile = serde_json::from_slice(&response.body).map_err(|error| {
            provider_error(
                "invalid_file_response",
                format!("Gemini returned an unreadable video-file status: {error}"),
                false,
            )
        })?;
        match file.state.as_str() {
            "PROCESSING" => Ok(ProviderJobStatus::Processing { progress: None }),
            "ACTIVE" => Ok(ProviderJobStatus::Succeeded),
            "FAILED" => Err(provider_error(
                "video_file_failed",
                "Gemini reported that the generated video file failed processing.",
                false,
            )),
            state => Err(provider_error(
                "unknown_file_state",
                format!("Gemini returned an unsupported video-file state: {state}"),
                false,
            )),
        }
    }

    fn cancel(&self, _provider_job_id: &str) -> Result<(), ProviderError> {
        Err(provider_error(
            "cancellation_unsupported",
            "Gemini Omni video generation does not document a cancellable generation operation.",
            false,
        ))
    }

    fn download_result(
        &self,
        provider_job_id: &str,
        request: &GenerationJobRequest,
        destination: &Path,
    ) -> Result<VideoOutputMetadata, ProviderError> {
        validate_file_id(provider_job_id)?;
        let response = self.execute(GeminiHttpRequest {
            method: GeminiHttpMethod::Get,
            url: format!("{API_ROOT}/files/{provider_job_id}:download?alt=media"),
            headers: Vec::new(),
            body: None,
        })?;
        let response = ensure_success(response)?;
        fs::write(destination, &response.body).map_err(|error| {
            provider_error(
                "video_storage_failed",
                format!("Could not store the downloaded Gemini video: {error}"),
                false,
            )
        })?;
        let (width, height) = expected_dimensions(&request.resolution, &request.aspect_ratio)?;
        Ok(VideoOutputMetadata {
            content_type: "video/mp4".to_string(),
            file_size_bytes: response.body.len() as u64,
            duration_seconds: request.duration_seconds,
            width,
            height,
        })
    }
}

fn descriptor(
    availability: ProviderAvailability,
    configuration_status: ProviderConfigurationStatus,
) -> VideoProviderDescriptor {
    VideoProviderDescriptor {
        id: "google-gemini".to_string(),
        display_name: "Gemini Omni Flash".to_string(),
        availability,
        configuration_status,
        capabilities: VideoProviderCapabilities {
            models: vec![MODEL_ID.to_string()],
            modes: vec![GenerationMode::TextToVideo, GenerationMode::ImageToVideo],
            aspect_ratios: vec!["16:9".to_string(), "9:16".to_string()],
            min_duration_seconds: 3,
            max_duration_seconds: 15,
            resolutions: vec![
                "360p".to_string(),
                "720p".to_string(),
                "1080p".to_string(),
                "4k".to_string(),
            ],
            supports_cancellation: false,
            supports_audio_generation: true,
        },
        cost_policy: ProviderCostPolicy::MayIncurCost,
        cost_quota: None,
        pricing: Some(ProviderPricing {
            rates_per_second: vec![
                ProviderPriceRate {
                    resolution: "360p".to_string(),
                    usd_per_second: 0.023,
                },
                ProviderPriceRate {
                    resolution: "720p".to_string(),
                    usd_per_second: 0.07,
                },
                ProviderPriceRate {
                    resolution: "1080p".to_string(),
                    usd_per_second: 0.104,
                },
                ProviderPriceRate {
                    resolution: "4k".to_string(),
                    usd_per_second: 0.209,
                },
            ],
            source_url: PRICING_SOURCE.to_string(),
            verified_on: "2026-11-30".to_string(),
            note: "Approximate published Standard-tier video-output rates; actual billed output-token usage may differ.".to_string(),
        }),
        mock_only: true,
    }
}

fn serialize_interaction_request(
    request: &GenerationJobRequest,
    reference_image: Option<&Path>,
) -> Result<Vec<u8>, ProviderError> {
    let prompt = match request.negative_prompt.as_deref() {
        Some(negative_prompt) => {
            format!(
                "{}\nAvoid these elements: {}",
                request.prompt, negative_prompt
            )
        }
        None => request.prompt.clone(),
    };
    let input = match request.mode {
        GenerationMode::TextToVideo => {
            if reference_image.is_some() {
                return Err(provider_error(
                    "unexpected_reference_image",
                    "Text-to-video does not accept a reference image in this adapter.",
                    false,
                ));
            }
            json!(prompt)
        }
        GenerationMode::ImageToVideo => {
            let image_path = reference_image.ok_or_else(|| {
                provider_error(
                    "reference_image_missing",
                    "Image-to-video requires a local reference image.",
                    false,
                )
            })?;
            let mime_type = image_mime_type(image_path)?;
            let image = fs::read(image_path).map_err(|error| {
                provider_error(
                    "reference_image_read_failed",
                    format!("Could not read the selected reference image: {error}"),
                    false,
                )
            })?;
            json!([
                {
                    "type": "image",
                    "data": BASE64.encode(image),
                    "mime_type": mime_type
                },
                { "type": "text", "text": prompt }
            ])
        }
    };
    serde_json::to_vec(&json!({
        "model": MODEL_ID,
        "input": input,
        "response_format": {
            "type": "video",
            "delivery": "uri",
            "aspect_ratio": request.aspect_ratio,
            "resolution": request.resolution,
            "duration": format!("{}s", request.duration_seconds)
        }
    }))
    .map_err(|error| {
        provider_error(
            "request_serialization_failed",
            format!("Could not serialize the Gemini request: {error}"),
            false,
        )
    })
}

fn image_mime_type(path: &Path) -> Result<&'static str, ProviderError> {
    match path
        .extension()
        .and_then(|extension| extension.to_str())
        .map(str::to_ascii_lowercase)
        .as_deref()
    {
        Some("jpg" | "jpeg") => Ok("image/jpeg"),
        Some("png") => Ok("image/png"),
        _ => Err(provider_error(
            "unsupported_reference_image",
            "Gemini reference images must be JPEG or PNG.",
            false,
        )),
    }
}

fn expected_dimensions(resolution: &str, aspect_ratio: &str) -> Result<(u32, u32), ProviderError> {
    let landscape = match resolution {
        "360p" => (640, 360),
        "720p" => (1280, 720),
        "1080p" => (1920, 1080),
        "4k" => (3840, 2160),
        _ => {
            return Err(provider_error(
                "unsupported_resolution",
                "The requested Gemini video resolution is unsupported.",
                false,
            ));
        }
    };
    match aspect_ratio {
        "16:9" => Ok(landscape),
        "9:16" => Ok((landscape.1, landscape.0)),
        _ => Err(provider_error(
            "unsupported_aspect_ratio",
            "The requested Gemini aspect ratio is unsupported.",
            false,
        )),
    }
}

fn file_id_from_uri(uri: &str) -> Result<String, ProviderError> {
    let file_id = uri
        .strip_prefix("files/")
        .unwrap_or_else(|| uri.rsplit_once("/files/").map_or("", |(_, tail)| tail))
        .split([':', '?', '/'])
        .next()
        .unwrap_or_default();
    validate_file_id(file_id)?;
    Ok(file_id.to_string())
}

fn validate_file_id(file_id: &str) -> Result<(), ProviderError> {
    if file_id.is_empty()
        || file_id.len() > 128
        || !file_id
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
    {
        return Err(provider_error(
            "invalid_video_file_id",
            "Gemini returned an invalid generated-video file ID.",
            false,
        ));
    }
    Ok(())
}

#[derive(Deserialize)]
struct RestInteraction {
    status: String,
    #[serde(default)]
    steps: Vec<RestStep>,
    error: Option<RestError>,
}

#[derive(Deserialize)]
struct RestStep {
    #[serde(rename = "type")]
    step_type: String,
    #[serde(default)]
    content: Vec<RestContent>,
}

#[derive(Deserialize)]
struct RestContent {
    #[serde(rename = "type")]
    content_type: String,
    uri: Option<String>,
}

#[derive(Deserialize)]
struct RestFile {
    state: String,
}

#[derive(Deserialize)]
struct RestError {
    message: Option<String>,
}

fn ensure_success(response: GeminiHttpResponse) -> Result<GeminiHttpResponse, ProviderError> {
    if (200..300).contains(&response.status) {
        return Ok(response);
    }
    let error_text = String::from_utf8_lossy(&response.body).to_ascii_lowercase();
    let (code, message, retryable) = match response.status {
        401 | 403 => (
            "authentication_failed",
            "Gemini rejected authentication. No API key is configured in this build.",
            false,
        ),
        429 if error_text.contains("quota")
            || error_text.contains("billing")
            || error_text.contains("resource_exhausted") =>
        {
            (
                "quota_or_billing_limit",
                "Gemini reported a quota or billing limit.",
                false,
            )
        }
        429 => ("rate_limited", "Gemini rate-limited the request.", true),
        408 | 504 => ("transport_timeout", "The Gemini request timed out.", true),
        500..=599 => (
            "provider_unavailable",
            "Gemini returned a temporary server error.",
            true,
        ),
        _ => (
            "provider_request_failed",
            "Gemini rejected the request.",
            false,
        ),
    };
    Err(provider_error(code, message, retryable))
}

fn provider_error(code: &str, message: impl Into<String>, retryable: bool) -> ProviderError {
    ProviderError {
        code: code.to_string(),
        message: message.into(),
        retryable,
    }
}

#[cfg(test)]
impl GeminiOmniProvider {
    fn with_mock_transport(transport: Arc<dyn GeminiHttpTransport>) -> Self {
        Self {
            descriptor: descriptor(
                ProviderAvailability::Available,
                ProviderConfigurationStatus::Ready,
            ),
            transport,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::video_generation::{
        GenerationJobStatus, OrchestratorConfig, VideoProviderRegistry, create_generation_job,
        get_generation_job, process_queued_generation_job, queue_generation_job,
        recover_interrupted_generation_jobs,
    };
    use rusqlite::Connection;
    use std::collections::VecDeque;
    use std::sync::Mutex;

    #[derive(Default)]
    struct MockTransport {
        responses: Mutex<VecDeque<Result<GeminiHttpResponse, ProviderError>>>,
        requests: Mutex<Vec<(GeminiHttpMethod, String, Option<Vec<u8>>)>>,
    }

    impl MockTransport {
        fn with_responses(responses: Vec<Result<GeminiHttpResponse, ProviderError>>) -> Self {
            Self {
                responses: Mutex::new(responses.into()),
                requests: Mutex::new(Vec::new()),
            }
        }

        fn request_count(&self) -> usize {
            self.requests.lock().expect("lock mock requests").len()
        }
    }

    impl GeminiHttpTransport for MockTransport {
        fn execute(
            &self,
            request: GeminiHttpRequest,
            timeout: Duration,
        ) -> Result<GeminiHttpResponse, ProviderError> {
            assert_eq!(timeout, REQUEST_TIMEOUT);
            self.requests.lock().expect("lock mock requests").push((
                request.method,
                request.url,
                request.body,
            ));
            self.responses
                .lock()
                .expect("lock mock responses")
                .pop_front()
                .unwrap_or_else(|| {
                    Err(provider_error(
                        "mock_response_missing",
                        "Mock fixture has no response.",
                        false,
                    ))
                })
        }
    }

    fn response(status: u16, body: &[u8]) -> Result<GeminiHttpResponse, ProviderError> {
        Ok(GeminiHttpResponse {
            status,
            body: body.to_vec(),
        })
    }

    fn fixture_request() -> GenerationJobRequest {
        GenerationJobRequest {
            project_id: 1,
            scene_id: Some("scene-1".to_string()),
            prompt: "A quiet ocean at sunrise".to_string(),
            negative_prompt: None,
            reference_image_id: None,
            duration_seconds: 5,
            aspect_ratio: "16:9".to_string(),
            resolution: "720p".to_string(),
            mode: GenerationMode::TextToVideo,
            provider_id: "google-gemini".to_string(),
            model_id: MODEL_ID.to_string(),
        }
    }

    fn fixture_database() -> Connection {
        let connection = Connection::open_in_memory().expect("open fixture database");
        crate::initialize_schema(&connection).expect("initialize fixture database");
        connection
            .execute(
                "INSERT INTO projects (name, production_type, description)
                     VALUES ('Gemini mock fixture project', 'general', '')",
                [],
            )
            .expect("insert fixture project");
        connection
    }

    fn mock_registry(provider: Arc<GeminiOmniProvider>) -> VideoProviderRegistry {
        let registry = VideoProviderRegistry::default();
        registry.register(provider).expect("register mock provider");
        registry
    }

    #[test]
    fn registers_mock_only_provider_as_unavailable_without_network_access() {
        let provider = GeminiOmniProvider::unconfigured();
        let descriptor = provider.descriptor();
        assert_eq!(descriptor.id, "google-gemini");
        assert_eq!(descriptor.availability, ProviderAvailability::Unavailable);
        assert_eq!(
            descriptor.configuration_status,
            ProviderConfigurationStatus::NeedsConfiguration
        );
        assert!(descriptor.mock_only);
        assert!(descriptor.capabilities.supports_audio_generation);
        assert_eq!(descriptor.capabilities.models, vec![MODEL_ID]);
        assert_eq!(
            descriptor
                .pricing
                .as_ref()
                .expect("published reference pricing")
                .rates_per_second
                .iter()
                .find(|rate| rate.resolution == "720p")
                .expect("720p reference rate")
                .usd_per_second,
            0.07
        );

        let request = fixture_request();
        assert_eq!(
            provider
                .submit(&request, None)
                .expect_err("live submission stays disabled")
                .code,
            "provider_not_configured"
        );
    }

    #[test]
    fn requires_explicit_approval_for_gemini_reference_cost() {
        let transport = Arc::new(MockTransport::default());
        let provider = Arc::new(GeminiOmniProvider::with_mock_transport(transport));
        let registry = mock_registry(provider);
        let connection = fixture_database();
        let job = create_generation_job(&connection, &fixture_request()).expect("create job");
        assert!(
            queue_generation_job(&connection, &registry, job.id, false).is_err(),
            "a cost-incurring model must not queue without user approval"
        );
        let queued =
            queue_generation_job(&connection, &registry, job.id, true).expect("approve cost");
        assert_eq!(queued.status, GenerationJobStatus::Queued);
        assert!((queued.estimated_cost_usd.expect("cost estimate") - 0.35).abs() < 0.000_001);
        assert!(queued.cost_approved);
    }

    #[test]
    fn serializes_documented_text_and_image_interaction_inputs() {
        let request = fixture_request();
        let text: serde_json::Value =
            serde_json::from_slice(&serialize_interaction_request(&request, None).unwrap())
                .unwrap();
        assert_eq!(text["model"], MODEL_ID);
        assert_eq!(text["input"], request.prompt);
        assert_eq!(text["response_format"]["type"], "video");
        assert_eq!(text["response_format"]["delivery"], "uri");
        assert_eq!(text["response_format"]["aspect_ratio"], "16:9");
        assert_eq!(text["response_format"]["resolution"], "720p");
        assert_eq!(text["response_format"]["duration"], "5s");

        let image_path =
            std::env::temp_dir().join(format!("lemo-gemini-reference-{}.png", std::process::id()));
        fs::write(&image_path, b"test image fixture").expect("write image fixture");
        let mut image_request = request;
        image_request.mode = GenerationMode::ImageToVideo;
        image_request.reference_image_id = Some("image-1".to_string());
        image_request.negative_prompt = Some("text overlay".to_string());
        let image: serde_json::Value = serde_json::from_slice(
            &serialize_interaction_request(&image_request, Some(&image_path)).unwrap(),
        )
        .unwrap();
        assert_eq!(image["input"][0]["type"], "image");
        assert_eq!(image["input"][0]["mime_type"], "image/png");
        assert_eq!(
            image["input"][0]["data"],
            BASE64.encode(b"test image fixture")
        );
        assert!(
            image["input"][1]["text"]
                .as_str()
                .unwrap()
                .contains("Avoid these elements: text overlay")
        );
        fs::remove_file(image_path).expect("remove image fixture");
    }

    #[test]
    fn maps_auth_quota_rate_limit_timeout_and_provider_failures() {
        for (status, body, expected_code, retryable) in [
            (
                401,
                br#"{"error":"unauthorized"}"#.as_slice(),
                "authentication_failed",
                false,
            ),
            (
                429,
                br#"{"error":"RESOURCE_EXHAUSTED quota"}"#.as_slice(),
                "quota_or_billing_limit",
                false,
            ),
            (
                429,
                br#"{"error":"rate limit"}"#.as_slice(),
                "rate_limited",
                true,
            ),
            (
                504,
                br#"{"error":"timeout"}"#.as_slice(),
                "transport_timeout",
                true,
            ),
            (
                503,
                br#"{"error":"unavailable"}"#.as_slice(),
                "provider_unavailable",
                true,
            ),
        ] {
            let error = ensure_success(GeminiHttpResponse {
                status,
                body: body.to_vec(),
            })
            .expect_err("error response must fail");
            assert_eq!(error.code, expected_code);
            assert_eq!(error.retryable, retryable);
        }
    }

    #[test]
    fn mock_transport_runs_full_generation_lifecycle_and_validates_retrieval() {
        let media = b"\0\0\0\x18ftypisomfake";
        let transport = Arc::new(MockTransport::with_responses(vec![
                response(
                    200,
                    br#"{"status":"completed","steps":[{"type":"model_output","content":[{"type":"video","uri":"files/mock-video-1"}]}]}"#,
                ),
                Err(provider_error(
                    "interrupted_poll",
                    "Expected one interrupted mock poll.",
                    true,
                )),
                response(200, br#"{"state":"PROCESSING"}"#),
                response(200, br#"{"state":"ACTIVE"}"#),
                response(200, media),
            ]));
        let provider = Arc::new(GeminiOmniProvider::with_mock_transport(transport.clone()));
        let registry = mock_registry(provider);
        let connection = fixture_database();
        let request = fixture_request();
        let job = create_generation_job(&connection, &request).expect("create mock job");
        queue_generation_job(&connection, &registry, job.id, true).expect("approve mock cost");
        let storage = std::env::temp_dir().join(format!(
            "lemo-gemini-lifecycle-{}-{}",
            std::process::id(),
            job.id
        ));
        let result = process_queued_generation_job(
            &connection,
            &registry,
            job.id,
            &storage,
            None,
            OrchestratorConfig {
                poll_interval: Duration::ZERO,
                timeout: Duration::from_secs(1),
            },
        )
        .expect("complete mock lifecycle");
        assert_eq!(result.status, GenerationJobStatus::Succeeded);
        assert!((result.estimated_cost_usd.expect("cost estimate") - 0.35).abs() < 0.000_001);
        assert!(result.cost_approved);
        assert_eq!(transport.request_count(), 5);
        assert_eq!(
            result
                .result_metadata
                .expect("video metadata")
                .file_size_bytes,
            media.len() as u64
        );
        let _ = fs::remove_dir_all(storage);
    }

    #[test]
    fn resumes_persisted_provider_file_without_resubmitting() {
        let transport = Arc::new(MockTransport::with_responses(vec![
            response(200, br#"{"state":"ACTIVE"}"#),
            response(200, b"\0\0\0\x18ftypisomfixture"),
        ]));
        let provider = Arc::new(GeminiOmniProvider::with_mock_transport(transport.clone()));
        let registry = mock_registry(provider);
        let connection = fixture_database();
        let job = create_generation_job(&connection, &fixture_request()).expect("create job");
        connection
            .execute(
                "UPDATE video_generation_jobs
                     SET status = 'processing', progress = 40, provider_job_id = 'persisted-file-1'
                     WHERE id = ?1",
                [job.id],
            )
            .expect("persist interrupted operation");
        let storage = std::env::temp_dir().join(format!(
            "lemo-gemini-recovery-{}-{}",
            std::process::id(),
            job.id
        ));
        let recovered = recover_interrupted_generation_jobs(
            &connection,
            &registry,
            &storage,
            OrchestratorConfig {
                poll_interval: Duration::ZERO,
                timeout: Duration::from_secs(1),
            },
        )
        .expect("recover in-flight provider operation");
        assert_eq!(recovered[0].status, GenerationJobStatus::Succeeded);
        assert_eq!(transport.request_count(), 2);
        assert_eq!(
            get_generation_job(&connection, job.id)
                .unwrap()
                .unwrap()
                .status,
            GenerationJobStatus::Succeeded
        );
        let _ = fs::remove_dir_all(storage);
    }

    #[test]
    fn marks_interrupted_submission_failed_instead_of_resubmitting() {
        let connection = fixture_database();
        let job = create_generation_job(&connection, &fixture_request()).expect("create job");
        connection
            .execute(
                "UPDATE video_generation_jobs SET status = 'submitting' WHERE id = ?1",
                [job.id],
            )
            .expect("persist interrupted submission");
        let recovered = recover_interrupted_generation_jobs(
            &connection,
            &VideoProviderRegistry::default(),
            &std::env::temp_dir(),
            OrchestratorConfig {
                poll_interval: Duration::ZERO,
                timeout: Duration::from_secs(1),
            },
        )
        .expect("mark ambiguous submission without retry");
        assert_eq!(recovered[0].status, GenerationJobStatus::Failed);
        assert_eq!(
            recovered[0].error.as_ref().map(|error| error.code.as_str()),
            Some("submission_interrupted")
        );
    }

    #[test]
    fn failed_interaction_and_unsupported_cancellation_are_explicit() {
        let transport = Arc::new(MockTransport::with_responses(vec![response(
            200,
            br#"{"status":"failed","error":{"message":"fixture generation failed"}}"#,
        )]));
        let provider = GeminiOmniProvider::with_mock_transport(transport);
        let error = provider
            .submit(&fixture_request(), None)
            .expect_err("failed generation response");
        assert_eq!(error.code, "generation_failed");
        assert!(
            provider
                .cancel("mock-file-1")
                .expect_err("cancellation is unsupported")
                .code
                == "cancellation_unsupported"
        );
    }
}
