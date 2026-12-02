import { invoke } from '@tauri-apps/api/core'
import type { ProductionSpecification } from './productionSpecification'

export type CameraDirection = 'static' | 'slow-push' | 'pan-left' | 'pan-right'
export type CompositionMode = 'centered-fit' | 'centered-crop' | 'off-center' | 'split-screen'
export type CapabilityStatus = 'supported' | 'preserved-only' | 'unsupported'

export interface CreativeAssetSlot {
  id: string
  role: string
  assetId: string
}

export interface RenderCapability {
  instruction: string
  status: CapabilityStatus
  reason: string
}

export interface CreativeTreatmentScene {
  id: string
  order: number
  title: string
  intent: string
  visualAction: string
  startFrame: number
  endFrame: number
  durationFrames: number
  durationSeconds: number
  cameraDirection: CameraDirection
  composition: CompositionMode
  transition: string
  onScreenCopy: string
  narrationText: string
  assetSlots: CreativeAssetSlot[]
  capabilities: RenderCapability[]
}

export interface CreativeTreatment {
  schemaVersion: number
  projectId: number
  sourceSpecificationUpdatedAtUnixMs: number
  updatedAtUnixMs: number
  status: 'draft' | 'approved'
  approvedSpecificationUpdatedAtUnixMs: number | null
  acknowledgeNonRenderedInstructions: boolean
  concept: string
  artisticDirection: string
  projectObjectives: string[]
  targetAudience: string
  fps: number
  scenes: CreativeTreatmentScene[]
}

export interface TreatmentApprovalResult {
  treatment: CreativeTreatment
  specification: ProductionSpecification
}

export function createCreativeTreatment(projectId: number) {
  return invoke<CreativeTreatment>('create_creative_treatment', { projectId })
}

export function getCreativeTreatment(projectId: number) {
  return invoke<CreativeTreatment | null>('get_creative_treatment', { projectId })
}

export function saveCreativeTreatment(projectId: number, treatment: CreativeTreatment) {
  return invoke<CreativeTreatment>('save_creative_treatment', { projectId, treatment })
}

export function approveCreativeTreatment(projectId: number) {
  return invoke<TreatmentApprovalResult>('approve_creative_treatment', { projectId })
}

export function makeCreativeTreatmentScene(
  fps: number,
  assetId: string,
  id: string,
): CreativeTreatmentScene {
  const durationFrames = fps
  return {
    id,
    order: 0,
    title: 'New scene',
    intent: '',
    visualAction: '',
    startFrame: 0,
    endFrame: durationFrames,
    durationFrames,
    durationSeconds: 1,
    cameraDirection: 'static',
    composition: 'centered-fit',
    transition: 'cut',
    onScreenCopy: '',
    narrationText: '',
    assetSlots: [{ id: 'primary', role: 'primary', assetId }],
    capabilities: [],
  }
}

export function reflowCreativeTreatmentScenes(
  scenes: CreativeTreatmentScene[],
  fps: number,
): CreativeTreatmentScene[] {
  let cursor = 0
  const ordered = scenes.map((scene, index) => {
    const durationFrames = Math.max(1, Math.round(scene.durationFrames))
    const startFrame = cursor
    const endFrame = startFrame + durationFrames
    cursor = endFrame
    return {
      ...scene,
      order: index,
      startFrame,
      endFrame,
      durationFrames,
      durationSeconds: durationFrames / fps,
    }
  })
  const sharedCamera = ordered.every((scene) => (
    scene.cameraDirection === ordered[0]?.cameraDirection
  ))
  return ordered.map((scene, index) => ({
    ...scene,
    capabilities: getCreativeTreatmentCapabilities(
      scene,
      index,
      ordered.length,
      sharedCamera,
    ),
  }))
}

export function getCreativeTreatmentCapabilities(
  scene: CreativeTreatmentScene,
  index: number,
  sceneCount: number,
  sharedCamera: boolean,
): RenderCapability[] {
  const transitionSupported = ['cut', 'fade', 'slide-left', 'slide-right'].includes(scene.transition)
    || (scene.transition === 'fade-out' && index === sceneCount - 1)
  const capabilities: RenderCapability[] = [
    {
      instruction: 'scene-intent',
      status: 'preserved-only',
      reason: 'Intent is retained for review; Phase 6F does not render narrative intent.',
    },
    {
      instruction: 'visual-action',
      status: 'preserved-only',
      reason: 'Visual action notes are retained for review and are not animated by the current renderer.',
    },
    {
      instruction: 'camera-direction',
      status: sharedCamera ? 'supported' : 'preserved-only',
      reason: sharedCamera
        ? 'The same camera behavior can be applied as the renderer’s global camera setting.'
        : 'Phase 6F has one global camera behavior; mixed per-scene directions remain notes.',
    },
    {
      instruction: 'composition',
      status: scene.composition === 'centered-fit' ? 'supported' : 'unsupported',
      reason: scene.composition === 'centered-fit'
        ? 'Centered contain is the current renderer’s image placement.'
        : 'The current renderer supports centered contain only.',
    },
    {
      instruction: 'transition',
      status: transitionSupported ? 'supported' : 'unsupported',
      reason: transitionSupported
        ? 'The requested transition is supported by Phase 6F.'
        : 'Dissolve and non-final fade-out are not supported by the current scene renderer.',
    },
    {
      instruction: 'on-screen-copy',
      status: 'supported',
      reason: 'On-screen copy maps to the rendered scene description.',
    },
  ]
  if (scene.narrationText.trim()) {
    capabilities.push({
      instruction: 'narration',
      status: 'preserved-only',
      reason: 'Narration text is retained in the specification; Phase 6F creates video-only output.',
    })
  }
  if (scene.assetSlots.length > 1) {
    capabilities.push({
      instruction: 'additional-assets',
      status: 'preserved-only',
      reason: 'Phase 6F uses one primary image per scene; additional asset slots are not composited.',
    })
  }
  return capabilities
}

export function treatmentHasNonRenderedInstructions(treatment: CreativeTreatment) {
  return treatment.scenes.some((scene) => scene.capabilities.some(
    (capability) => capability.status !== 'supported',
  ))
}
