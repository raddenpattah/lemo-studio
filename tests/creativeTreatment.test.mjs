import assert from 'node:assert/strict'
import test from 'node:test'
import {
  getCreativeTreatmentCapabilities,
  makeCreativeTreatmentScene,
  reflowCreativeTreatmentScenes,
  treatmentHasNonRenderedInstructions,
} from '../src/lib/creativeTreatment.ts'

function scene(id, durationFrames, overrides = {}) {
  return {
    id,
    order: 0,
    title: id,
    intent: '',
    visualAction: '',
    startFrame: 0,
    endFrame: durationFrames,
    durationFrames,
    durationSeconds: durationFrames / 24,
    cameraDirection: 'static',
    composition: 'centered-fit',
    transition: 'cut',
    onScreenCopy: id,
    narrationText: '',
    assetSlots: [{ id: 'primary', role: 'primary', assetId: 'managed-image' }],
    capabilities: [],
    ...overrides,
  }
}

test('scene reordering preserves stable IDs and recomputes contiguous frame positions', () => {
  const reordered = reflowCreativeTreatmentScenes([
    scene('scene-closing', 120),
    scene('scene-opening', 240),
  ], 24)

  assert.deepEqual(reordered.map((item) => item.id), ['scene-closing', 'scene-opening'])
  assert.deepEqual(reordered.map((item) => [item.order, item.startFrame, item.endFrame]), [
    [0, 0, 120],
    [1, 120, 360],
  ])
})

test('added scenes start with one second and retain the selected managed asset reference', () => {
  const added = makeCreativeTreatmentScene(30, 'managed-image', 'scene-new')

  assert.equal(added.durationFrames, 30)
  assert.equal(added.durationSeconds, 1)
  assert.equal(added.id, 'scene-new')
  assert.equal(added.assetSlots[0].assetId, 'managed-image')
})

test('capabilities distinguish globally supported camera, unsupported composition and transition', () => {
  const treatmentScene = scene('scene-detail', 120, {
    cameraDirection: 'pan-left',
    composition: 'split-screen',
    transition: 'dissolve',
    narrationText: 'Narration note',
  })
  const capabilities = getCreativeTreatmentCapabilities(treatmentScene, 0, 2, false)

  assert.equal(capabilities.find((item) => item.instruction === 'camera-direction').status, 'preserved-only')
  assert.equal(capabilities.find((item) => item.instruction === 'composition').status, 'unsupported')
  assert.equal(capabilities.find((item) => item.instruction === 'transition').status, 'unsupported')
  assert.equal(capabilities.find((item) => item.instruction === 'narration').status, 'preserved-only')
  assert.equal(treatmentHasNonRenderedInstructions({
    scenes: [{ ...treatmentScene, capabilities }],
  }), true)
})
