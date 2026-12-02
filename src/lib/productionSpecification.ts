import { invoke } from '@tauri-apps/api/core'
import type {
  CompositionAnalysisResult,
  MotionGraphicsAspectRatio,
  NormalizedPoint,
  NormalizedRect,
  SmartCalloutPlacement,
  SmartTimeline,
} from './motionGraphics'

export interface ProductInformation {
  name: string
  category: string
  description: string
  verifiedSpecifications: VerifiedSpecification[]
}

export interface VerifiedSpecification {
  name: string
  value: string
  source: string
}

export interface VideoFormat {
  aspectRatio: MotionGraphicsAspectRatio
  width: number
  height: number
  fps: number
  totalDurationSeconds: number
  totalFrames: number
}

export interface VisualDirection {
  style: string
  palette: string[]
  typography: string
  mood: string
  paletteDetails: {
    primary: string
    secondary: string
    accent: string
  }
  cameraBehavior: 'static' | 'slow-push' | 'pan-left' | 'pan-right'
  transitionStyle: 'cut' | 'fade' | 'slide-left' | 'slide-right'
  animationPreset: 'precision-line' | 'scanner-pulse' | 'energy-draw' | 'data-panel'
  typographyDetails: {
    fontFamily: string
    weight: 'regular' | 'medium' | 'semibold' | 'bold'
    casing: 'sentence' | 'title' | 'uppercase'
  }
  lightingMood: 'neutral-studio' | 'cool-industrial' | 'warm-editorial' | 'dramatic'
  contrast: 'low' | 'medium' | 'high'
}

export interface ProductImageReference {
  id: string
  fileName: string
  contentType: string
  width: number
  height: number
}

export interface CompositionSelection {
  imageId: string
  analysis: CompositionAnalysisResult
  selectedCandidateId: string
  selectedTextPosition: NormalizedRect
}

export interface ProductionCallout extends SmartCalloutPlacement {
  imageId: string
  text: string
  animation: {
    style: string
    startFrame: number
    endFrame: number
  }
}

export interface ImageComposition extends CompositionSelection {
  callouts: ProductionCallout[]
}

export interface StoryboardScene {
  id: string
  order: number
  phase: string
  imageId: string
  title: string
  description: string
  descriptionOrigin: 'generated-suggestion' | 'user-edited'
  transition: string
  startFrame: number
  endFrame: number
  durationFrames: number
  durationSeconds: number
}

export interface ProductionSpecification {
  schemaVersion: number
  id: string
  project: { projectId: number; projectName: string }
  metadata: {
    createdAtUnixMs: number
    updatedAtUnixMs: number
    generationSource: string
    providerId: string | null
    fallbackReason: string | null
  }
  product: ProductInformation
  userPrompt: string
  productionObjectives: string[]
  targetAudience: string
  videoFormat: VideoFormat
  visualDirection: VisualDirection
  productImages: ProductImageReference[]
  compositions: ImageComposition[]
  storyboard: StoryboardScene[]
  timeline: SmartTimeline
  manualSceneFrames: Array<number | null>
  audio: {
    narrationInstruction: string
    language: string
    musicMood: string
  }
  renderSettings: {
    container: string
    videoCodec: string
    audioCodec: string
  }
  qualityControl: string[]
  generatedSuggestions: string[]
}

export interface GenerateSpecificationRequest {
  projectId: number
  projectName: string
  product: ProductInformation
  userPrompt: string
  productionObjectives: string[]
  targetAudience: string
  videoFormat: VideoFormat
  visualDirection: VisualDirection | null
  productImages: ProductImageReference[]
  compositions: CompositionSelection[]
  audio: ProductionSpecification['audio']
}

export type SpecificationImageDraft = {
  reference: ProductImageReference
  composition: CompositionSelection
}

export interface ProductionSpecificationImageUpload {
  imageId: string
  contentType: string
  base64Data: string
}

export function generateLocalProductionSpecification(request: GenerateSpecificationRequest) {
  return invoke<ProductionSpecification>('generate_local_production_specification', { request })
}

export function resequenceProductionSpecification(
  specification: ProductionSpecification,
  manualSceneFrames: Array<number | null>,
) {
  return invoke<ProductionSpecification>('resequence_production_specification', {
    specification,
    manualSceneFrames,
  })
}

export function validateProductionSpecification(specification: ProductionSpecification) {
  return invoke<void>('validate_production_specification', { specification })
}

export function saveProductionSpecification(
  projectId: number,
  specification: ProductionSpecification,
  uploads: ProductionSpecificationImageUpload[],
) {
  return invoke<ProductionSpecification>('save_production_specification', {
    projectId,
    specification,
    uploads,
  })
}

export function readProductionSpecificationImage(projectId: number, imageId: string) {
  return invoke<string | null>('read_production_specification_image', {
    projectId,
    imageId,
  })
}

export function getProductionSpecification(projectId: number) {
  return invoke<ProductionSpecification | null>('get_production_specification', { projectId })
}

export function normalizeCalloutGeometry(
  anchor: NormalizedPoint,
  label: NormalizedRect,
) {
  const centerX = label.x + label.width / 2
  const lineEnd = {
    x: anchor.x <= centerX ? label.x : label.x + label.width,
    y: label.y + label.height / 2,
  }
  return {
    lineEnd,
    path: [anchor, { x: lineEnd.x, y: anchor.y }, lineEnd],
  }
}
