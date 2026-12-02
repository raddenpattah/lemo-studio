import { convertFileSrc } from '@tauri-apps/api/core'
import { listen } from '@tauri-apps/api/event'
import { ArrowDown, ArrowUp, Clapperboard, ImagePlus, Plus, RotateCcw, WandSparkles } from 'lucide-react'
import { useEffect, useMemo, useRef, useState } from 'react'
import { PageHeading } from '../components/PageHeading'
import { getCinematicRenderSettings } from '../lib/cinematicRenderer'
import {
  analyzeComposition,
  buildSmartTimeline,
  getMotionGraphicsDemoScene,
  renderMotionGraphicsVideo,
} from '../lib/motionGraphics'
import type {
  CompositionAnalysisRequest,
  CompositionAnalysisResult,
  LayoutCandidate,
  MotionGraphicsAspectRatio,
  MotionGraphicsRenderProgress,
  MotionGraphicsRenderResult,
  MotionGraphicsScene,
  NormalizedPoint,
  NormalizedRect,
  SmartCalloutPlacement,
  SmartTimeline,
  TimelinePhoto,
} from '../lib/motionGraphics'

type EditedCallout = {
  anchor: NormalizedPoint
  labelX: number
  labelY: number
}

function mapSourceRectToTarget(
  rect: NormalizedRect,
  sourceWidth: number,
  sourceHeight: number,
  targetAspectRatio: MotionGraphicsAspectRatio,
): NormalizedRect {
  const [aspectWidth, aspectHeight] = targetAspectRatio.split(':').map(Number)
  const targetRatio = aspectWidth / aspectHeight
  const sourceRatio = sourceWidth / sourceHeight
  const visibleWidth = sourceRatio > targetRatio ? targetRatio / sourceRatio : 1
  const visibleHeight = sourceRatio < targetRatio ? sourceRatio / targetRatio : 1
  const cropX = (1 - visibleWidth) / 2
  const cropY = (1 - visibleHeight) / 2
  const left = Math.max(0, (rect.x - cropX) / visibleWidth)
  const top = Math.max(0, (rect.y - cropY) / visibleHeight)
  const right = Math.min(1, (rect.x + rect.width - cropX) / visibleWidth)
  const bottom = Math.min(1, (rect.y + rect.height - cropY) / visibleHeight)
  return {
    x: left,
    y: top,
    width: Math.max(0, right - left),
    height: Math.max(0, bottom - top),
  }
}

function clampNormalized(value: number, maximum = 1): number {
  return Math.min(maximum, Math.max(0, value))
}

function applyCalloutEdit(
  placement: SmartCalloutPlacement,
  edit: EditedCallout | null,
): SmartCalloutPlacement {
  if (!edit) return placement
  const label = {
    ...placement.label,
    x: clampNormalized(edit.labelX, 1 - placement.label.width),
    y: clampNormalized(edit.labelY, 1 - placement.label.height),
  }
  const anchor = {
    x: clampNormalized(edit.anchor.x),
    y: clampNormalized(edit.anchor.y),
  }
  const center = { x: label.x + label.width / 2, y: label.y + label.height / 2 }
  const lineEnd = {
    x: anchor.x <= center.x ? label.x : label.x + label.width,
    y: center.y,
  }
  return {
    ...placement,
    anchor,
    label,
    lineEnd,
    path: [anchor, { x: lineEnd.x, y: anchor.y }, lineEnd],
  }
}

export function MotionGraphicsPage() {
  const [sceneJson, setSceneJson] = useState('')
  const [loadingScene, setLoadingScene] = useState(true)
  const [rendering, setRendering] = useState(false)
  const [progress, setProgress] = useState<MotionGraphicsRenderProgress | null>(null)
  const [result, setResult] = useState<MotionGraphicsRenderResult | null>(null)
  const [error, setError] = useState<string | null>(null)
  const [imageUrl, setImageUrl] = useState<string | null>(null)
  const [sampledImage, setSampledImage] = useState<Omit<CompositionAnalysisRequest, 'targetAspectRatio' | 'calloutCount'> | null>(null)
  const [composition, setComposition] = useState<CompositionAnalysisResult | null>(null)
  const [compositionError, setCompositionError] = useState<string | null>(null)
  const [targetAspectRatio, setTargetAspectRatio] = useState<MotionGraphicsAspectRatio>('9:16')
  const [calloutCount, setCalloutCount] = useState(2)
  const [selectedCandidateId, setSelectedCandidateId] = useState('')
  const [editedTextPosition, setEditedTextPosition] = useState<NormalizedPoint | null>(null)
  const [editedCallouts, setEditedCallouts] = useState<Record<string, EditedCallout>>({})
  const [selectedCalloutId, setSelectedCalloutId] = useState('')
  const [timelineDuration, setTimelineDuration] = useState(15)
  const [timelinePhotos, setTimelinePhotos] = useState<TimelinePhoto[]>([
    { id: 'photo-1', order: 0, visualElementCount: 3, complexity: 'medium' },
  ])
  const [nextPhotoNumber, setNextPhotoNumber] = useState(2)
  const [manualSceneFrames, setManualSceneFrames] = useState<Record<string, number>>({})
  const [timeline, setTimeline] = useState<SmartTimeline | null>(null)
  const [timelineError, setTimelineError] = useState<string | null>(null)
  const imageReadSequence = useRef(0)

  const sceneParse = useMemo(() => {
    if (!sceneJson.trim()) return { scene: null, error: 'Scene data is empty.' }
    try {
      return {
        scene: JSON.parse(sceneJson) as MotionGraphicsScene,
        error: null,
      }
    } catch (cause) {
      return {
        scene: null,
        error: cause instanceof Error ? cause.message : String(cause),
      }
    }
  }, [sceneJson])

  useEffect(() => {
    let active = true
    getMotionGraphicsDemoScene()
      .then((scene) => {
        if (active) setSceneJson(JSON.stringify(scene, null, 2))
      })
      .catch((cause: unknown) => {
        if (active) setError(cause instanceof Error ? cause.message : String(cause))
      })
      .finally(() => {
        if (active) setLoadingScene(false)
      })
    return () => {
      active = false
    }
  }, [])

  useEffect(() => {
    let unlisten: (() => void) | undefined
    let disposed = false
    listen<MotionGraphicsRenderProgress>('motion-graphics-render-progress', (event) => {
      setProgress(event.payload)
    }).then((stopListening) => {
      if (disposed) stopListening()
      else unlisten = stopListening
    }).catch((cause: unknown) => {
      if (!disposed) setError(cause instanceof Error ? cause.message : String(cause))
    })
    return () => {
      disposed = true
      unlisten?.()
    }
  }, [])

  useEffect(() => {
    if (!imageUrl) return
    return () => URL.revokeObjectURL(imageUrl)
  }, [imageUrl])

  useEffect(() => {
    if (!sampledImage) return
    let active = true
    analyzeComposition({
      ...sampledImage,
      targetAspectRatio,
      calloutCount,
    })
      .then((result) => {
        if (active) {
          setComposition(result)
          setSelectedCandidateId(result.candidates[0]?.id ?? '')
          setEditedTextPosition(null)
          setEditedCallouts({})
          setSelectedCalloutId(result.candidates[0]?.callouts[0]?.id ?? '')
        }
      })
      .catch((cause: unknown) => {
        if (active) setCompositionError(cause instanceof Error ? cause.message : String(cause))
      })
    return () => {
      active = false
    }
  }, [sampledImage, targetAspectRatio, calloutCount])

  useEffect(() => {
    let active = true
    const request = {
      durationSeconds: timelineDuration,
      fps: 24,
      photos: timelinePhotos.map((photo, order) => ({ ...photo, order })),
      manualSceneFrames: timelinePhotos.map((photo) => manualSceneFrames[photo.id] ?? null),
    }
    buildSmartTimeline(request)
      .then((result) => {
        if (active) {
          setTimeline(result)
          setTimelineError(null)
        }
      })
      .catch((cause: unknown) => {
        if (active) setTimelineError(cause instanceof Error ? cause.message : String(cause))
      })
    return () => {
      active = false
    }
  }, [timelineDuration, timelinePhotos, manualSceneFrames])

  const selectedCandidate = useMemo<LayoutCandidate | null>(
    () => composition?.candidates.find((candidate) => candidate.id === selectedCandidateId)
      ?? composition?.candidates[0]
      ?? null,
    [composition, selectedCandidateId],
  )

  const previewObject = useMemo(() => {
    if (!composition) return null
    return mapSourceRectToTarget(
      composition.estimatedObject,
      composition.sourceWidth,
      composition.sourceHeight,
      targetAspectRatio,
    )
  }, [composition, targetAspectRatio])

  const previewCallouts = useMemo(
    () => selectedCandidate?.callouts.map((placement) =>
      applyCalloutEdit(placement, editedCallouts[placement.id] ?? null),
    ) ?? [],
    [editedCallouts, selectedCandidate],
  )
  const previewTextPosition = selectedCandidate
    ? {
        ...selectedCandidate.textPosition,
        x: clampNormalized(editedTextPosition?.x ?? selectedCandidate.textPosition.x, 1 - selectedCandidate.textPosition.width),
        y: clampNormalized(editedTextPosition?.y ?? selectedCandidate.textPosition.y, 1 - selectedCandidate.textPosition.height),
      }
    : null
  const selectedCallout = selectedCandidate?.callouts.find((callout) => callout.id === selectedCalloutId)
    ?? selectedCandidate?.callouts[0]
  const selectedPreviewCallout = previewCallouts.find((callout) => callout.id === selectedCallout?.id)

  async function analyzeImageFile(file: File) {
    const sequence = ++imageReadSequence.current
    const url = URL.createObjectURL(file)
    setImageUrl(url)
    setSampledImage(null)
    setComposition(null)
    setCompositionError(null)
    try {
      const image = new Image()
      image.src = url
      await image.decode()
      const width = image.naturalWidth
      const height = image.naturalHeight
      if (!width || !height || width * height > 100_000_000) {
        throw new Error('Choose an image with valid dimensions and no more than 100 megapixels.')
      }
      const longestSide = 96
      const sampleWidth = Math.max(8, Math.round(longestSide * width / Math.max(width, height)))
      const sampleHeight = Math.max(8, Math.round(longestSide * height / Math.max(width, height)))
      const canvas = document.createElement('canvas')
      canvas.width = sampleWidth
      canvas.height = sampleHeight
      const context = canvas.getContext('2d', { willReadFrequently: true })
      if (!context) throw new Error('The local image-analysis canvas is unavailable.')
      context.drawImage(image, 0, 0, sampleWidth, sampleHeight)
      const rgbaSamples = Array.from(context.getImageData(0, 0, sampleWidth, sampleHeight).data)
      if (sequence !== imageReadSequence.current) return
      setSampledImage({
        sourceWidth: width,
        sourceHeight: height,
        sampleWidth,
        sampleHeight,
        rgbaSamples,
      })
    } catch (cause) {
      if (sequence === imageReadSequence.current) {
        setCompositionError(cause instanceof Error ? cause.message : String(cause))
      }
    }
  }

  function moveTimelinePhoto(index: number, direction: -1 | 1) {
    const nextIndex = index + direction
    if (nextIndex < 0 || nextIndex >= timelinePhotos.length) return
    setTimelinePhotos((current) => {
      const reordered = [...current]
      ;[reordered[index], reordered[nextIndex]] = [reordered[nextIndex], reordered[index]]
      return reordered.map((photo, order) => ({ ...photo, order }))
    })
  }

  function addTimelinePhoto() {
    if (timelinePhotos.length >= 8) return
    const id = `photo-${nextPhotoNumber}`
    setTimelinePhotos((current) => [
      ...current,
      { id, order: current.length, visualElementCount: 3, complexity: 'medium' },
    ])
    setNextPhotoNumber((current) => current + 1)
  }

  function removeTimelinePhoto(index: number) {
    if (timelinePhotos.length <= 1) return
    const removedId = timelinePhotos[index]?.id
    setTimelinePhotos((current) => current.filter((_, currentIndex) => currentIndex !== index)
      .map((photo, order) => ({ ...photo, order })))
    if (removedId) {
      setManualSceneFrames((current) => {
        const next = { ...current }
        delete next[removedId]
        return next
      })
    }
  }

  function setManualDuration(photoId: string, seconds: number) {
    if (!Number.isFinite(seconds) || seconds <= 0) return
    setManualSceneFrames((current) => ({ ...current, [photoId]: Math.max(1, Math.round(seconds * 24)) }))
  }

  async function loadDemoScene() {
    setError(null)
    setResult(null)
    try {
      const scene = await getMotionGraphicsDemoScene()
      setSceneJson(JSON.stringify(scene, null, 2))
    } catch (cause) {
      setError(cause instanceof Error ? cause.message : String(cause))
    }
  }

  async function renderScene() {
    if (!sceneParse.scene) return
    setError(null)
    setResult(null)
    setRendering(true)
    setProgress({
      phase: 'preparing',
      currentFrame: 0,
      totalFrames: 0,
      message: 'Preparing local render…',
    })
    try {
      const render = await renderMotionGraphicsVideo(
        sceneParse.scene,
        getCinematicRenderSettings(),
      )
      setResult(render)
    } catch (cause) {
      setError(cause instanceof Error ? cause.message : String(cause))
    } finally {
      setRendering(false)
    }
  }

  return (
    <div className="motion-graphics-page">
      <PageHeading
        eyebrow="LOCAL 2D ENGINE · PHASE 6B"
        title="Product Feature Showcase"
        description="Local composition analysis and frame-accurate timeline planning, alongside the existing deterministic renderer."
        action={(
          <button
            className="button button-secondary"
            disabled={loadingScene || rendering}
            onClick={() => void loadDemoScene()}
            type="button"
          >
            <RotateCcw size={14} /> Reset demo data
          </button>
        )}
      />

      <div className="motion-graphics-grid">
        <section className="motion-graphics-card">
          <div className="motion-graphics-card-heading">
            <span className="settings-icon"><Clapperboard size={18} /></span>
            <div>
              <h2>Editable scene data</h2>
              <p>Copy, positions, color, timing, duration, and callouts are supplied by this JSON.</p>
            </div>
          </div>
          <label className="form-field motion-graphics-scene-field">
            <span>Product Feature Showcase scene</span>
            <textarea
              aria-label="Editable Product Feature Showcase scene JSON"
              autoCapitalize="off"
              autoCorrect="off"
              disabled={loadingScene || rendering}
              onChange={(event) => setSceneJson(event.target.value)}
              spellCheck={false}
              value={sceneJson}
            />
          </label>
          {sceneParse.error && sceneJson && (
            <div className="motion-graphics-error" role="alert">Invalid JSON: {sceneParse.error}</div>
          )}
          <div className="motion-graphics-demo-note">
            <strong>DEMO ASSET ONLY</strong>
            <span>The processor is a bundled vector illustration, not a product photograph. All displayed specification-like values are fictional demo copy.</span>
          </div>
          <div className="motion-graphics-actions">
            <button
              className="button button-primary"
              disabled={loadingScene || rendering || !sceneParse.scene}
              onClick={() => void renderScene()}
              type="button"
            >
              <WandSparkles size={14} /> {rendering ? 'Rendering locally…' : 'Render demo MP4'}
            </button>
            <span>Uses the local Cinematic Engine and FFmpeg settings.</span>
          </div>
          {progress && (
            <div className={`motion-graphics-progress phase-${progress.phase}`} role="status">
              <strong>{progress.message}</strong>
              {progress.totalFrames > 0 && (
                <>
                  <progress max={progress.totalFrames} value={progress.currentFrame} />
                  <small>{progress.currentFrame} / {progress.totalFrames} frames</small>
                </>
              )}
            </div>
          )}
          {error && <div className="motion-graphics-error" role="alert">{error}</div>}
        </section>

        <section className="motion-graphics-card motion-graphics-preview-card">
          <div className="motion-graphics-card-heading">
            <span className="settings-icon violet"><WandSparkles size={18} /></span>
            <div>
              <h2>Rendered output</h2>
              <p>MP4 appears here only after local encoding and media validation succeed.</p>
            </div>
          </div>
          {result ? (
            <>
              <video
                className="motion-graphics-video"
                controls
                preload="metadata"
                src={convertFileSrc(result.outputPath)}
              />
              <div className="motion-graphics-output-details">
                <strong>{result.width} × {result.height} · {result.fps} FPS · {result.durationSeconds}s · {result.codec.toUpperCase()}</strong>
                <code>{result.outputPath}</code>
              </div>
            </>
          ) : (
            <div className="motion-graphics-empty">
              {loadingScene ? 'Loading the bundled demo scene…' : 'No motion graphics MP4 has been rendered yet.'}
            </div>
          )}
        </section>
      </div>

      <section className="motion-graphics-card smart-composition-card">
        <div className="motion-graphics-card-heading">
          <span className="settings-icon violet"><ImagePlus size={18} /></span>
          <div>
            <h2>Smart composition foundation</h2>
            <p>Analyze a local image, compare normalized layout candidates, then correct the text and callout positions.</p>
          </div>
        </div>
        <div className="smart-controls">
          <label className="form-field">
            <span>Product image (processed locally)</span>
            <input
              accept="image/*"
              aria-label="Choose a local image for composition analysis"
              onChange={(event) => {
                const file = event.currentTarget.files?.[0]
                if (file) void analyzeImageFile(file)
                event.currentTarget.value = ''
              }}
              type="file"
            />
          </label>
          <label className="form-field">
            <span>Target aspect ratio</span>
            <select
              aria-label="Target aspect ratio"
              onChange={(event) => {
                setCompositionError(null)
                setTargetAspectRatio(event.target.value as MotionGraphicsAspectRatio)
              }}
              value={targetAspectRatio}
            >
              <option value="9:16">9:16 · vertical</option>
              <option value="16:9">16:9 · landscape</option>
              <option value="1:1">1:1 · square</option>
            </select>
          </label>
          <label className="form-field">
            <span>Callout count</span>
            <input
              aria-label="Callout count"
              max={8}
              min={0}
              onChange={(event) => {
                setCompositionError(null)
                setCalloutCount(Number(event.target.value))
              }}
              type="number"
              value={calloutCount}
            />
          </label>
        </div>
        <p className="smart-local-note">
          Images stay in this app; no upload or external AI is used. The estimate follows high-contrast edges, not object meaning or product internals.
        </p>
        {compositionError && <div className="motion-graphics-error" role="alert">{compositionError}</div>}
        {composition && selectedCandidate && previewTextPosition && (
          <>
            <div className="smart-analysis-summary">
              <span>{composition.sourceWidth} × {composition.sourceHeight} source</span>
              <span>Edge-activity signal: {Math.round(composition.confidence * 100)}%</span>
              <span>{composition.analysisMethod}</span>
              <span>
                Safe margins · X {(composition.safeMargins.left * 100).toFixed(1)}% / Y {(composition.safeMargins.top * 100).toFixed(1)}%
              </span>
            </div>
            {composition.warnings.map((warning) => (
              <p className="smart-warning" key={warning}>{warning}</p>
            ))}
            <div className="smart-layout-candidates" aria-label="Layout candidates">
              {composition.candidates.map((candidate, index) => (
                <button
                  aria-pressed={candidate.id === selectedCandidate.id}
                  className={`smart-candidate${candidate.id === selectedCandidate.id ? ' selected' : ''}`}
                  key={candidate.id}
                  onClick={() => {
                    setSelectedCandidateId(candidate.id)
                    setEditedTextPosition(null)
                    setEditedCallouts({})
                    setSelectedCalloutId(candidate.callouts[0]?.id ?? '')
                  }}
                  type="button"
                >
                  <strong>{index + 1}. {candidate.name}</strong>
                  <span>{Math.round(candidate.score * 100)} score</span>
                </button>
              ))}
            </div>
            <div className="smart-score-detail" aria-label="Selected layout score details">
              <span>Object clearance {Math.round(selectedCandidate.scores.objectClearance * 100)}</span>
              <span>Text contrast {Math.round(selectedCandidate.scores.textReadability * 100)}</span>
              <span>Callout distance {Math.round(selectedCandidate.scores.calloutDistance * 100)}</span>
              <span>Balance {Math.round(selectedCandidate.scores.balance * 100)}</span>
              <span>Safe margins {Math.round(selectedCandidate.scores.safeMargins * 100)}</span>
            </div>
            <div className="smart-composition-detail">
              <div
                className="smart-composition-preview"
                style={{ aspectRatio: targetAspectRatio.replace(':', ' / ') }}
              >
                {imageUrl && <img alt="Locally analyzed product" src={imageUrl} />}
                {previewObject && previewObject.width > 0 && previewObject.height > 0 && (
                  <div
                    className="smart-object-estimate"
                    style={{
                      left: `${previewObject.x * 100}%`,
                      top: `${previewObject.y * 100}%`,
                      width: `${previewObject.width * 100}%`,
                      height: `${previewObject.height * 100}%`,
                    }}
                  >
                    estimated visual activity
                  </div>
                )}
                <svg className="smart-callout-lines" viewBox="0 0 1000 1000" preserveAspectRatio="none" aria-hidden="true">
                  {previewCallouts.map((placement) => (
                    <polyline
                      key={placement.id}
                      points={placement.path.map((point) => `${point.x * 1000},${point.y * 1000}`).join(' ')}
                    />
                  ))}
                </svg>
                <div
                  className="smart-text-placement"
                  style={{
                    left: `${previewTextPosition.x * 100}%`,
                    top: `${previewTextPosition.y * 100}%`,
                    width: `${previewTextPosition.width * 100}%`,
                    height: `${previewTextPosition.height * 100}%`,
                  }}
                >
                  Text safe area
                </div>
                {previewCallouts.map((placement, index) => (
                  <div
                    className="smart-callout-label"
                    key={placement.id}
                    style={{
                      left: `${placement.label.x * 100}%`,
                      top: `${placement.label.y * 100}%`,
                      width: `${placement.label.width * 100}%`,
                      height: `${placement.label.height * 100}%`,
                    }}
                  >
                    Callout {index + 1}
                  </div>
                ))}
              </div>
              <div className="smart-manual-controls">
                <h3>Manual normalized positions</h3>
                <div className="smart-position-fields">
                  <label>
                    <span>Text X %</span>
                    <input
                      aria-label="Text position X percent"
                      max={100}
                      min={0}
                      onChange={(event) => setEditedTextPosition({
                        x: clampNormalized(Number(event.target.value) / 100, 1 - previewTextPosition.width),
                        y: editedTextPosition?.y ?? previewTextPosition.y,
                      })}
                      type="number"
                      value={(previewTextPosition.x * 100).toFixed(1)}
                    />
                  </label>
                  <label>
                    <span>Text Y %</span>
                    <input
                      aria-label="Text position Y percent"
                      max={100}
                      min={0}
                      onChange={(event) => setEditedTextPosition({
                        x: editedTextPosition?.x ?? previewTextPosition.x,
                        y: clampNormalized(Number(event.target.value) / 100, 1 - previewTextPosition.height),
                      })}
                      type="number"
                      value={(previewTextPosition.y * 100).toFixed(1)}
                    />
                  </label>
                </div>
                {selectedCallout && selectedPreviewCallout && (
                  <>
                    <label className="form-field">
                      <span>Callout to edit</span>
                      <select
                        aria-label="Callout to edit"
                        onChange={(event) => setSelectedCalloutId(event.target.value)}
                        value={selectedCallout.id}
                      >
                        {selectedCandidate?.callouts.map((callout, index) => (
                          <option key={callout.id} value={callout.id}>Callout {index + 1}</option>
                        ))}
                      </select>
                    </label>
                    <h3>{selectedCallout.id} · anchor and label</h3>
                    <div className="smart-position-fields">
                      {([
                        ['Anchor X %', 'anchorX', selectedPreviewCallout.anchor.x],
                        ['Anchor Y %', 'anchorY', selectedPreviewCallout.anchor.y],
                        ['Label X %', 'labelX', selectedPreviewCallout.label.x],
                        ['Label Y %', 'labelY', selectedPreviewCallout.label.y],
                      ] as const).map(([label, key, value]) => (
                        <label key={key}>
                          <span>{label}</span>
                          <input
                            aria-label={label}
                            max={100}
                            min={0}
                            onChange={(event) => {
                              const nextValue = clampNormalized(Number(event.target.value) / 100)
                              setEditedCallouts((current) => {
                                const existing = current[selectedCallout.id] ?? {
                                  anchor: selectedCallout.anchor,
                                  labelX: selectedCallout.label.x,
                                  labelY: selectedCallout.label.y,
                                }
                                return {
                                  ...current,
                                  [selectedCallout.id]: {
                                    anchor: {
                                      x: key === 'anchorX' ? nextValue : existing.anchor.x,
                                      y: key === 'anchorY' ? nextValue : existing.anchor.y,
                                    },
                                    labelX: key === 'labelX' ? nextValue : existing.labelX,
                                    labelY: key === 'labelY' ? nextValue : existing.labelY,
                                  },
                                }
                              })
                            }}
                            type="number"
                            value={(value * 100).toFixed(1)}
                          />
                        </label>
                      ))}
                    </div>
                  </>
                )}
                <small>All positions use 0–1 normalized coordinates; saved scene data remains unchanged until applied in a future renderer integration.</small>
              </div>
            </div>
          </>
        )}
        {!composition && !compositionError && (
          <div className="smart-empty-state">Choose an image to see its dimensions, visual-activity estimate, safe margins, and layout candidates.</div>
        )}
      </section>

      <section className="motion-graphics-card smart-timeline-card">
        <div className="motion-graphics-card-heading">
          <span className="settings-icon"><Clapperboard size={18} /></span>
          <div>
            <h2>Smart timeline foundation</h2>
            <p>Deterministic frame allocation adapts to scene elements and animation complexity.</p>
          </div>
        </div>
        <div className="smart-timeline-controls">
          <label className="form-field">
            <span>Total duration · seconds</span>
            <input
              aria-label="Timeline total duration seconds"
              max={600}
              min={1}
              onChange={(event) => {
                const value = Number(event.target.value)
                if (Number.isFinite(value) && value > 0) setTimelineDuration(value)
              }}
              step={0.5}
              type="number"
              value={timelineDuration}
            />
          </label>
          <div className="smart-photo-count">
            <strong>{timelinePhotos.length} / 8 photo scenes</strong>
            <button
              className="button button-secondary"
              disabled={timelinePhotos.length >= 8}
              onClick={addTimelinePhoto}
              type="button"
            >
              <Plus size={14} /> Add photo scene
            </button>
          </div>
        </div>
        {timelineError && <div className="motion-graphics-error" role="alert">{timelineError}</div>}
        {timeline && !timelineError && (
          <>
            <div className="smart-timeline-summary">
              <strong>{timeline.durationSeconds}s · {timeline.totalFrames} frames · {timeline.fps} FPS</strong>
              <span>Scene segments are sequential; each transition is contained within its scene duration.</span>
            </div>
            <div className="smart-timeline-track" aria-label="Generated timeline">
              {timeline.scenes.map((scene) => (
                <div
                  className="smart-timeline-segment"
                  key={scene.photoId}
                  style={{ flexGrow: scene.durationFrames, flexBasis: 0 }}
                  title={`${scene.photoId}: ${scene.durationSeconds.toFixed(2)}s`}
                >
                  <strong>{scene.photoId}</strong>
                  <span>{scene.durationSeconds.toFixed(2)}s</span>
                </div>
              ))}
            </div>
            <div className="smart-timeline-scenes">
              {timelinePhotos.map((photo, index) => {
                const scene = timeline.scenes.find((item) => item.photoId === photo.id)
                const shownDuration = scene?.durationSeconds ?? timelineDuration / timelinePhotos.length
                return (
                  <div className="smart-timeline-scene" key={photo.id}>
                    <div className="smart-scene-order">
                      <strong>{index + 1}. {photo.id}</strong>
                      <div>
                        <button
                          aria-label={`Move ${photo.id} up`}
                          className="icon-button"
                          disabled={index === 0}
                          onClick={() => moveTimelinePhoto(index, -1)}
                          type="button"
                        >
                          <ArrowUp size={14} />
                        </button>
                        <button
                          aria-label={`Move ${photo.id} down`}
                          className="icon-button"
                          disabled={index === timelinePhotos.length - 1}
                          onClick={() => moveTimelinePhoto(index, 1)}
                          type="button"
                        >
                          <ArrowDown size={14} />
                        </button>
                        <button
                          aria-label={`Remove ${photo.id}`}
                          className="icon-button"
                          disabled={timelinePhotos.length <= 1}
                          onClick={() => removeTimelinePhoto(index)}
                          type="button"
                        >
                          ×
                        </button>
                      </div>
                    </div>
                    <label>
                      <span>Visual elements</span>
                      <input
                        aria-label={`${photo.id} visual element count`}
                        max={64}
                        min={0}
                        onChange={(event) => {
                          const value = Number(event.target.value)
                          if (Number.isInteger(value) && value >= 0 && value <= 64) {
                            setTimelinePhotos((current) => current.map((item) =>
                              item.id === photo.id ? { ...item, visualElementCount: value } : item,
                            ))
                          }
                        }}
                        type="number"
                        value={photo.visualElementCount}
                      />
                    </label>
                    <label>
                      <span>Animation complexity</span>
                      <select
                        aria-label={`${photo.id} animation complexity`}
                        onChange={(event) => {
                          const value = event.target.value as TimelinePhoto['complexity']
                          setTimelinePhotos((current) => current.map((item) =>
                            item.id === photo.id ? { ...item, complexity: value } : item,
                          ))
                        }}
                        value={photo.complexity}
                      >
                        <option value="low">Low</option>
                        <option value="medium">Medium</option>
                        <option value="high">High</option>
                      </select>
                    </label>
                    <label>
                      <span>Scene duration · seconds</span>
                      <input
                        aria-label={`${photo.id} scene duration seconds`}
                        max={timelineDuration}
                        min={1 / 24}
                        onChange={(event) => setManualDuration(photo.id, Number(event.target.value))}
                        step={1 / 24}
                        type="number"
                        value={shownDuration.toFixed(2)}
                      />
                    </label>
                    <button
                      className="smart-auto-duration"
                      disabled={manualSceneFrames[photo.id] === undefined}
                      onClick={() => setManualSceneFrames((current) => {
                        const next = { ...current }
                        delete next[photo.id]
                        return next
                      })}
                      type="button"
                    >
                      Auto duration
                    </button>
                    <small>
                      In {scene?.animationInFrames ?? 0}f · Hold {scene?.holdFrames ?? 0}f · Out {scene?.animationOutFrames ?? 0}f · Transition {scene?.transitionFrames ?? 0}f
                    </small>
                    <div className="smart-element-events">
                      {scene?.elements.map((element) => (
                        <span key={element.id}>
                          {element.kind} {element.startFrame}–{element.endFrame}f
                        </span>
                      ))}
                    </div>
                  </div>
                )
              })}
            </div>
            <p className="smart-local-note">
              Photo scenes are editable timeline slots. They do not yet bind multiple image assets into the existing MP4 renderer.
            </p>
          </>
        )}
      </section>
    </div>
  )
}
