use crate::production_render::{
    ProductionRenderAsset, ProductionRenderDocument,
    validate_document as validate_production_document,
};
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use std::fs;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread;
use std::time::{SystemTime, UNIX_EPOCH};

const DEMO_SCENE: &str = include_str!("../motion_graphics/demo-scene.json");
const RENDER_HTML: &str = include_str!("../motion_graphics/render.html");
const OPUSCAR_INDEX_HTML: &str = include_str!("../motion_graphics/opuscar-index.html");
const PROCESSOR_SVG: &str = include_str!("../motion_graphics/processor-demo.svg");
const RENDER_SCRIPT: &str = include_str!("../motion_graphics/render.mjs");

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct MotionGraphicsScene {
    pub template: String,
    pub canvas: Canvas,
    pub duration_seconds: f64,
    pub timings: Timings,
    pub text: SceneText,
    pub palette: Palette,
    pub layout: Layout,
    pub product: ProductPlacement,
    pub callouts: Vec<Callout>,
    pub features: Vec<Feature>,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Canvas {
    pub width: u16,
    pub height: u16,
    pub fps: u16,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Timings {
    pub opening_end_seconds: f64,
    pub callouts_end_seconds: f64,
    pub features_end_seconds: f64,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SceneText {
    pub kicker: String,
    pub headline: String,
    pub product_name: String,
    pub disclaimer: String,
    pub feature_heading: String,
    pub closing_line: String,
    pub call_to_action: String,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Palette {
    pub background: String,
    pub panel: String,
    pub text: String,
    pub muted: String,
    pub accent: String,
    pub secondary_accent: String,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Layout {
    pub header_x: f64,
    pub header_y: f64,
    pub headline_x: f64,
    pub headline_y: f64,
    pub disclaimer_x: f64,
    pub disclaimer_y: f64,
    pub feature_heading_x: f64,
    pub feature_heading_y: f64,
    pub closing_line_x: f64,
    pub closing_line_y: f64,
    pub call_to_action_x: f64,
    pub call_to_action_y: f64,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ProductPlacement {
    pub image_asset: String,
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
    pub zoom_from: f64,
    pub zoom_to: f64,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Callout {
    pub label: String,
    pub start_seconds: f64,
    pub from_x: f64,
    pub from_y: f64,
    pub to_x: f64,
    pub to_y: f64,
    pub label_x: f64,
    pub label_y: f64,
    pub label_anchor: String,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Feature {
    pub label: String,
    pub start_seconds: f64,
    pub x: f64,
    pub y: f64,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct MotionGraphicsRenderResult {
    pub output_path: String,
    pub output_directory: String,
    pub width: u16,
    pub height: u16,
    pub fps: u16,
    pub duration_seconds: f64,
    pub codec: String,
    pub created_at: u64,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct OpuscarNarrationCue {
    pub scene_id: String,
    pub start_frame: u32,
    pub end_frame: u32,
    pub text: String,
}

pub fn demo_scene() -> Result<MotionGraphicsScene, String> {
    serde_json::from_str(DEMO_SCENE)
        .map_err(|error| format!("The Product Feature Showcase demo data is invalid: {error}"))
}

pub fn validate_scene(scene: &MotionGraphicsScene) -> Result<(), String> {
    if scene.template != "product-feature-showcase" {
        return Err("Only the Product Feature Showcase template is supported.".to_string());
    }
    if (scene.canvas.width, scene.canvas.height, scene.canvas.fps) != (720, 1280, 24) {
        return Err("This template exports at 720×1280 and 24 FPS.".to_string());
    }
    if !scene.duration_seconds.is_finite()
        || scene.duration_seconds <= 0.0
        || scene.duration_seconds > 120.0
    {
        return Err("Duration must be greater than 0 and no longer than 120 seconds.".to_string());
    }
    if (scene.duration_seconds * f64::from(scene.canvas.fps))
        .fract()
        .abs()
        > 0.001
    {
        return Err("Duration must end on a whole video frame at 24 FPS.".to_string());
    }
    if !scene.timings.opening_end_seconds.is_finite()
        || !scene.timings.callouts_end_seconds.is_finite()
        || !scene.timings.features_end_seconds.is_finite()
        || scene.timings.opening_end_seconds <= 0.0
        || scene.timings.callouts_end_seconds <= scene.timings.opening_end_seconds
        || scene.timings.features_end_seconds <= scene.timings.callouts_end_seconds
        || scene.timings.features_end_seconds >= scene.duration_seconds
    {
        return Err(
            "Scene section timings must be ordered and end before the video duration.".to_string(),
        );
    }
    if scene.callouts.len() != 2 {
        return Err("Product Feature Showcase requires exactly two callouts.".to_string());
    }
    if scene.features.len() != 3 {
        return Err("Product Feature Showcase requires exactly three feature labels.".to_string());
    }
    if scene.product.image_asset != "processor-demo.svg" {
        return Err(
            "The demo template only accepts its bundled local processor illustration.".to_string(),
        );
    }
    if !scene.product.width.is_finite()
        || !scene.product.height.is_finite()
        || scene.product.width <= 0.0
        || scene.product.height <= 0.0
        || !scene.product.zoom_from.is_finite()
        || !scene.product.zoom_to.is_finite()
        || scene.product.zoom_from <= 0.0
        || scene.product.zoom_to <= 0.0
        || scene.product.zoom_from > 2.0
        || scene.product.zoom_to > 2.0
    {
        return Err("Product image dimensions and zoom values must be positive and within the template limits.".to_string());
    }
    for (name, value) in [
        ("kicker", &scene.text.kicker),
        ("headline", &scene.text.headline),
        ("product name", &scene.text.product_name),
        ("disclaimer", &scene.text.disclaimer),
        ("feature heading", &scene.text.feature_heading),
        ("closing line", &scene.text.closing_line),
        ("call to action", &scene.text.call_to_action),
    ] {
        validate_text(value, name, 80)?;
    }
    for (name, value) in [
        ("background", &scene.palette.background),
        ("panel", &scene.palette.panel),
        ("text", &scene.palette.text),
        ("muted", &scene.palette.muted),
        ("accent", &scene.palette.accent),
        ("secondary accent", &scene.palette.secondary_accent),
    ] {
        if !is_hex_color(value) {
            return Err(format!("The {name} color must use the #RRGGBB format."));
        }
    }
    for (name, x, y) in [
        ("product", scene.product.x, scene.product.y),
        ("header", scene.layout.header_x, scene.layout.header_y),
        ("headline", scene.layout.headline_x, scene.layout.headline_y),
        (
            "disclaimer",
            scene.layout.disclaimer_x,
            scene.layout.disclaimer_y,
        ),
        (
            "feature heading",
            scene.layout.feature_heading_x,
            scene.layout.feature_heading_y,
        ),
        (
            "closing line",
            scene.layout.closing_line_x,
            scene.layout.closing_line_y,
        ),
        (
            "call to action",
            scene.layout.call_to_action_x,
            scene.layout.call_to_action_y,
        ),
    ] {
        validate_position(x, y, name)?;
    }
    for callout in &scene.callouts {
        validate_text(&callout.label, "callout label", 80)?;
        if !callout.start_seconds.is_finite()
            || callout.start_seconds < scene.timings.opening_end_seconds
            || callout.start_seconds >= scene.timings.callouts_end_seconds
        {
            return Err("Callout start times must fall in the callout section.".to_string());
        }
        if callout.label_anchor != "start" && callout.label_anchor != "end" {
            return Err("Callout label anchors must be “start” or “end”.".to_string());
        }
        validate_position(callout.from_x, callout.from_y, "callout start")?;
        validate_position(callout.to_x, callout.to_y, "callout target")?;
        validate_position(callout.label_x, callout.label_y, "callout label")?;
    }
    for feature in &scene.features {
        validate_text(&feature.label, "feature label", 80)?;
        if !feature.start_seconds.is_finite()
            || feature.start_seconds < scene.timings.callouts_end_seconds
            || feature.start_seconds >= scene.timings.features_end_seconds
        {
            return Err("Feature label start times must fall in the feature section.".to_string());
        }
        validate_position(feature.x, feature.y, "feature label")?;
    }
    Ok(())
}

pub fn render(
    scene: &MotionGraphicsScene,
    engine_root: &Path,
    path: Option<&std::ffi::OsStr>,
    output_root: &Path,
    mut report_progress: impl FnMut(u32, u32),
) -> Result<MotionGraphicsRenderResult, String> {
    validate_scene(scene)?;
    fs::create_dir_all(output_root).map_err(|error| {
        format!("Could not create the motion graphics output directory: {error}")
    })?;

    let render_directory = create_render_directory(output_root)?;
    let result = render_into_directory(
        scene,
        engine_root,
        path,
        &render_directory,
        &mut report_progress,
    );
    if let Err(error) = result {
        if render_directory.exists() {
            fs::remove_dir_all(&render_directory).map_err(|cleanup_error| {
                format!(
                    "{error}; could not clean the failed motion graphics render: {cleanup_error}"
                )
            })?;
        }
        return Err(error);
    }
    result
}

pub fn render_production(
    document: &ProductionRenderDocument,
    assets: &[ProductionRenderAsset],
    engine_root: &Path,
    playwright_package: &Path,
    path: Option<&std::ffi::OsStr>,
    output_root: &Path,
    mut report_progress: impl FnMut(u32, u32),
) -> Result<MotionGraphicsRenderResult, String> {
    validate_production_document(document, assets)?;
    fs::create_dir_all(output_root).map_err(|error| {
        format!("Could not create the motion graphics output directory: {error}")
    })?;

    let render_directory = create_render_directory(output_root)?;
    let result = render_production_into_directory(
        document,
        assets,
        engine_root,
        playwright_package,
        path,
        &render_directory,
        &mut report_progress,
    );
    if let Err(error) = result {
        if render_directory.exists() {
            fs::remove_dir_all(&render_directory).map_err(|cleanup_error| {
                format!("{error}; could not clean the failed production render: {cleanup_error}")
            })?;
        }
        return Err(error);
    }
    result
}

pub fn render_production_with_opuscar(
    document: &ProductionRenderDocument,
    assets: &[ProductionRenderAsset],
    narration: &[OpuscarNarrationCue],
    engine_root: &Path,
    path: Option<&std::ffi::OsStr>,
    output_root: &Path,
    mut report_progress: impl FnMut(u32, u32),
) -> Result<MotionGraphicsRenderResult, String> {
    validate_production_document(document, assets)?;
    validate_opuscar_narration(document, narration)?;
    fs::create_dir_all(output_root).map_err(|error| {
        format!("Could not create the motion graphics output directory: {error}")
    })?;

    let render_directory = create_render_directory(output_root)?;
    let result = render_production_with_opuscar_into_directory(
        document,
        assets,
        narration,
        engine_root,
        path,
        &render_directory,
        &mut report_progress,
    );
    if let Err(error) = result {
        if render_directory.exists() {
            fs::remove_dir_all(&render_directory).map_err(|cleanup_error| {
                format!("{error}; could not clean the failed production render: {cleanup_error}")
            })?;
        }
        return Err(error);
    }
    result
}

fn render_into_directory(
    scene: &MotionGraphicsScene,
    engine_root: &Path,
    path: Option<&std::ffi::OsStr>,
    render_directory: &Path,
    report_progress: &mut impl FnMut(u32, u32),
) -> Result<MotionGraphicsRenderResult, String> {
    let scene_path = render_directory.join("scene.json");
    fs::write(
        &scene_path,
        serde_json::to_vec_pretty(scene)
            .map_err(|error| format!("Could not serialize the scene data: {error}"))?,
    )
    .map_err(|error| format!("Could not save the scene data: {error}"))?;
    fs::write(render_directory.join("render.html"), RENDER_HTML)
        .map_err(|error| format!("Could not prepare the SVG renderer page: {error}"))?;
    fs::write(render_directory.join("processor-demo.svg"), PROCESSOR_SVG)
        .map_err(|error| format!("Could not prepare the demo product artwork: {error}"))?;
    let total_frames = (scene.duration_seconds * f64::from(scene.canvas.fps)).round() as u32;
    let playwright_package = engine_root
        .join("node_modules")
        .join("playwright-core")
        .join("package.json");
    run_render_script(
        engine_root,
        &playwright_package,
        path,
        render_directory,
        &scene_path,
        scene.canvas.fps,
        total_frames,
        scene.duration_seconds,
        report_progress,
    )?;
    validate_mp4(
        &render_directory.join("video.mp4"),
        scene.canvas.width,
        scene.canvas.height,
        scene.canvas.fps,
        scene.duration_seconds,
        total_frames,
        path,
    )?;
    render_result(
        render_directory,
        scene.canvas.width,
        scene.canvas.height,
        scene.canvas.fps,
        scene.duration_seconds,
    )
}

fn render_production_into_directory(
    document: &ProductionRenderDocument,
    assets: &[ProductionRenderAsset],
    engine_root: &Path,
    playwright_package: &Path,
    path: Option<&std::ffi::OsStr>,
    render_directory: &Path,
    report_progress: &mut impl FnMut(u32, u32),
) -> Result<MotionGraphicsRenderResult, String> {
    let scene_path = prepare_production_render_inputs(document, assets, render_directory)?;
    run_render_script(
        engine_root,
        playwright_package,
        path,
        render_directory,
        &scene_path,
        document.canvas.fps,
        document.total_frames,
        document.duration_seconds,
        report_progress,
    )?;
    validate_mp4(
        &render_directory.join("video.mp4"),
        document.canvas.width,
        document.canvas.height,
        document.canvas.fps,
        document.duration_seconds,
        document.total_frames,
        path,
    )?;
    render_result(
        render_directory,
        document.canvas.width,
        document.canvas.height,
        document.canvas.fps,
        document.duration_seconds,
    )
}

fn render_production_with_opuscar_into_directory(
    document: &ProductionRenderDocument,
    assets: &[ProductionRenderAsset],
    narration: &[OpuscarNarrationCue],
    engine_root: &Path,
    path: Option<&std::ffi::OsStr>,
    render_directory: &Path,
    report_progress: &mut impl FnMut(u32, u32),
) -> Result<MotionGraphicsRenderResult, String> {
    prepare_production_render_inputs(document, assets, render_directory)?;
    let narration_json = serde_json::to_vec_pretty(narration)
        .map_err(|error| format!("Could not serialize production narration cues: {error}"))?;
    fs::write(render_directory.join("narration.json"), narration_json)
        .map_err(|error| format!("Could not save production narration cues: {error}"))?;
    fs::write(
        render_directory.join("index.html"),
        OPUSCAR_INDEX_HTML,
    )
    .map_err(|error| format!("Could not prepare the Lemo-Opuscar page adapter: {error}"))?;

    run_opuscar_video(
        engine_root,
        path,
        render_directory,
        document.canvas.width,
        document.canvas.height,
        document.canvas.fps,
        document.total_frames,
        report_progress,
    )?;
    validate_mp4(
        &render_directory.join("video.mp4"),
        document.canvas.width,
        document.canvas.height,
        document.canvas.fps,
        document.duration_seconds,
        document.total_frames,
        path,
    )?;
    render_result(
        render_directory,
        document.canvas.width,
        document.canvas.height,
        document.canvas.fps,
        document.duration_seconds,
    )
}

fn prepare_production_render_inputs(
    document: &ProductionRenderDocument,
    assets: &[ProductionRenderAsset],
    render_directory: &Path,
) -> Result<PathBuf, String> {
    let scene_path = render_directory.join("scene.json");
    fs::write(
        &scene_path,
        serde_json::to_vec_pretty(document)
            .map_err(|error| format!("Could not serialize the production render data: {error}"))?,
    )
    .map_err(|error| format!("Could not save the production render data: {error}"))?;
    fs::write(render_directory.join("render.html"), RENDER_HTML)
        .map_err(|error| format!("Could not prepare the SVG renderer page: {error}"))?;
    let assets_directory = render_directory.join("assets");
    fs::create_dir_all(&assets_directory)
        .map_err(|error| format!("Could not prepare production render assets: {error}"))?;
    for asset in assets {
        let relative_path = Path::new(&asset.relative_path);
        if relative_path.is_absolute()
            || relative_path
                .components()
                .any(|component| !matches!(component, std::path::Component::Normal(_)))
        {
            return Err("A production render asset path is invalid.".to_string());
        }
        let destination = render_directory.join(relative_path);
        let parent = destination
            .parent()
            .ok_or_else(|| "Could not prepare a production render asset folder.".to_string())?;
        fs::create_dir_all(parent)
            .map_err(|error| format!("Could not prepare production render assets: {error}"))?;
        fs::copy(&asset.source_path, &destination).map_err(|error| {
            format!("Could not copy required project image to the render folder: {error}")
        })?;
    }
    Ok(scene_path)
}

fn validate_opuscar_narration(
    document: &ProductionRenderDocument,
    narration: &[OpuscarNarrationCue],
) -> Result<(), String> {
    for cue in narration {
        let Some(scene) = document.scenes.iter().find(|scene| scene.id == cue.scene_id) else {
            return Err("A narration cue refers to a scene outside the approved storyboard.".to_string());
        };
        if cue.text.trim().is_empty()
            || cue.start_frame != scene.start_frame
            || cue.end_frame != scene.end_frame
        {
            return Err("A narration cue does not match its approved scene timing.".to_string());
        }
    }
    Ok(())
}

fn run_opuscar_video(
    engine_root: &Path,
    path: Option<&std::ffi::OsStr>,
    render_directory: &Path,
    width: u16,
    height: u16,
    fps: u16,
    total_frames: u32,
    report_progress: &mut impl FnMut(u32, u32),
) -> Result<(), String> {
    let script_path = engine_root.join("core").join("render").join("video.mjs");
    let output_path = render_directory.join("video.mp4");
    let size = format!("{width}x{height}");
    let arguments = [
        script_path.as_os_str().to_owned(),
        render_directory.as_os_str().to_owned(),
        "--fps".into(),
        fps.to_string().into(),
        "--workers".into(),
        "1".into(),
        "--size".into(),
        size.clone().into(),
        "--out".into(),
        output_path.as_os_str().to_owned(),
    ];
    let invocation = serde_json::json!({
        "executable": "node",
        "arguments": arguments.iter().map(|argument| argument.to_string_lossy()).collect::<Vec<_>>(),
    });
    fs::write(
        render_directory.join("engine-invocation.json"),
        serde_json::to_vec_pretty(&invocation)
            .map_err(|error| format!("Could not serialize the Lemo-Opuscar invocation: {error}"))?,
    )
    .map_err(|error| format!("Could not record the Lemo-Opuscar invocation: {error}"))?;

    let mut command = Command::new("node");
    command
        .args(&arguments)
        .current_dir(engine_root)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    if let Some(path) = path {
        command.env("PATH", path);
    }
    let mut child = command.spawn().map_err(|error| {
        format!("Could not start Lemo-Opuscar core/render/video.mjs with Node.js: {error}")
    })?;
    let stdout = child
        .stdout
        .take()
        .ok_or_else(|| "Could not capture Lemo-Opuscar render progress.".to_string())?;
    let stderr = child
        .stderr
        .take()
        .ok_or_else(|| "Could not capture Lemo-Opuscar diagnostics.".to_string())?;
    let stderr_reader = thread::spawn(move || {
        let mut tail = VecDeque::new();
        for line in BufReader::new(stderr).lines() {
            let line =
                line.map_err(|error| format!("Could not read Lemo-Opuscar diagnostics: {error}"))?;
            tail.push_back(line);
            if tail.len() > 80 {
                tail.pop_front();
            }
        }
        Ok::<String, String>(tail.into_iter().collect::<Vec<_>>().join("\n"))
    });

    let mut stdout_tail = VecDeque::new();
    for line in BufReader::new(stdout).lines() {
        let line = match line {
            Ok(line) => line,
            Err(error) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(format!("Could not read Lemo-Opuscar progress: {error}"));
            }
        };
        stdout_tail.push_back(line.clone());
        if stdout_tail.len() > 40 {
            stdout_tail.pop_front();
        }
        if let Some((current, _)) = parse_opuscar_progress(&line) {
            report_progress(current, total_frames);
        } else if line.starts_with("done ") {
            report_progress(total_frames, total_frames);
        }
    }
    let status = child
        .wait()
        .map_err(|error| format!("Could not wait for Lemo-Opuscar to finish: {error}"))?;
    let diagnostics = stderr_reader
        .join()
        .map_err(|_| "The Lemo-Opuscar diagnostics reader stopped unexpectedly.".to_string())??;
    if !status.success() {
        let stdout = stdout_tail.into_iter().collect::<Vec<_>>().join("\n");
        let detail = [diagnostics.trim(), stdout.trim()]
            .into_iter()
            .filter(|part| !part.is_empty())
            .collect::<Vec<_>>()
            .join("\n");
        return Err(if detail.is_empty() {
            format!("Lemo-Opuscar video.mjs failed with {status}.")
        } else {
            format!("Lemo-Opuscar video.mjs failed with {status}:\n{detail}")
        });
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn run_render_script(
    engine_root: &Path,
    playwright_package: &Path,
    path: Option<&std::ffi::OsStr>,
    render_directory: &Path,
    scene_path: &Path,
    fps: u16,
    total_frames: u32,
    duration_seconds: f64,
    report_progress: &mut impl FnMut(u32, u32),
) -> Result<(), String> {
    let script_path = render_directory.join("render.mjs");
    fs::write(&script_path, RENDER_SCRIPT)
        .map_err(|error| format!("Could not prepare the local render runner: {error}"))?;
    let output_path = render_directory.join("video.mp4");
    let mut command = Command::new("node");
    command
        .arg(&script_path)
        .arg("--engine-root")
        .arg(engine_root)
        .arg("--playwright-package")
        .arg(playwright_package)
        .arg("--scene")
        .arg(&scene_path)
        .arg("--output")
        .arg(&output_path)
        .arg("--fps")
        .arg(fps.to_string())
        .arg("--frames")
        .arg(total_frames.to_string())
        .arg("--duration")
        .arg(duration_seconds.to_string())
        .current_dir(render_directory)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    if let Some(path) = path {
        command.env("PATH", path);
    }
    let mut child = command.spawn().map_err(|error| {
        format!("Could not start the local motion graphics renderer with Node.js: {error}")
    })?;
    let stdout = child
        .stdout
        .take()
        .ok_or_else(|| "Could not capture motion graphics render progress.".to_string())?;
    let stderr = child
        .stderr
        .take()
        .ok_or_else(|| "Could not capture motion graphics renderer diagnostics.".to_string())?;
    let stderr_reader = thread::spawn(move || {
        let mut tail = Vec::new();
        for line in BufReader::new(stderr).lines() {
            let line =
                line.map_err(|error| format!("Could not read renderer diagnostics: {error}"))?;
            tail.push(line);
            if tail.len() > 40 {
                tail.remove(0);
            }
        }
        Ok::<String, String>(tail.join("\n"))
    });

    for line in BufReader::new(stdout).lines() {
        let line = match line {
            Ok(line) => line,
            Err(error) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(format!(
                    "Could not read motion graphics render progress: {error}"
                ));
            }
        };
        if let Some((current, total)) = parse_progress(&line) {
            report_progress(current, total);
        }
    }
    let status = child
        .wait()
        .map_err(|error| format!("Could not wait for the local renderer: {error}"))?;
    let diagnostics = stderr_reader
        .join()
        .map_err(|_| "The renderer diagnostics worker stopped unexpectedly.".to_string())??;
    if !status.success() {
        return Err(if diagnostics.is_empty() {
            format!("The motion graphics renderer failed with {status}.")
        } else {
            format!("The motion graphics renderer failed:\n{diagnostics}")
        });
    }
    Ok(())
}

fn render_result(
    render_directory: &Path,
    width: u16,
    height: u16,
    fps: u16,
    duration_seconds: f64,
) -> Result<MotionGraphicsRenderResult, String> {
    let output_path = render_directory.join("video.mp4");
    let created_at = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|error| format!("Could not read the render completion time: {error}"))?
        .as_millis() as u64;
    Ok(MotionGraphicsRenderResult {
        output_path: output_path.to_string_lossy().into_owned(),
        output_directory: render_directory.to_string_lossy().into_owned(),
        width,
        height,
        fps,
        duration_seconds,
        codec: "h264".to_string(),
        created_at,
    })
}

fn create_render_directory(output_root: &Path) -> Result<PathBuf, String> {
    let timestamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|error| format!("Could not create a render identifier: {error}"))?
        .as_millis();
    for suffix in 0..100 {
        let name = if suffix == 0 {
            format!("render-{timestamp}")
        } else {
            format!("render-{timestamp}-{suffix}")
        };
        let directory = output_root.join(name);
        match fs::create_dir(&directory) {
            Ok(()) => return Ok(directory),
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(error) => {
                return Err(format!(
                    "Could not create a motion graphics render folder: {error}"
                ));
            }
        }
    }
    Err("Could not allocate a unique motion graphics render folder.".to_string())
}

fn validate_mp4(
    file: &Path,
    width: u16,
    height: u16,
    fps: u16,
    expected_duration: f64,
    expected_frames: u32,
    path: Option<&std::ffi::OsStr>,
) -> Result<(), String> {
    let mut probe = Command::new("ffprobe");
    probe
        .args([
            "-v",
            "error",
            "-select_streams",
            "v:0",
            "-show_entries",
            "stream=codec_name,width,height,avg_frame_rate,duration,nb_frames",
            "-show_entries",
            "format=duration",
            "-of",
            "json",
        ])
        .arg(file);
    if let Some(path) = path {
        probe.env("PATH", path);
    }
    let output = probe
        .output()
        .map_err(|error| format!("Could not start FFprobe to validate the MP4: {error}"))?;
    if !output.status.success() {
        return Err(format!(
            "FFprobe could not validate the rendered MP4: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        ));
    }
    let metadata: serde_json::Value = serde_json::from_slice(&output.stdout)
        .map_err(|error| format!("FFprobe returned invalid MP4 metadata: {error}"))?;
    validate_mp4_metadata(
        &metadata,
        width,
        height,
        fps,
        expected_duration,
        expected_frames,
    )?;

    let mut decoder = Command::new("ffmpeg");
    decoder
        .args(["-v", "error", "-i"])
        .arg(file)
        .args(["-f", "null", "-"]);
    if let Some(path) = path {
        decoder.env("PATH", path);
    }
    let decoded = decoder
        .output()
        .map_err(|error| format!("Could not start FFmpeg for a full decode check: {error}"))?;
    if !decoded.status.success() {
        return Err(format!(
            "The rendered MP4 failed a full FFmpeg decode: {}",
            String::from_utf8_lossy(&decoded.stderr).trim()
        ));
    }
    Ok(())
}

fn validate_mp4_metadata(
    metadata: &serde_json::Value,
    width: u16,
    height: u16,
    fps: u16,
    expected_duration: f64,
    expected_frames: u32,
) -> Result<(), String> {
    let stream = metadata
        .get("streams")
        .and_then(serde_json::Value::as_array)
        .and_then(|streams| streams.first())
        .ok_or_else(|| "FFprobe found no video stream in the rendered MP4.".to_string())?;
    if stream.get("codec_name").and_then(serde_json::Value::as_str) != Some("h264")
        || stream.get("width").and_then(serde_json::Value::as_u64) != Some(u64::from(width))
        || stream.get("height").and_then(serde_json::Value::as_u64) != Some(u64::from(height))
        || parse_frame_rate(stream.get("avg_frame_rate")) != Some(f64::from(fps))
    {
        return Err(
            "The rendered MP4 does not match the requested H.264 dimensions and frame rate."
                .to_string(),
        );
    }
    if stream
        .get("nb_frames")
        .and_then(serde_json::Value::as_str)
        .and_then(|frames| frames.parse::<u32>().ok())
        .is_some_and(|frames| frames != expected_frames)
    {
        return Err(format!(
            "Rendered MP4 frame count did not match the requested {expected_frames} frames."
        ));
    }
    let duration = stream
        .get("duration")
        .and_then(parse_number)
        .or_else(|| metadata.pointer("/format/duration").and_then(parse_number))
        .ok_or_else(|| "FFprobe could not determine the rendered MP4 duration.".to_string())?;
    if (duration - expected_duration).abs() > 0.05 {
        return Err(format!(
            "Rendered MP4 duration was {duration:.3}s; expected {:.3}s.",
            expected_duration
        ));
    }
    Ok(())
}

fn parse_progress(line: &str) -> Option<(u32, u32)> {
    let (current, total) = line.strip_prefix("frame ")?.split_once('/')?;
    let current = current.parse().ok()?;
    let total = total.parse().ok()?;
    (total > 0 && current <= total).then_some((current, total))
}

fn parse_opuscar_progress(line: &str) -> Option<(u32, u32)> {
    if !line.starts_with('w') {
        return None;
    }
    let (current, total) = line.split_whitespace().nth(1)?.split_once('/')?;
    let current = current.parse().ok()?;
    let total = total.parse().ok()?;
    (total > 0 && current <= total).then_some((current, total))
}

fn parse_frame_rate(value: Option<&serde_json::Value>) -> Option<f64> {
    let value = value?.as_str()?;
    let (numerator, denominator) = value.split_once('/')?;
    let numerator: f64 = numerator.parse().ok()?;
    let denominator: f64 = denominator.parse().ok()?;
    (denominator != 0.0).then_some(numerator / denominator)
}

fn parse_number(value: &serde_json::Value) -> Option<f64> {
    value
        .as_str()
        .and_then(|text| text.parse().ok())
        .or_else(|| value.as_f64())
}

fn validate_text(value: &str, name: &str, max_chars: usize) -> Result<(), String> {
    if value.trim().is_empty() || value.chars().count() > max_chars {
        return Err(format!("The {name} must contain 1–{max_chars} characters."));
    }
    Ok(())
}

fn validate_position(x: f64, y: f64, name: &str) -> Result<(), String> {
    if !x.is_finite()
        || !y.is_finite()
        || !(0.0..=720.0).contains(&x)
        || !(0.0..=1280.0).contains(&y)
    {
        return Err(format!(
            "The {name} position must be within the 720×1280 canvas."
        ));
    }
    Ok(())
}

fn is_hex_color(value: &str) -> bool {
    let bytes = value.as_bytes();
    bytes.len() == 7 && bytes[0] == b'#' && bytes[1..].iter().all(u8::is_ascii_hexdigit)
}

#[cfg(test)]
mod tests {
    use super::{
        MotionGraphicsScene, OPUSCAR_INDEX_HTML, demo_scene, parse_frame_rate,
        parse_opuscar_progress, parse_progress, validate_mp4_metadata, validate_scene,
    };
    use serde_json::json;

    #[test]
    fn bundled_showcase_scene_is_valid_and_uses_demo_values() {
        let scene = demo_scene().expect("load bundled scene");
        validate_scene(&scene).expect("validate bundled scene");
        assert_eq!(scene.canvas.width, 720);
        assert_eq!(scene.canvas.height, 1280);
        assert_eq!(scene.canvas.fps, 24);
        assert_eq!(scene.duration_seconds, 15.0);
        assert!(scene.text.disclaimer.contains("DEMO"));
        assert_eq!(scene.callouts.len(), 2);
        assert_eq!(scene.features.len(), 3);
    }

    #[test]
    fn scene_round_trips_as_editable_camel_case_json() {
        let scene = demo_scene().expect("load bundled scene");
        let serialized = serde_json::to_value(&scene).expect("serialize scene");
        assert_eq!(serialized["durationSeconds"], 15.0);
        assert_eq!(serialized["callouts"][0]["startSeconds"], 3.0);
        let parsed: MotionGraphicsScene =
            serde_json::from_value(serialized).expect("deserialize scene");
        assert_eq!(parsed, scene);
    }

    #[test]
    fn rejects_invalid_scene_shape_timing_and_colors() {
        let original = demo_scene().expect("load bundled scene");
        let mut invalid = original.clone();
        invalid.callouts.pop();
        assert!(
            validate_scene(&invalid)
                .unwrap_err()
                .contains("exactly two")
        );

        let mut invalid = original.clone();
        invalid.timings.features_end_seconds = invalid.duration_seconds;
        assert!(validate_scene(&invalid).unwrap_err().contains("ordered"));

        let mut invalid = original;
        invalid.palette.accent = "orange".to_string();
        assert!(validate_scene(&invalid).unwrap_err().contains("#RRGGBB"));
    }

    #[test]
    fn accepts_only_valid_progress_and_frame_rates() {
        assert_eq!(parse_progress("frame 360/360"), Some((360, 360)));
        assert_eq!(parse_progress("frame 361/360"), None);
        assert_eq!(parse_progress("done"), None);
        assert_eq!(parse_frame_rate(Some(&json!("24/1"))), Some(24.0));
        assert_eq!(parse_frame_rate(Some(&json!("0/0"))), None);
    }

    #[test]
    fn parses_opuscar_progress_and_uses_its_documented_page_contract() {
        assert_eq!(parse_opuscar_progress("w0 60/360 5s"), Some((60, 360)));
        assert_eq!(parse_opuscar_progress("w0 361/360 5s"), None);
        assert_eq!(parse_opuscar_progress("done video.mp4 360 frames 14s"), None);
        assert!(OPUSCAR_INDEX_HTML.contains("window.READY = true"));
        assert!(OPUSCAR_INDEX_HTML.contains("window.DUR = scene.durationSeconds"));
        assert!(OPUSCAR_INDEX_HTML.contains("window.render = (time)"));
    }

    #[test]
    fn validates_production_mp4_metadata_and_expected_frame_count() {
        let metadata = json!({
            "streams": [{
                "codec_name": "h264",
                "width": 720,
                "height": 1280,
                "avg_frame_rate": "24/1",
                "duration": "15.000",
                "nb_frames": "360"
            }]
        });
        assert!(validate_mp4_metadata(&metadata, 720, 1280, 24, 15.0, 360).is_ok());

        let mut wrong_frame_count = metadata.clone();
        wrong_frame_count["streams"][0]["nb_frames"] = json!("359");
        assert!(
            validate_mp4_metadata(&wrong_frame_count, 720, 1280, 24, 15.0, 360)
                .unwrap_err()
                .contains("360 frames")
        );

        let mut wrong_dimensions = metadata;
        wrong_dimensions["streams"][0]["width"] = json!(1920);
        assert!(
            validate_mp4_metadata(&wrong_dimensions, 720, 1280, 24, 15.0, 360)
                .unwrap_err()
                .contains("dimensions")
        );
    }
}
