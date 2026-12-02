import assert from 'node:assert/strict'
import test from 'node:test'
import {
  getCalloutAnimationState,
  getCalloutPresetStyle,
} from '../src/lib/calloutAnimation.ts'

const callout = {
  id: 'preview-callout',
  imageId: 'image-1',
  text: 'Product detail',
  anchor: { x: 0.3, y: 0.4 },
  lineEnd: { x: 0.6, y: 0.45 },
  path: [{ x: 0.3, y: 0.4 }, { x: 0.45, y: 0.4 }, { x: 0.6, y: 0.45 }],
  label: { x: 0.6, y: 0.4, width: 0.2, height: 0.08 },
  animation: { style: 'fade-slide', startFrame: 149, endFrame: 161 },
}

const scene = { startFrame: 120, endFrame: 240, fps: 24 }

function stateAt(frame, item = callout) {
  return getCalloutAnimationState(
    item,
    frame,
    scene.startFrame,
    scene.endFrame,
    scene.fps,
  )
}

test('callout is hidden at frame 0, draws partially at 152, and holds fully visible at 200', () => {
  const start = stateAt(0)
  const entrance = stateAt(152)
  const held = stateAt(200)
  const entranceMidpoint = stateAt(155)

  assert.equal(start.opacity, 0)
  assert.equal(start.lineProgress, 0)
  assert.equal(start.labelProgress, 0)

  assert.equal(entranceMidpoint.progress, 0.5)
  assert.ok(entrance.lineProgress > 0 && entrance.lineProgress < 1)
  assert.equal(entrance.labelProgress, 0)
  assert.equal(entrance.opacity, 1)

  assert.equal(held.lineProgress, 1)
  assert.equal(held.labelProgress, 1)
  assert.equal(held.opacity, 1)
  assert.equal(held.exitProgress, 0)
})

test('callout fades smoothly at the end of its scene', () => {
  const exit = stateAt(235)
  const ended = stateAt(scene.endFrame)

  assert.ok(exit.exitProgress > 0 && exit.exitProgress < 1)
  assert.equal(exit.opacity, 0.5)
  assert.equal(ended.exitProgress, 1)
  assert.equal(ended.opacity, 0)
})

test('scene-length timing preserves a two-to-three second hold, even for late events', () => {
  const lateCallout = {
    ...callout,
    animation: { ...callout.animation, startFrame: 170, endFrame: 182 },
  }
  const holdMidpoint = stateAt(195.5)
  const lateHoldMidpoint = stateAt(206, lateCallout)

  assert.equal(holdMidpoint.holdProgress, 0.5)
  assert.equal(holdMidpoint.opacity, 1)
  assert.equal(holdMidpoint.lineProgress, 1)
  assert.equal(holdMidpoint.labelProgress, 1)

  assert.equal(lateHoldMidpoint.holdProgress, 0.5)
  assert.equal(lateHoldMidpoint.opacity, 1)
  assert.equal(lateHoldMidpoint.lineProgress, 1)
  assert.equal(lateHoldMidpoint.labelProgress, 1)
})

test('a 360-frame scrub keeps the callout hidden, held, then faded without ghost frames', () => {
  const states = Array.from({ length: 361 }, (_, frame) => stateAt(frame))
  const entranceEndFrame = callout.animation.endFrame
  const exitStartFrame = scene.endFrame - Math.round(scene.fps * 0.4)

  assert.ok(states.slice(0, callout.animation.startFrame).every((state) => state.opacity === 0))
  assert.ok(states
    .slice(entranceEndFrame, exitStartFrame + 1)
    .every((state) => state.opacity === 1 && state.lineProgress === 1 && state.labelProgress === 1))
  assert.ok(states
    .slice(scene.endFrame + 1)
    .every((state) => state.opacity === 0 && state.lineProgress === 1 && state.labelProgress === 1))
  assert.equal(states[scene.endFrame].opacity, 0)
})

test('scrubbing is deterministic and presets share the same animation timing', () => {
  const at152 = stateAt(152)
  const at200 = stateAt(200)
  const backTo152 = stateAt(152)
  const precisionCallout = {
    ...callout,
    animation: { ...callout.animation, style: 'precision-line' },
  }
  const scannerCallout = {
    ...callout,
    animation: { ...callout.animation, style: 'scanner-pulse' },
  }
  const precision = stateAt(200, precisionCallout)
  const scanner = stateAt(200, scannerCallout)

  assert.deepEqual(backTo152, at152)
  assert.deepEqual(scanner, precision)
  assert.equal(at200.opacity, 1)
  assert.notDeepEqual(
    getCalloutPresetStyle('precision-line'),
    getCalloutPresetStyle('scanner-pulse'),
  )
})

test('precision line and scanner pulse presets use different visual treatments', () => {
  const precision = getCalloutPresetStyle('precision-line')
  const scanner = getCalloutPresetStyle('scanner-pulse')

  assert.notDeepEqual(precision, scanner)
  assert.equal(precision.glow, false)
  assert.equal(scanner.glow, true)
  assert.equal(scanner.pulse, true)
})

test('the configured entrance interval is exact and a short scene never overlaps its exit', () => {
  const shortSceneCallout = {
    ...callout,
    animation: { ...callout.animation, startFrame: 40, endFrame: 48 },
  }
  const before = getCalloutAnimationState(shortSceneCallout, 39, 40, 48, 24)
  const entering = getCalloutAnimationState(shortSceneCallout, 44, 40, 48, 24)
  const ended = getCalloutAnimationState(shortSceneCallout, 48, 40, 48, 24)

  assert.equal(before.opacity, 0)
  assert.equal(entering.progress, 0.5)
  assert.ok(entering.lineProgress > 0 && entering.lineProgress < 1)
  assert.equal(ended.opacity, 0)
  assert.equal(ended.exitProgress, 1)
})

test('animation intervals outside the scene are rejected instead of shifted invisibly', () => {
  const invalidCallout = {
    ...callout,
    animation: { ...callout.animation, startFrame: 239, endFrame: 241 },
  }
  const state = getCalloutAnimationState(invalidCallout, 239, 120, 240, 24)

  assert.equal(state.opacity, 0)
  assert.equal(state.lineProgress, 0)
  assert.equal(state.labelProgress, 0)
})

test('a late entrance completes before the shortened scene exit begins', () => {
  const lateLegacyCallout = {
    ...callout,
    animation: { ...callout.animation, startFrame: 226, endFrame: 236 },
  }
  const completed = stateAt(236, lateLegacyCallout)
  const exit = stateAt(238, lateLegacyCallout)

  assert.equal(completed.lineProgress, 1)
  assert.equal(completed.labelProgress, 1)
  assert.equal(completed.exitProgress, 0)
  assert.equal(completed.opacity, 1)
  assert.equal(exit.exitProgress, 0.5)
  assert.equal(exit.opacity, 0.5)
})
