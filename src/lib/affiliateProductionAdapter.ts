import type { AffiliateWorkflow } from '../types/affiliate'
import type { Project } from '../types/project'
import type { SmartTimeline, SmartTimelineRequest } from './motionGraphics'
import type {
  GenerateSpecificationRequest,
  ProductionSpecification,
  SpecificationImageDraft,
  VideoFormat,
} from './productionSpecification'

const affiliateFps = 24
const affiliateWidth = 720
const affiliateHeight = 1280

function productInformation(workflow: AffiliateWorkflow): GenerateSpecificationRequest['product'] {
  const { product } = workflow
  const verifiedSpecifications = product.features
    .split(/\r?\n/)
    .map((value) => value.trim())
    .filter(Boolean)
    .map((value, index) => ({
      name: `Feature ${index + 1}`,
      value,
      source: 'Affiliate product brief (user-supplied)',
    }))

  if (product.price.trim()) {
    verifiedSpecifications.push({
      name: 'Listed price',
      value: product.price.trim(),
      source: 'Affiliate product brief (user-supplied)',
    })
  }

  return {
    name: product.productName,
    category: product.category.trim() || 'Not specified in Affiliate project',
    description: product.description,
    verifiedSpecifications,
  }
}

function videoFormat(duration: number): VideoFormat {
  return {
    aspectRatio: '9:16',
    width: affiliateWidth,
    height: affiliateHeight,
    fps: affiliateFps,
    totalDurationSeconds: duration,
    totalFrames: duration * affiliateFps,
  }
}

function audioDirection(workflow: AffiliateWorkflow): GenerateSpecificationRequest['audio'] {
  const narrationLines = workflow.scenes
    .map((scene, index) => scene.narration.trim()
      ? `Scene ${index + 1} — ${scene.title}: ${scene.narration}`
      : '')
    .filter(Boolean)

  return {
    narrationInstruction: narrationLines.length
      ? `Existing Affiliate narration text, preserved for review only; this render path does not generate or embed narration audio.\n${narrationLines.join('\n')}`
      : 'No narration text was provided in the Affiliate storyboard; this render path does not generate narration audio.',
    language: 'Use the language of the saved Affiliate storyboard.',
    musicMood: 'No music is added by the Production Specification render path.',
  }
}

function validateSceneFrames(workflow: AffiliateWorkflow): number[] {
  if (workflow.scenes.length === 0) {
    throw new Error('Add at least one storyboard scene before creating a Production Specification.')
  }
  if (workflow.scenes.length > 20) {
    throw new Error('The Production Specification supports at most 20 Affiliate scenes.')
  }

  const sceneIds = new Set<string>()
  const photoIds = new Set(workflow.photos.map((photo) => photo.id))
  const frames = workflow.scenes.map((scene) => {
    if (!scene.id.trim() || sceneIds.has(scene.id) || scene.id.length > 80) {
      throw new Error('Each Affiliate scene needs a unique ID of at most 80 characters.')
    }
    sceneIds.add(scene.id)
    if (!Number.isFinite(scene.duration) || scene.duration <= 0) {
      throw new Error(`Scene “${scene.title}” must have a positive duration.`)
    }
    const sceneFrames = scene.duration * affiliateFps
    if (!Number.isInteger(sceneFrames)) {
      throw new Error(`Scene “${scene.title}” duration must align to a whole frame at 24 FPS.`)
    }
    if (!scene.imageId || !photoIds.has(scene.imageId)) {
      throw new Error(`Select an available product photo for scene “${scene.title}”.`)
    }
    if (!scene.title.trim()) {
      throw new Error('Every Affiliate storyboard scene needs a title.')
    }
    return sceneFrames
  })

  const sceneDuration = workflow.scenes.reduce((total, scene) => total + scene.duration, 0)
  if (Math.abs(sceneDuration - workflow.product.duration) > 0.000001) {
    throw new Error(
      `Storyboard scenes total ${sceneDuration} seconds, but the Affiliate brief requests ${workflow.product.duration} seconds. Adjust the saved scene durations before continuing.`,
    )
  }
  return frames
}

export function extractAffiliatePhotoBase64(
  photo: AffiliateWorkflow['photos'][number],
  dataUrl: string,
): string {
  const prefix = `data:${photo.contentType};base64,`
  if (!dataUrl.startsWith(prefix)) {
    throw new Error(`Saved product photo “${photo.fileName}” has an unexpected data format.`)
  }
  const base64Data = dataUrl.slice(prefix.length)
  if (!base64Data || !/^[A-Za-z0-9+/=\r\n]+$/.test(base64Data)) {
    throw new Error(`Saved product photo “${photo.fileName}” contains invalid image data.`)
  }
  return base64Data
}

export function createAffiliateTimelineRequest(
  workflow: AffiliateWorkflow,
): SmartTimelineRequest {
  const sceneFrames = validateSceneFrames(workflow)
  return {
    durationSeconds: workflow.product.duration,
    fps: affiliateFps,
    photos: workflow.scenes.map((scene, index) => ({
      id: scene.id,
      order: index,
      visualElementCount: 1,
      complexity: 'low',
    })),
    manualSceneFrames: sceneFrames,
  }
}

export function createAffiliateSpecificationRequest(
  project: Pick<Project, 'id' | 'name'>,
  workflow: AffiliateWorkflow,
  imageDrafts: SpecificationImageDraft[],
): GenerateSpecificationRequest {
  validateSceneFrames(workflow)
  if (!Number.isSafeInteger(project.id) || project.id <= 0 || !project.name.trim()) {
    throw new Error('An existing Affiliate project is required.')
  }
  if (workflow.photos.length === 0) {
    throw new Error('Add a saved product photo before creating a Production Specification.')
  }
  if (imageDrafts.length !== workflow.photos.length) {
    throw new Error('Every saved Affiliate photo must be available for the Production Specification.')
  }

  const photoById = new Map(workflow.photos.map((photo) => [photo.id, photo]))
  const draftIds = new Set<string>()
  for (const draft of imageDrafts) {
    const photo = photoById.get(draft.reference.id)
    if (!photo || draftIds.has(draft.reference.id)) {
      throw new Error('The Production Specification image references do not match the Affiliate project.')
    }
    if (
      draft.reference.fileName !== photo.fileName
      || draft.reference.contentType !== photo.contentType
      || draft.composition.imageId !== photo.id
      || draft.reference.width <= 0
      || draft.reference.height <= 0
    ) {
      throw new Error(`Image reference for “${photo.fileName}” does not match the saved Affiliate asset.`)
    }
    draftIds.add(draft.reference.id)
  }

  if (workflow.photos.some((photo) => !draftIds.has(photo.id))) {
    throw new Error('A saved Affiliate photo is missing its Production Specification analysis.')
  }

  const callToAction = workflow.product.callToAction.trim()
  const productionObjectives = [
    'Preserve the saved Affiliate storyboard order, image references, and on-screen copy.',
    ...(callToAction ? [`Preserve the user-provided call to action: ${callToAction}`] : []),
  ]

  return {
    projectId: project.id,
    projectName: project.name,
    product: productInformation(workflow),
    userPrompt: 'Import the saved Affiliate Workflow without adding product facts or claims.',
    productionObjectives,
    targetAudience: workflow.product.targetAudience.trim() || 'Not specified in Affiliate project',
    videoFormat: videoFormat(workflow.product.duration),
    visualDirection: null,
    productImages: imageDrafts.map((draft) => draft.reference),
    compositions: imageDrafts.map((draft) => draft.composition),
    audio: audioDirection(workflow),
  }
}

function mappedTransition(transition: AffiliateWorkflow['scenes'][number]['transition']) {
  return transition === 'dissolve' ? 'fade' : transition
}

function cameraBehavior(workflow: AffiliateWorkflow): ProductionSpecification['visualDirection']['cameraBehavior'] {
  const movements = new Set(workflow.scenes.map((scene) => scene.cameraMovement))
  if (movements.size !== 1) return 'static'
  const [movement] = movements
  return movement === 'zoom' ? 'slow-push' : 'static'
}

export function adaptAffiliateWorkflowToProductionSpecification(
  specification: ProductionSpecification,
  workflow: AffiliateWorkflow,
  timeline: SmartTimeline,
): ProductionSpecification {
  const sceneFrames = validateSceneFrames(workflow)
  if (specification.project.projectId <= 0) {
    throw new Error('The generated Production Specification is not linked to an existing project.')
  }
  if (specification.productImages.length !== workflow.photos.length) {
    throw new Error('The generated Production Specification does not contain every Affiliate photo.')
  }

  const productImageIds = new Set(specification.productImages.map((image) => image.id))
  if (
    productImageIds.size !== workflow.photos.length
    || workflow.photos.some((photo) => !productImageIds.has(photo.id))
  ) {
    throw new Error('The generated image references do not match the saved Affiliate photos.')
  }

  const expectedTotalFrames = workflow.product.duration * affiliateFps
  if (
    timeline.fps !== affiliateFps
    || timeline.totalFrames !== expectedTotalFrames
    || Math.abs(timeline.durationSeconds - workflow.product.duration) > 0.000001
    || timeline.scenes.length !== workflow.scenes.length
  ) {
    throw new Error('The generated timeline does not match the Affiliate storyboard duration and scene count.')
  }

  let nextFrame = 0
  const mappedScenes = workflow.scenes.map((scene, index) => {
    const timing = timeline.scenes[index]
    if (
      timing.photoId !== scene.id
      || timing.order !== index
      || timing.startFrame !== nextFrame
      || timing.durationFrames !== sceneFrames[index]
      || timing.endFrame !== timing.startFrame + timing.durationFrames
    ) {
      throw new Error(`Timeline allocation does not preserve the duration and order of scene “${scene.title}”.`)
    }
    nextFrame = timing.endFrame
    return {
      id: scene.id,
      order: index,
      phase: workflow.scenes.length === 1
        ? 'opening'
        : index === 0
          ? 'opening'
          : index === workflow.scenes.length - 1
            ? 'closing'
            : 'detail',
      imageId: scene.imageId!,
      title: scene.title,
      description: scene.onScreenText.trim() ? scene.onScreenText : scene.title,
      descriptionOrigin: 'user-edited' as const,
      transition: mappedTransition(scene.transition),
      startFrame: timing.startFrame,
      endFrame: timing.endFrame,
      durationFrames: timing.durationFrames,
      durationSeconds: timing.durationSeconds,
    }
  })
  if (nextFrame !== expectedTotalFrames) {
    throw new Error('The Affiliate storyboard does not fill the complete Production Specification timeline.')
  }

  const suggestions = specification.generatedSuggestions.filter((suggestion) => (
    !suggestion.startsWith('Opening, detail, and closing beats')
    && !suggestion.startsWith('Callout labels use neutral editable placeholders')
  ))
  suggestions.push(
    'Imported by the Affiliate Workflow adapter. The saved user-provided product brief, image references, scene order, durations, titles, and on-screen text are preserved.',
    'Visual Direction palette, typography, lighting, and contrast use the deterministic local suggestion and should be reviewed before rendering.',
    'Affiliate scene visual descriptions and camera movements are preserved below for review; the current Production Specification renderer supports only one global camera behavior and does not render visual-description notes as copy.',
    'Affiliate narration text is preserved in Audio Direction for review. This render path does not generate or embed narration or music.',
    'Affiliate photos are mapped directly to the saved storyboard scenes; separate composition detail scenes are not created.',
    'Affiliate scenes contain no callout geometry; no callout positions or labels were invented.',
  )

  workflow.scenes.forEach((scene, index) => {
    if (scene.visualDescription.trim()) {
      suggestions.push(`Affiliate scene ${index + 1} visual description (preserved for review): ${scene.visualDescription}`)
    }
    suggestions.push(`Affiliate scene ${index + 1} camera movement (preserved for review): ${scene.cameraMovement}`)
    if (!scene.onScreenText.trim()) {
      suggestions.push(`Affiliate scene ${index + 1} has no on-screen text; its existing title is used as the render description.`)
    }
    if (scene.transition === 'dissolve') {
      suggestions.push(`Affiliate scene ${index + 1} dissolve is represented as fade because dissolve is not supported by the current renderer.`)
    }
  })

  const movementSet = new Set(workflow.scenes.map((scene) => scene.cameraMovement))
  if (movementSet.size !== 1 || movementSet.has('pan')) {
    suggestions.push('Mixed or undirected Affiliate camera movements cannot be represented per scene; a neutral static global camera behavior is used.')
  }

  return {
    ...specification,
    metadata: {
      ...specification.metadata,
      generationSource: 'affiliate-workflow-adapter',
    },
    product: productInformation(workflow),
    productionObjectives: [
      'Preserve the saved Affiliate storyboard order, image references, and on-screen copy.',
      ...(workflow.product.callToAction.trim()
        ? [`Preserve the user-provided call to action: ${workflow.product.callToAction.trim()}`]
        : []),
    ],
    targetAudience: workflow.product.targetAudience.trim() || 'Not specified in Affiliate project',
    videoFormat: videoFormat(workflow.product.duration),
    visualDirection: {
      ...specification.visualDirection,
      cameraBehavior: cameraBehavior(workflow),
      transitionStyle: 'cut',
    },
    compositions: [],
    storyboard: mappedScenes,
    timeline,
    manualSceneFrames: sceneFrames,
    audio: audioDirection(workflow),
    generatedSuggestions: suggestions,
  }
}
