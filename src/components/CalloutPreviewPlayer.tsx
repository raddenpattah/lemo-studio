import { Pause, Play } from 'lucide-react'
import { useEffect, useMemo, useRef, useState, type ChangeEvent } from 'react'
import type { ProductionSpecification } from '../lib/productionSpecification'
import { getProductionPreviewFrameCount, getSceneTransitionState } from '../lib/productionPreview'
import { CalloutAnimator } from './CalloutAnimator'

interface CalloutPreviewPlayerProps {
  specification: ProductionSpecification
  imageUrls: Record<string, string>
  onImageReselected: (imageId: string, file: File) => void
}

export function CalloutPreviewPlayer({
  specification,
  imageUrls,
  onImageReselected,
}: CalloutPreviewPlayerProps) {
  const [frame, setFrame] = useState(0)
  const [playing, setPlaying] = useState(false)
  const [reselectedPreview, setReselectedPreview] = useState<{ imageId: string; url: string } | null>(null)
  const frameRef = useRef(frame)
  const playbackOrigin = useRef<{ timestamp: number; frame: number } | null>(null)
  const reselectInputRef = useRef<HTMLInputElement>(null)
  const reselectedUrlRef = useRef<string | null>(null)
  const { fps, width, height, totalDurationSeconds } = specification.videoFormat
  const previewTimeline = useMemo(() => {
    try {
      return { totalFrames: getProductionPreviewFrameCount(specification), error: null }
    } catch (cause) {
      return {
        totalFrames: 0,
        error: cause instanceof Error ? cause.message : String(cause),
      }
    }
  }, [specification])
  const totalFrames = previewTimeline.totalFrames
  const lastFrame = Math.max(0, totalFrames - 1)

  useEffect(() => {
    frameRef.current = frame
  }, [frame])

  useEffect(() => () => {
    if (reselectedUrlRef.current) URL.revokeObjectURL(reselectedUrlRef.current)
  }, [])

  useEffect(() => {
    if (!playing) {
      playbackOrigin.current = null
      return
    }

    let animationRequest = 0
    const advance = (timestamp: number) => {
      if (!playbackOrigin.current) {
        playbackOrigin.current = { timestamp, frame: frameRef.current }
      }
      const origin = playbackOrigin.current
      const nextFrame = origin.frame + Math.floor(((timestamp - origin.timestamp) / 1000) * fps)
      if (nextFrame >= totalFrames) {
        setFrame(lastFrame)
        setPlaying(false)
        return
      }
      setFrame(nextFrame)
      animationRequest = requestAnimationFrame(advance)
    }

    animationRequest = requestAnimationFrame(advance)
    return () => cancelAnimationFrame(animationRequest)
  }, [fps, lastFrame, playing, totalFrames])

  const activeScene = specification.storyboard.find(
    (scene) => frame >= scene.startFrame && frame < scene.endFrame,
  )
  const activeImage = specification.productImages.find((image) => image.id === activeScene?.imageId)
  const selectedImageUrl = activeImage ? imageUrls[activeImage.id] : undefined
  const imageUrl = selectedImageUrl || (
    reselectedPreview && reselectedPreview.imageId === activeImage?.id
      ? reselectedPreview.url
      : undefined
  )
  const composition = activeImage
    ? specification.compositions.find((item) => item.imageId === activeImage.id)
    : undefined
  const activeSceneIndex = activeScene ? specification.storyboard.indexOf(activeScene) : -1
  const previousTiming = activeSceneIndex > 0
    ? specification.timeline.scenes[activeSceneIndex - 1]
    : undefined
  const transitionFrames = activeSceneIndex > 0
    ? previousTiming?.transitionFrames || Math.max(1, Math.round(fps * 0.25))
    : 0
  const transition = activeScene
    ? getSceneTransitionState(
        frame,
        activeScene.startFrame,
        transitionFrames,
        specification.visualDirection.transitionStyle,
        width,
      )
    : { opacity: 1, translateX: 0 }

  function handleReselectImage(event: ChangeEvent<HTMLInputElement>) {
    const file = event.currentTarget.files?.[0]
    event.currentTarget.value = ''
    if (!file || !activeImage) return

    if (reselectedUrlRef.current) URL.revokeObjectURL(reselectedUrlRef.current)
    const url = URL.createObjectURL(file)
    reselectedUrlRef.current = url
    setReselectedPreview({ imageId: activeImage.id, url })
    onImageReselected(activeImage.id, file)
  }

  function togglePlayback() {
    if (!playing && frame >= lastFrame) setFrame(0)
    setPlaying((current) => !current)
  }

  return (
    <section aria-label="Callout animation preview" className="motion-graphics-card callout-preview-card">
      <div className="motion-graphics-card-heading">
        <span className="settings-icon violet"><Play size={18} /></span>
        <div>
          <h2>Live callout preview</h2>
          <p>Scrub the production timeline to inspect normalized callout geometry and animation timing.</p>
        </div>
      </div>
      {previewTimeline.error
        ? <p className="motion-graphics-error" role="alert">Preview unavailable: {previewTimeline.error}</p>
        : <div className="callout-preview-content">
        <div
          className="callout-preview-stage"
          style={{ aspectRatio: `${width} / ${height}` }}
        >
          <svg
            aria-label={`${activeScene?.title ?? 'Product'} preview at frame ${frame}`}
            className="callout-preview-svg"
            preserveAspectRatio="xMidYMid meet"
            role="img"
            viewBox={`0 0 ${width} ${height}`}
          >
            <rect
              fill={specification.visualDirection.paletteDetails.primary}
              height={height}
              width={width}
            />
            <g
              opacity={transition.opacity}
              transform={`translate(${transition.translateX} 0)`}
            >
              {imageUrl
                ? <image href={imageUrl} height={height} preserveAspectRatio="xMidYMid meet" width={width} />
                : (
                  <g className="callout-preview-placeholder">
                    <text textAnchor="middle" x={width / 2} y={height / 2 - 12}>Product image unavailable</text>
                    <text textAnchor="middle" x={width / 2} y={height / 2 + 18}>
                      {activeImage?.fileName ?? 'No image selected'}
                    </text>
                  </g>
                )}
              {composition?.callouts.map((callout) => (
                <CalloutAnimator
                  callout={callout}
                  frame={frame}
                  fps={fps}
                  height={height}
                  key={callout.id}
                  sceneEndFrame={activeScene?.endFrame ?? 0}
                  sceneStartFrame={activeScene?.startFrame ?? 0}
                  visualDirection={specification.visualDirection}
                  width={width}
                />
              ))}
            </g>
          </svg>
        </div>
        <div className="callout-preview-controls">
          <button
            aria-label={playing ? 'Pause preview' : 'Play preview'}
            aria-pressed={playing}
            className="button button-secondary"
            onClick={togglePlayback}
            type="button"
          >
            {playing ? <Pause size={14} /> : <Play size={14} />}
            {playing ? 'Pause' : 'Play'}
          </button>
          <label className="callout-preview-scrubber">
            <span>Frame {frame + 1} / {totalFrames} · {(frame / fps).toFixed(2)}s / {totalDurationSeconds}s · {activeScene?.phase ?? 'timeline'}</span>
            <input
              aria-label="Preview frame"
              max={lastFrame}
              min={0}
              onChange={(event) => {
                setPlaying(false)
                setFrame(Number(event.target.value))
              }}
              step={1}
              type="range"
              value={frame}
            />
          </label>
          {!imageUrl && activeImage && (
            <>
              <input
                accept="image/jpeg,image/png,image/webp"
                aria-label="Reselect image to preview"
                hidden
                onChange={handleReselectImage}
                ref={reselectInputRef}
                type="file"
              />
              <button
                className="button button-secondary"
                onClick={() => reselectInputRef.current?.click()}
                type="button"
              >
                Reselect Image
              </button>
            </>
          )}
        </div>
        {!imageUrl && (
          <p className="smart-local-note">
            If the managed project copy is missing, reselect the source image to preview it behind the callouts.
          </p>
        )}
      </div>}
    </section>
  )
}
