import type { ProductionSpecification, VisualDirection } from './productionSpecification'

export interface SceneTransitionState {
  opacity: number
  translateX: number
}

export function getProductionPreviewFrameCount(specification: ProductionSpecification) {
  const { fps, totalDurationSeconds, totalFrames } = specification.videoFormat
  const expectedFrames = totalDurationSeconds * fps
  if (
    !Number.isInteger(fps)
    || fps <= 0
    || !Number.isFinite(totalDurationSeconds)
    || totalDurationSeconds <= 0
    || !Number.isInteger(expectedFrames)
    || totalFrames !== expectedFrames
    || specification.timeline.fps !== fps
    || specification.timeline.totalFrames !== expectedFrames
    || Math.abs(specification.timeline.durationSeconds - totalDurationSeconds) > 0.000001
  ) {
    throw new Error('The saved frame rate, duration, and timeline frame count do not agree.')
  }

  const timelineScenes = specification.timeline.scenes
  const storyboard = specification.storyboard
  if (storyboard.length === 0 || storyboard.length !== timelineScenes.length) {
    throw new Error('The saved storyboard does not cover the production timeline.')
  }

  let nextStartFrame = 0
  for (const [index, scene] of storyboard.entries()) {
    const timing = timelineScenes[index]
    if (
      scene.startFrame !== nextStartFrame
      || scene.endFrame <= scene.startFrame
      || scene.endFrame > expectedFrames
      || scene.endFrame - scene.startFrame !== scene.durationFrames
      || timing.startFrame !== scene.startFrame
      || timing.endFrame !== scene.endFrame
      || timing.durationFrames !== scene.durationFrames
      || timing.order !== index
    ) {
      throw new Error(`Storyboard scene ${index + 1} has a gap, overlap, or invalid frame range.`)
    }
    nextStartFrame = scene.endFrame
  }
  if (nextStartFrame !== expectedFrames) {
    throw new Error('The storyboard ends before the requested production duration.')
  }

  for (const composition of specification.compositions) {
    const scene = storyboard.find((item) => item.id === `scene-detail-${composition.imageId}`)
    if (!scene || composition.callouts.some((callout) => (
      callout.animation.startFrame < scene.startFrame
      || callout.animation.endFrame > scene.endFrame
      || callout.animation.startFrame >= callout.animation.endFrame
    ))) {
      throw new Error(`Callout timing for ${composition.imageId} is outside its detail scene.`)
    }
  }
  return expectedFrames
}

export function getSceneTransitionState(
  frame: number,
  sceneStartFrame: number,
  transitionFrames: number,
  style: VisualDirection['transitionStyle'],
  width: number,
): SceneTransitionState {
  if (style === 'cut' || transitionFrames <= 0 || frame < sceneStartFrame) {
    return { opacity: 1, translateX: 0 }
  }
  const progress = Math.min(1, Math.max(0, (frame - sceneStartFrame + 1) / transitionFrames))
  const easedProgress = progress * progress * (3 - 2 * progress)
  return {
    opacity: style === 'fade' ? easedProgress : 1,
    translateX: style === 'slide-left'
      ? width * 0.035 * (1 - easedProgress)
      : style === 'slide-right'
        ? -width * 0.035 * (1 - easedProgress)
        : 0,
  }
}
