import assert from 'node:assert/strict'
import test from 'node:test'
import {
  getProductionPreviewFrameCount,
  getSceneTransitionState,
} from '../src/lib/productionPreview.ts'
import { getCalloutPresetStyle } from '../src/lib/calloutAnimation.ts'

function specification(durationSeconds = 15, sceneRanges) {
  const fps = 24
  const totalFrames = durationSeconds * fps
  const ranges = sceneRanges ?? [{ startFrame: 0, endFrame: totalFrames }]
  return {
    videoFormat: { fps, totalDurationSeconds: durationSeconds, totalFrames },
    timeline: {
      fps,
      totalFrames,
      durationSeconds,
      scenes: ranges.map((range, order) => ({
        ...range,
        order,
        durationFrames: range.endFrame - range.startFrame,
      })),
    },
    storyboard: ranges.map((range, order) => ({
      ...range,
      order,
      id: `scene-${order}`,
      durationFrames: range.endFrame - range.startFrame,
    })),
    compositions: [],
  }
}

test('preview frame count is derived from the specification duration and FPS', () => {
  assert.equal(getProductionPreviewFrameCount(specification(15)), 360)
  assert.equal(getProductionPreviewFrameCount(specification(30)), 720)
  assert.equal(getProductionPreviewFrameCount(specification(60)), 1440)
})

test('preview refuses mismatched totals, gaps, and overlapping scene ranges', () => {
  const mismatchedFrames = specification()
  mismatchedFrames.videoFormat.totalFrames = 359
  assert.throws(() => getProductionPreviewFrameCount(mismatchedFrames), /do not agree/)

  const gap = specification(15, [
    { startFrame: 0, endFrame: 120 },
    { startFrame: 121, endFrame: 360 },
  ])
  assert.throws(() => getProductionPreviewFrameCount(gap), /gap, overlap/)

  const overlap = specification(15, [
    { startFrame: 0, endFrame: 121 },
    { startFrame: 120, endFrame: 360 },
  ])
  assert.throws(() => getProductionPreviewFrameCount(overlap), /gap, overlap/)
})

test('direction transitions progress deterministically without blanking the scene', () => {
  const fadeStart = getSceneTransitionState(40, 40, 6, 'fade', 720)
  const fadeMidpoint = getSceneTransitionState(42, 40, 6, 'fade', 720)
  const fadeEnd = getSceneTransitionState(45, 40, 6, 'fade', 720)
  const slideStart = getSceneTransitionState(40, 40, 6, 'slide-left', 720)
  const cut = getSceneTransitionState(40, 40, 6, 'cut', 720)

  assert.ok(fadeStart.opacity > 0)
  assert.ok(fadeMidpoint.opacity > fadeStart.opacity && fadeMidpoint.opacity < 1)
  assert.equal(fadeEnd.opacity, 1)
  assert.ok(slideStart.translateX > 0)
  assert.equal(cut.opacity, 1)
  assert.equal(cut.translateX, 0)
})

test('preview rejects a callout entrance that crosses its detail scene boundary', () => {
  const invalidCallout = specification()
  invalidCallout.storyboard[0].id = 'scene-detail-image-1'
  invalidCallout.compositions = [{
    imageId: 'image-1',
    callouts: [{ animation: { startFrame: 350, endFrame: 361 } }],
  }]

  assert.throws(() => getProductionPreviewFrameCount(invalidCallout), /outside its detail scene/)
})

test('all four established visual presets retain distinct treatments', () => {
  const styles = ['precision-line', 'scanner-pulse', 'energy-draw', 'data-panel']
    .map(getCalloutPresetStyle)

  assert.equal(new Set(styles.map((style) => JSON.stringify(style))).size, 4)
})
