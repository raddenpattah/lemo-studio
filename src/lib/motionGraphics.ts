import { invoke } from '@tauri-apps/api/core'
import type { CinematicRenderSettings } from './cinematicRenderer'

export interface MotionGraphicsScene {
  template: string
  canvas: { width: number; height: number; fps: number }
  durationSeconds: number
  timings: {
    openingEndSeconds: number
    calloutsEndSeconds: number
    featuresEndSeconds: number
  }
  text: {
    kicker: string
    headline: string
    productName: string
    disclaimer: string
    featureHeading: string
    closingLine: string
    callToAction: string
  }
  palette: {
    background: string
    panel: string
    text: string
    muted: string
    accent: string
    secondaryAccent: string
  }
  layout: {
    headerX: number
    headerY: number
    headlineX: number
    headlineY: number
    disclaimerX: number
    disclaimerY: number
    featureHeadingX: number
    featureHeadingY: number
    closingLineX: number
    closingLineY: number
    callToActionX: number
    callToActionY: number
  }
  product: {
    imageAsset: string
    x: number
    y: number
    width: number
    height: number
    zoomFrom: number
    zoomTo: number
  }
  callouts: {
    label: string
    startSeconds: number
    fromX: number
    fromY: number
    toX: number
    toY: number
    labelX: number
    labelY: number
    labelAnchor: 'start' | 'end'
  }[]
  features: { label: string; startSeconds: number; x: number; y: number }[]
}

export interface MotionGraphicsRenderResult {
  outputPath: string
  outputDirectory: string
  width: number
  height: number
  fps: number
  durationSeconds: number
  codec: string
  createdAt: number
}

export interface ProductionSpecificationRenderRecord {
  projectId: number
  specificationUpdatedAtUnixMs: number
  result: MotionGraphicsRenderResult
}

export interface MotionGraphicsRenderProgress {
  phase: 'preparing' | 'rendering' | 'complete' | 'failed'
  currentFrame: number
  totalFrames: number
  message: string
}

export type ProductionRenderEngine = 'opuscar' | 'phase6f-fallback'

export type MotionGraphicsAspectRatio = '9:16' | '16:9' | '1:1'
export type AnimationComplexity = 'low' | 'medium' | 'high'

export interface CompositionAnalysisRequest {
  sourceWidth: number
  sourceHeight: number
  targetAspectRatio: MotionGraphicsAspectRatio
  sampleWidth: number
  sampleHeight: number
  rgbaSamples: number[]
  calloutCount: number
}

export interface NormalizedPoint {
  x: number
  y: number
}

export interface NormalizedRect extends NormalizedPoint {
  width: number
  height: number
}

export interface SmartCalloutPlacement {
  id: string
  anchor: NormalizedPoint
  lineEnd: NormalizedPoint
  path: NormalizedPoint[]
  label: NormalizedRect
}

export interface LayoutScores {
  objectClearance: number
  textReadability: number
  calloutDistance: number
  balance: number
  safeMargins: number
}

export interface LayoutCandidate {
  id: string
  name: string
  textPosition: NormalizedRect
  callouts: SmartCalloutPlacement[]
  scores: LayoutScores
  score: number
}

export interface CompositionAnalysisResult {
  sourceWidth: number
  sourceHeight: number
  sourceAspectRatio: number
  targetAspectRatio: MotionGraphicsAspectRatio
  analysisMethod: string
  confidence: number
  estimatedObject: NormalizedRect
  safeMargins: { left: number; right: number; top: number; bottom: number }
  warnings: string[]
  candidates: LayoutCandidate[]
}

export interface TimelinePhoto {
  id: string
  order: number
  visualElementCount: number
  complexity: AnimationComplexity
}

export interface SmartTimelineRequest {
  durationSeconds: number
  fps: number
  photos: TimelinePhoto[]
  manualSceneFrames: Array<number | null>
}

export interface TimelineElement {
  id: string
  kind: 'text' | 'callout'
  startFrame: number
  endFrame: number
}

export interface TimelineScene {
  photoId: string
  order: number
  startFrame: number
  endFrame: number
  durationFrames: number
  durationSeconds: number
  animationInFrames: number
  holdFrames: number
  animationOutFrames: number
  transitionFrames: number
  elements: TimelineElement[]
}

export interface SmartTimeline {
  fps: number
  totalFrames: number
  durationSeconds: number
  scenes: TimelineScene[]
}

export function getMotionGraphicsDemoScene() {
  return invoke<MotionGraphicsScene>('get_motion_graphics_demo_scene')
}

export function analyzeComposition(request: CompositionAnalysisRequest) {
  return invoke<CompositionAnalysisResult>('analyze_smart_composition', { request })
}

export function buildSmartTimeline(request: SmartTimelineRequest) {
  return invoke<SmartTimeline>('build_smart_timeline', { request })
}

export function renderMotionGraphicsVideo(
  scene: MotionGraphicsScene,
  settings: CinematicRenderSettings,
) {
  return invoke<MotionGraphicsRenderResult>('render_motion_graphics_video', {
    scene,
    enginePath: settings.enginePath,
    ffmpegDirectory: settings.ffmpegDirectory,
  })
}

export function renderProductionSpecificationVideo(
  projectId: number,
  expectedUpdatedAtUnixMs: number,
  renderer: ProductionRenderEngine,
  settings: CinematicRenderSettings,
) {
  return invoke<MotionGraphicsRenderResult>('render_production_specification_video', {
    projectId,
    expectedUpdatedAtUnixMs,
    renderer,
    enginePath: settings.enginePath,
    ffmpegDirectory: settings.ffmpegDirectory,
  })
}

export function getLatestProductionRender(projectId: number) {
  return invoke<ProductionSpecificationRenderRecord | null>('get_latest_production_render', {
    projectId,
  })
}
