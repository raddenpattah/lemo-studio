import assert from 'node:assert/strict'
import test from 'node:test'
import {
  adaptAffiliateWorkflowToProductionSpecification,
  createAffiliateSpecificationRequest,
  createAffiliateTimelineRequest,
  extractAffiliatePhotoBase64,
} from '../src/lib/affiliateProductionAdapter.ts'

function affiliateWorkflow(overrides = {}) {
  return {
    product: {
      productName: 'Sample tool',
      category: 'Tools',
      description: 'User-provided description.',
      price: '$25',
      features: 'Steel body\nTwo settings',
      targetAudience: 'Home users',
      callToAction: 'See the details',
      duration: 15,
      aspectRatio: '9:16',
    },
    photos: [
      { id: 'photo-1', fileName: 'front.png', contentType: 'image/png' },
      { id: 'photo-2', fileName: 'detail.png', contentType: 'image/png' },
      { id: 'photo-3', fileName: 'back.png', contentType: 'image/png' },
    ],
    script: null,
    scenes: [
      {
        id: 'scene-opening',
        title: 'Opening',
        duration: 4,
        imageId: 'photo-1',
        visualDescription: 'Show the front view.',
        cameraMovement: 'zoom',
        onScreenText: 'Meet the tool.',
        narration: 'Opening narration.',
        transition: 'cut',
      },
      {
        id: 'scene-detail',
        title: 'Product highlight',
        duration: 6,
        imageId: 'photo-2',
        visualDescription: 'Show the controls.',
        cameraMovement: 'pan',
        onScreenText: 'Two user-listed settings.',
        narration: 'Detail narration.',
        transition: 'dissolve',
      },
      {
        id: 'scene-closing',
        title: 'Closing',
        duration: 5,
        imageId: 'photo-3',
        visualDescription: 'Show the rear view.',
        cameraMovement: 'static',
        onScreenText: 'See the details.',
        narration: 'Closing narration.',
        transition: 'fade',
      },
    ],
    audio: {
      voiceOver: null,
      music: null,
      voiceOverVolume: 100,
      musicVolume: 18,
      voiceOverStartOffsetMs: 0,
      musicStartOffsetMs: 0,
      musicFadeInSeconds: 0,
      musicFadeOutSeconds: 0,
    },
    status: 'preview',
    ...overrides,
  }
}

function imageDrafts(workflow) {
  return workflow.photos.map((photo, index) => ({
    reference: {
      ...photo,
      width: 640 + index,
      height: 480 + index,
    },
    composition: {
      imageId: photo.id,
      analysis: { candidates: [] },
      selectedCandidateId: 'candidate-1',
      selectedTextPosition: { x: 0.1, y: 0.1, width: 0.2, height: 0.1 },
    },
  }))
}

function generatedSpecification(workflow) {
  const drafts = imageDrafts(workflow)
  const selections = drafts.map((draft) => draft.composition)
  return {
    schemaVersion: 1,
    id: 'production-spec-7',
    project: { projectId: 7, projectName: 'Affiliate project' },
    metadata: {
      createdAtUnixMs: 0,
      updatedAtUnixMs: 0,
      generationSource: 'local',
      providerId: null,
      fallbackReason: null,
    },
    product: {
      name: 'Sample tool',
      category: 'Tools',
      description: 'User-provided description.',
      verifiedSpecifications: [],
    },
    userPrompt: 'Local import.',
    productionObjectives: ['Objective'],
    targetAudience: 'Home users',
    videoFormat: {
      aspectRatio: '9:16',
      width: 720,
      height: 1280,
      fps: 24,
      totalDurationSeconds: 15,
      totalFrames: 360,
    },
    visualDirection: {
      style: 'Clean technical',
      palette: ['#101820', '#F2AA4C', '#8AA0B8'],
      typography: 'Sans-serif',
      mood: 'Confident',
      paletteDetails: { primary: '#101820', secondary: '#F2AA4C', accent: '#8AA0B8' },
      cameraBehavior: 'static',
      transitionStyle: 'cut',
      animationPreset: 'data-panel',
      typographyDetails: { fontFamily: 'Arial', weight: 'medium', casing: 'title' },
      lightingMood: 'neutral-studio',
      contrast: 'medium',
    },
    productImages: drafts.map((draft) => draft.reference),
    compositions: selections.map((composition) => ({
      ...composition,
      callouts: [{ id: 'generated-placeholder' }],
    })),
    storyboard: [],
    timeline: { fps: 24, totalFrames: 360, durationSeconds: 15, scenes: [] },
    manualSceneFrames: [],
    audio: { narrationInstruction: 'Default', language: 'English', musicMood: 'Default' },
    renderSettings: { container: 'mp4', videoCodec: 'h264', audioCodec: 'aac' },
    qualityControl: [],
    generatedSuggestions: [
      'Opening, detail, and closing beats are structural suggestions, not product facts.',
      'Callout labels use neutral editable placeholders until changed by the user.',
    ],
  }
}

function timelineFor(workflow) {
  let startFrame = 0
  const scenes = workflow.scenes.map((scene, order) => {
    const durationFrames = scene.duration * 24
    const result = {
      photoId: scene.id,
      order,
      startFrame,
      endFrame: startFrame + durationFrames,
      durationFrames,
      durationSeconds: scene.duration,
      animationInFrames: 6,
      holdFrames: durationFrames - 12,
      animationOutFrames: 6,
      transitionFrames: order < workflow.scenes.length - 1 ? 6 : 0,
      elements: [],
    }
    startFrame = result.endFrame
    return result
  })
  return { fps: 24, totalFrames: 360, durationSeconds: 15, scenes }
}

test('builds a 24 FPS timeline with exact saved Affiliate scene durations', () => {
  const request = createAffiliateTimelineRequest(affiliateWorkflow())

  assert.deepEqual(request.manualSceneFrames, [96, 144, 120])
  assert.deepEqual(request.photos.map((scene) => [scene.id, scene.order]), [
    ['scene-opening', 0],
    ['scene-detail', 1],
    ['scene-closing', 2],
  ])
})

test('maps Affiliate brief facts and preserves scene text, order, assets, and narration', () => {
  const workflow = affiliateWorkflow()
  const request = createAffiliateSpecificationRequest(
    { id: 7, name: 'Affiliate project' },
    workflow,
    imageDrafts(workflow),
  )

  assert.deepEqual(request.product.verifiedSpecifications, [
    { name: 'Feature 1', value: 'Steel body', source: 'Affiliate product brief (user-supplied)' },
    { name: 'Feature 2', value: 'Two settings', source: 'Affiliate product brief (user-supplied)' },
    { name: 'Listed price', value: '$25', source: 'Affiliate product brief (user-supplied)' },
  ])
  assert.equal(request.productImages[1].id, 'photo-2')
  assert.match(request.audio.narrationInstruction, /Detail narration\./)

  const mapped = adaptAffiliateWorkflowToProductionSpecification(
    generatedSpecification(workflow),
    workflow,
    timelineFor(workflow),
  )
  const mappedAgain = adaptAffiliateWorkflowToProductionSpecification(
    generatedSpecification(workflow),
    workflow,
    timelineFor(workflow),
  )
  assert.deepEqual(mappedAgain, mapped)
  assert.deepEqual(mapped.storyboard.map((scene) => scene.title), [
    'Opening',
    'Product highlight',
    'Closing',
  ])
  assert.deepEqual(mapped.storyboard.map((scene) => scene.description), [
    'Meet the tool.',
    'Two user-listed settings.',
    'See the details.',
  ])
  assert.deepEqual(mapped.storyboard.map((scene) => scene.durationFrames), [96, 144, 120])
  assert.deepEqual(mapped.storyboard.map((scene) => scene.imageId), [
    'photo-1',
    'photo-2',
    'photo-3',
  ])
  assert.equal(mapped.storyboard[1].transition, 'fade')
  assert.deepEqual(mapped.compositions, [])
  assert.ok(mapped.generatedSuggestions.some((item) => item.includes('separate composition detail scenes are not created')))
  assert.equal(mapped.metadata.generationSource, 'affiliate-workflow-adapter')
  assert.equal(mapped.visualDirection.cameraBehavior, 'static')
  assert.equal(mapped.visualDirection.paletteDetails.primary, '#101820')
  assert.ok(mapped.generatedSuggestions.some((item) => item.includes('dissolve is represented as fade')))
  assert.ok(mapped.generatedSuggestions.some((item) => item.includes('Show the controls.')))
  assert.match(mapped.audio.narrationInstruction, /Opening narration\./)
})

test('rejects mismatched scene duration and missing scene images instead of changing the brief', () => {
  const tooShort = affiliateWorkflow({
    scenes: affiliateWorkflow().scenes.map((scene, index) => (
      index === 0 ? { ...scene, duration: 3 } : scene
    )),
  })
  assert.throws(() => createAffiliateTimelineRequest(tooShort), /total 14 seconds/)

  const noImage = affiliateWorkflow({
    scenes: affiliateWorkflow().scenes.map((scene, index) => (
      index === 1 ? { ...scene, imageId: null } : scene
    )),
  })
  assert.throws(() => createAffiliateTimelineRequest(noImage), /Select an available product photo/)
})

test('rejects a timeline that changes scene timing or references another project image', () => {
  const workflow = affiliateWorkflow()
  const alteredTimeline = timelineFor(workflow)
  alteredTimeline.scenes[1].durationFrames -= 1
  assert.throws(
    () => adaptAffiliateWorkflowToProductionSpecification(
      generatedSpecification(workflow),
      workflow,
      alteredTimeline,
    ),
    /does not preserve the duration and order/,
  )

  const missingImage = generatedSpecification(workflow)
  missingImage.productImages.pop()
  assert.throws(
    () => adaptAffiliateWorkflowToProductionSpecification(missingImage, workflow, timelineFor(workflow)),
    /does not contain every Affiliate photo/,
  )
})

test('extracts only matching saved-photo data URLs', () => {
  const photo = { id: 'photo-1', fileName: 'front.png', contentType: 'image/png' }
  assert.equal(extractAffiliatePhotoBase64(photo, 'data:image/png;base64,AAAA'), 'AAAA')
  assert.throws(
    () => extractAffiliatePhotoBase64(photo, 'data:image/jpeg;base64,AAAA'),
    /unexpected data format/,
  )
})
