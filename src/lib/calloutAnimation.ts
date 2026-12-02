import type { ProductionCallout, VisualDirection } from './productionSpecification'

const EXIT_DURATION_SECONDS = 0.4

export interface CalloutAnimationState {
  progress: number
  focusOpacity: number
  pulseProgress: number
  pulseOpacity: number
  lineProgress: number
  labelProgress: number
  holdProgress: number
  exitProgress: number
  opacity: number
}

export interface CalloutPresetStyle {
  dashArray: string | null
  glow: boolean
  pulse: boolean
}

function clamp(value: number) {
  return Math.min(1, Math.max(0, value))
}

function segmentProgress(progress: number, start: number, end: number) {
  return clamp((progress - start) / (end - start))
}

export function getCalloutAnimationState(
  callout: ProductionCallout,
  frame: number,
  sceneStartFrame: number,
  sceneEndFrame: number,
  fps: number,
): CalloutAnimationState {
  const entranceStartFrame = callout.animation.startFrame
  const entranceEndFrame = callout.animation.endFrame
  const validTiming = [
    frame,
    sceneStartFrame,
    sceneEndFrame,
    entranceStartFrame,
    entranceEndFrame,
    fps,
  ].every(Number.isFinite)
    && sceneEndFrame > sceneStartFrame
    && entranceStartFrame >= sceneStartFrame
    && entranceStartFrame < entranceEndFrame
    && entranceEndFrame <= sceneEndFrame
    && fps > 0

  if (!validTiming) {
    return {
      progress: 0,
      focusOpacity: 0,
      pulseProgress: 0,
      pulseOpacity: 0,
      lineProgress: 0,
      labelProgress: 0,
      holdProgress: 0,
      exitProgress: 0,
      opacity: 0,
    }
  }

  const entranceDurationFrames = entranceEndFrame - entranceStartFrame
  const exitDurationFrames = Math.min(
    Math.max(1, Math.round(fps * EXIT_DURATION_SECONDS)),
    Math.max(0, sceneEndFrame - entranceEndFrame),
  )
  const exitStartFrame = sceneEndFrame - exitDurationFrames
  const holdDurationFrames = Math.max(0, exitStartFrame - entranceEndFrame)
  const inScene = frame >= sceneStartFrame && frame < sceneEndFrame
  const progress = clamp(
    (frame - entranceStartFrame) / entranceDurationFrames,
  )
  const pulseProgress = segmentProgress(progress, 0.1, 0.2)
  const exitProgress = exitDurationFrames > 0
    ? segmentProgress(frame, exitStartFrame, sceneEndFrame)
    : Number(frame >= sceneEndFrame)
  const opacity = inScene && frame >= entranceStartFrame ? 1 - exitProgress : 0
  const labelProgress = segmentProgress(progress, 0.75, 1)

  const holdProgress = holdDurationFrames > 0
    ? clamp((frame - entranceEndFrame) / holdDurationFrames)
    : Number(frame >= entranceEndFrame)

  return {
    progress,
    focusOpacity: (progress === 0
      ? 0
      : progress < 0.1
        ? segmentProgress(progress, 0, 0.1)
        : 1),
    pulseProgress,
    pulseOpacity: progress >= 0.1 && progress < 0.2 ? 1 - pulseProgress : 0,
    lineProgress: segmentProgress(progress, 0.2, 0.75),
    labelProgress,
    holdProgress,
    exitProgress,
    opacity,
  }
}

export function getCalloutPresetStyle(
  preset: VisualDirection['animationPreset'],
): CalloutPresetStyle {
  switch (preset) {
    case 'scanner-pulse':
      return { dashArray: '0.035 0.02', glow: true, pulse: true }
    case 'energy-draw':
      return { dashArray: '0.12 0.025', glow: true, pulse: false }
    case 'data-panel':
      return { dashArray: '0.08 0.03', glow: false, pulse: false }
    case 'precision-line':
    default:
      return { dashArray: null, glow: false, pulse: false }
  }
}
