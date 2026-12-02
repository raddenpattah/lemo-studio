import { convertFileSrc, isTauri } from '@tauri-apps/api/core'
import { listen } from '@tauri-apps/api/event'
import { Check, Clapperboard, FileText, ImagePlus, Save, ShieldCheck, Sparkles } from 'lucide-react'
import { useCallback, useEffect, useMemo, useRef, useState } from 'react'
import { Link, useNavigate, useParams } from 'react-router-dom'
import { PageHeading } from '../components/PageHeading'
import { CalloutPreviewPlayer } from '../components/CalloutPreviewPlayer'
import { CreativeTreatmentEditor } from '../components/CreativeTreatmentEditor'
import { useProjects } from '../context/useProjects'
import {
  analyzeComposition,
  getLatestProductionRender,
  renderProductionSpecificationVideo,
  type CompositionAnalysisResult,
  type CompositionAnalysisRequest,
  type MotionGraphicsAspectRatio,
  type MotionGraphicsRenderProgress,
  type MotionGraphicsRenderResult,
  type ProductionRenderEngine,
  type ProductionSpecificationRenderRecord,
} from '../lib/motionGraphics'
import { getCinematicRenderSettings } from '../lib/cinematicRenderer'
import {
  generateLocalProductionSpecification,
  getProductionSpecification,
  normalizeCalloutGeometry,
  readProductionSpecificationImage,
  resequenceProductionSpecification,
  saveProductionSpecification,
  validateProductionSpecification,
  type GenerateSpecificationRequest,
  type ProductImageReference,
  type ProductionSpecificationImageUpload,
  type ProductionCallout,
  type ProductionSpecification,
  type SpecificationImageDraft,
  type VerifiedSpecification,
  type VideoFormat,
  type VisualDirection,
} from '../lib/productionSpecification'
import {
  approveCreativeTreatment,
  createCreativeTreatment,
  getCreativeTreatment,
  saveCreativeTreatment,
  type CreativeTreatment,
} from '../lib/creativeTreatment'

const MAX_UI_IMAGES = 8
const mediaErrorNames: Record<number, string> = {
  1: 'MEDIA_ERR_ABORTED',
  2: 'MEDIA_ERR_NETWORK',
  3: 'MEDIA_ERR_DECODE',
  4: 'MEDIA_ERR_SRC_NOT_SUPPORTED',
}

interface ProductionPreviewDiagnostics {
  outputPath: string
  code: number
  name: string
  message: string
  source: string
  networkState: number
  readyState: number
  mp4Support: string
  h264Support: string
  aacSupport: string
}

const DEFAULT_VISUAL_DIRECTION: VisualDirection = {
  style: 'Clean technical',
  palette: ['#101820', '#F2AA4C', '#8AA0B8'],
  typography: 'Sans-serif',
  mood: 'Confident',
  paletteDetails: {
    primary: '#101820',
    secondary: '#F2AA4C',
    accent: '#8AA0B8',
  },
  cameraBehavior: 'static',
  transitionStyle: 'cut',
  animationPreset: 'data-panel',
  typographyDetails: {
    fontFamily: 'Arial',
    weight: 'medium',
    casing: 'title',
  },
  lightingMood: 'neutral-studio',
  contrast: 'medium',
}

const CAMERA_BEHAVIORS: VisualDirection['cameraBehavior'][] = ['static', 'slow-push', 'pan-left', 'pan-right']
const TRANSITION_STYLES: VisualDirection['transitionStyle'][] = ['cut', 'fade', 'slide-left', 'slide-right']
const ANIMATION_PRESETS: VisualDirection['animationPreset'][] = ['precision-line', 'scanner-pulse', 'energy-draw', 'data-panel']
const TYPOGRAPHY_WEIGHTS: VisualDirection['typographyDetails']['weight'][] = ['regular', 'medium', 'semibold', 'bold']
const TEXT_CASINGS: VisualDirection['typographyDetails']['casing'][] = ['sentence', 'title', 'uppercase']
const LIGHTING_MOODS: VisualDirection['lightingMood'][] = ['neutral-studio', 'cool-industrial', 'warm-editorial', 'dramatic']
const CONTRAST_LEVELS: VisualDirection['contrast'][] = ['low', 'medium', 'high']

function updatePaletteRole(
  direction: VisualDirection,
  role: keyof VisualDirection['paletteDetails'],
  color: string,
): VisualDirection {
  const paletteDetails = { ...direction.paletteDetails, [role]: color }
  return {
    ...direction,
    paletteDetails,
    palette: [paletteDetails.primary, paletteDetails.secondary, paletteDetails.accent, ...direction.palette.slice(3)],
  }
}

function VisualDirectionFields({
  value,
  onChange,
  disabled = false,
}: {
  value: VisualDirection
  onChange: (value: VisualDirection) => void
  disabled?: boolean
}) {
  const casingTransform = value.typographyDetails.casing === 'uppercase'
    ? 'uppercase'
    : value.typographyDetails.casing === 'title'
      ? 'capitalize'
      : 'none'
  const fontWeight = {
    regular: 400,
    medium: 500,
    semibold: 600,
    bold: 700,
  }[value.typographyDetails.weight]

  return (
    <fieldset className="spec-visual-direction-fields" disabled={disabled}>
      <label className="form-field">
        <span>Visual style</span>
        <input onChange={(event) => onChange({ ...value, style: event.target.value })} value={value.style} />
      </label>
      <label className="form-field">
        <span>Mood</span>
        <input onChange={(event) => onChange({ ...value, mood: event.target.value })} value={value.mood} />
      </label>
      <label className="form-field">
        <span>Camera behavior</span>
        <select onChange={(event) => onChange({ ...value, cameraBehavior: event.target.value as VisualDirection['cameraBehavior'] })} value={value.cameraBehavior}>
          {CAMERA_BEHAVIORS.map((item) => <option key={item} value={item}>{item}</option>)}
        </select>
      </label>
      <label className="form-field">
        <span>Scene transition</span>
        <select onChange={(event) => onChange({ ...value, transitionStyle: event.target.value as VisualDirection['transitionStyle'] })} value={value.transitionStyle}>
          {TRANSITION_STYLES.map((item) => <option key={item} value={item}>{item}</option>)}
        </select>
      </label>
      <label className="form-field">
        <span>Animation preset</span>
        <select onChange={(event) => onChange({ ...value, animationPreset: event.target.value as VisualDirection['animationPreset'] })} value={value.animationPreset}>
          {ANIMATION_PRESETS.map((item) => <option key={item} value={item}>{item}</option>)}
        </select>
      </label>
      <label className="form-field">
        <span>Typography direction</span>
        <input onChange={(event) => onChange({ ...value, typography: event.target.value })} value={value.typography} />
      </label>
      <label className="form-field">
        <span>Font family</span>
        <input onChange={(event) => onChange({
          ...value,
          typographyDetails: { ...value.typographyDetails, fontFamily: event.target.value },
        })} value={value.typographyDetails.fontFamily} />
      </label>
      <label className="form-field">
        <span>Font weight</span>
        <select onChange={(event) => onChange({
          ...value,
          typographyDetails: {
            ...value.typographyDetails,
            weight: event.target.value as VisualDirection['typographyDetails']['weight'],
          },
        })} value={value.typographyDetails.weight}>
          {TYPOGRAPHY_WEIGHTS.map((item) => <option key={item} value={item}>{item}</option>)}
        </select>
      </label>
      <label className="form-field">
        <span>Text casing</span>
        <select onChange={(event) => onChange({
          ...value,
          typographyDetails: {
            ...value.typographyDetails,
            casing: event.target.value as VisualDirection['typographyDetails']['casing'],
          },
        })} value={value.typographyDetails.casing}>
          {TEXT_CASINGS.map((item) => <option key={item} value={item}>{item}</option>)}
        </select>
      </label>
      <label className="form-field">
        <span>Lighting mood</span>
        <select onChange={(event) => onChange({ ...value, lightingMood: event.target.value as VisualDirection['lightingMood'] })} value={value.lightingMood}>
          {LIGHTING_MOODS.map((item) => <option key={item} value={item}>{item}</option>)}
        </select>
      </label>
      <label className="form-field">
        <span>Contrast</span>
        <select onChange={(event) => onChange({ ...value, contrast: event.target.value as VisualDirection['contrast'] })} value={value.contrast}>
          {CONTRAST_LEVELS.map((item) => <option key={item} value={item}>{item}</option>)}
        </select>
      </label>
      <div className="spec-palette-role-list">
        {(['primary', 'secondary', 'accent'] as const).map((role) => (
          <label className="form-field spec-palette-role" key={role}>
            <span>{role} color · {value.paletteDetails[role]}</span>
            <input
              aria-label={`${role} palette color`}
              onChange={(event) => onChange(updatePaletteRole(value, role, event.target.value))}
              type="color"
              value={value.paletteDetails[role]}
            />
          </label>
        ))}
      </div>
      <div aria-label="Visual direction preview" className="spec-visual-direction-preview">
        <div className="spec-visual-swatches">
          {(['primary', 'secondary', 'accent'] as const).map((role) => (
            <span key={role} style={{ backgroundColor: value.paletteDetails[role] }} title={`${role}: ${value.paletteDetails[role]}`} />
          ))}
        </div>
        <strong style={{
          fontFamily: value.typographyDetails.fontFamily,
          fontWeight,
          textTransform: casingTransform,
        }}>Product feature title</strong>
        <small>Preview uses the named font if installed. Motion values are direction only; the renderer does not consume them yet.</small>
      </div>
    </fieldset>
  )
}

function makeVideoFormat(aspectRatio: MotionGraphicsAspectRatio, duration: number): VideoFormat {
  const [width, height] = aspectRatio === '9:16'
    ? [720, 1280]
    : aspectRatio === '16:9'
      ? [1280, 720]
      : [1080, 1080]
  return {
    aspectRatio,
    width,
    height,
    fps: 24,
    totalDurationSeconds: duration,
    totalFrames: duration * 24,
  }
}

function parseVerifiedSpecifications(value: string): VerifiedSpecification[] {
  return value.split('\n').map((line) => line.trim()).filter(Boolean).map((line, index) => {
    const parts = line.split('|').map((part) => part.trim())
    if (parts.length !== 3 || parts.some((part) => !part)) {
      throw new Error(`Verified specification line ${index + 1} must use Name | Value | Source.`)
    }
    return { name: parts[0], value: parts[1], source: parts[2] }
  })
}

function formatVerifiedSpecifications(facts: VerifiedSpecification[]) {
  return facts.map((fact) => `${fact.name} | ${fact.value} | ${fact.source}`).join('\n')
}

function normalizedId(fileName: string, index: number) {
  const safeName = fileName.toLowerCase().replace(/[^a-z0-9]+/g, '-').replace(/^-|-$/g, '')
  return `image-${index + 1}-${(safeName || 'product').slice(0, 48)}`
}

function readFileAsBase64(file: File): Promise<string> {
  return new Promise((resolve, reject) => {
    const reader = new FileReader()
    reader.onerror = () => reject(reader.error ?? new Error(`Could not read “${file.name}”.`))
    reader.onload = () => {
      if (typeof reader.result !== 'string') {
        reject(new Error(`Could not read “${file.name}” as an image.`))
        return
      }
      const separator = reader.result.indexOf(',')
      if (separator < 0) {
        reject(new Error(`Could not encode “${file.name}” for local storage.`))
        return
      }
      resolve(reader.result.slice(separator + 1))
    }
    reader.readAsDataURL(file)
  })
}

function createImagePreviewUrl(contentType: string, base64Data: string) {
  const binary = atob(base64Data)
  const bytes = new Uint8Array(binary.length)
  for (let index = 0; index < binary.length; index += 1) {
    bytes[index] = binary.charCodeAt(index)
  }
  return URL.createObjectURL(new Blob([bytes], { type: contentType }))
}

async function analyzeImage(
  file: File,
  index: number,
  aspectRatio: MotionGraphicsAspectRatio,
  calloutCount: number,
): Promise<SpecificationImageDraft> {
  if (!['image/jpeg', 'image/png', 'image/webp'].includes(file.type)) {
    throw new Error(`${file.name}: choose a JPEG, PNG, or WebP image.`)
  }
  const url = URL.createObjectURL(file)
  try {
    const image = new Image()
    image.src = url
    await image.decode()
    const width = image.naturalWidth
    const height = image.naturalHeight
    if (!width || !height || width * height > 100_000_000) {
      throw new Error(`${file.name}: image dimensions are invalid or exceed 100 megapixels.`)
    }
    const sampleWidth = Math.max(8, Math.round(96 * width / Math.max(width, height)))
    const sampleHeight = Math.max(8, Math.round(96 * height / Math.max(width, height)))
    const canvas = document.createElement('canvas')
    canvas.width = sampleWidth
    canvas.height = sampleHeight
    const context = canvas.getContext('2d', { willReadFrequently: true })
    if (!context) throw new Error('The local image-analysis canvas is unavailable.')
    context.drawImage(image, 0, 0, sampleWidth, sampleHeight)
    const request: CompositionAnalysisRequest = {
      sourceWidth: width,
      sourceHeight: height,
      targetAspectRatio: aspectRatio,
      sampleWidth,
      sampleHeight,
      rgbaSamples: Array.from(context.getImageData(0, 0, sampleWidth, sampleHeight).data),
      calloutCount,
    }
    const result = await analyzeComposition(request)
    const selected = result.candidates[0]
    if (!selected) throw new Error(`${file.name}: composition analysis returned no candidates.`)
    const reference: ProductImageReference = {
      id: normalizedId(file.name, index),
      fileName: file.name,
      contentType: file.type,
      width,
      height,
    }
    return {
      reference,
      composition: {
        imageId: reference.id,
        analysis: result,
        selectedCandidateId: selected.id,
        selectedTextPosition: selected.textPosition,
      },
    }
  } finally {
    URL.revokeObjectURL(url)
  }
}

function restoreImageDrafts(specification: ProductionSpecification): SpecificationImageDraft[] {
  return specification.productImages.map((reference) => {
    const composition = specification.compositions.find((item) => item.imageId === reference.id)
    return composition
      ? {
          reference,
          composition: {
            imageId: composition.imageId,
            analysis: composition.analysis,
            selectedCandidateId: composition.selectedCandidateId,
            selectedTextPosition: composition.selectedTextPosition,
          },
        }
      : null
  }).filter((draft): draft is SpecificationImageDraft => draft !== null)
}

function clamp(value: number, max = 1) {
  return Math.min(max, Math.max(0, value))
}

export function ProductionSpecificationPage() {
  const { projects, loading: projectsLoading } = useProjects()
  const desktop = isTauri()
  const { projectId: routeProjectId } = useParams()
  const navigate = useNavigate()
  const activeProjectId = routeProjectId || (projects[0] ? String(projects[0].id) : '')
  const project = projects.find((item) => String(item.id) === activeProjectId)
  const [specification, setSpecification] = useState<ProductionSpecification | null>(null)
  const [savedSpecificationSignature, setSavedSpecificationSignature] = useState<string | null>(null)
  const [creativeTreatment, setCreativeTreatment] = useState<CreativeTreatment | null>(null)
  const [savedTreatmentSignature, setSavedTreatmentSignature] = useState<string | null>(null)
  const [savingTreatment, setSavingTreatment] = useState(false)
  const [approvingTreatment, setApprovingTreatment] = useState(false)
  const [renderedSpecificationSignature, setRenderedSpecificationSignature] = useState<string | null>(null)
  const [rendering, setRendering] = useState(false)
  const [renderProgress, setRenderProgress] = useState<MotionGraphicsRenderProgress | null>(null)
  const [renderResult, setRenderResult] = useState<MotionGraphicsRenderResult | null>(null)
  const [renderResultProjectId, setRenderResultProjectId] = useState<number | null>(null)
  const [previewDiagnostics, setPreviewDiagnostics] = useState<ProductionPreviewDiagnostics | null>(null)
  const [renderRecoveryStatus, setRenderRecoveryStatus] = useState<
    'idle' | 'loading' | 'available' | 'missing' | 'stale' | 'error'
  >(desktop ? 'loading' : 'idle')
  const [imageDrafts, setImageDrafts] = useState<SpecificationImageDraft[]>([])
  const [files, setFiles] = useState<File[]>([])
  const [imagePreviewUrls, setImagePreviewUrls] = useState<string[]>([])
  const imagePreviewUrlsRef = useRef<string[]>([])
  const [storedImagePreviewUrls, setStoredImagePreviewUrls] = useState<Record<string, string>>({})
  const storedImagePreviewUrlsRef = useRef<string[]>([])
  const imageRestoreSequence = useRef(0)
  const [reselectedImageFiles, setReselectedImageFiles] = useState<Record<string, File>>({})
  const [imageLoading, setImageLoading] = useState(false)
  const [imageError, setImageError] = useState<string | null>(null)
  const [operationError, setOperationError] = useState<string | null>(null)
  const [notice, setNotice] = useState<string | null>(null)
  const [loadingSpecification, setLoadingSpecification] = useState(desktop)
  const [generating, setGenerating] = useState(false)
  const [saving, setSaving] = useState(false)
  const [validating, setValidating] = useState(false)
  const [validationStatus, setValidationStatus] = useState<'not-validated' | 'valid' | 'invalid'>('not-validated')
  const [productName, setProductName] = useState('')
  const [category, setCategory] = useState('')
  const [description, setDescription] = useState('')
  const [factsText, setFactsText] = useState('')
  const [prompt, setPrompt] = useState('')
  const [objectivesText, setObjectivesText] = useState('')
  const [targetAudience, setTargetAudience] = useState('')
  const [aspectRatio, setAspectRatio] = useState<MotionGraphicsAspectRatio>('9:16')
  const [duration, setDuration] = useState(15)
  const [calloutCount, setCalloutCount] = useState(2)
  const [visualDirectionDraft, setVisualDirectionDraft] = useState(DEFAULT_VISUAL_DIRECTION)
  const [autoVisualDirection, setAutoVisualDirection] = useState(true)
  const [narrationInstruction, setNarrationInstruction] = useState('Optional narration; use only user-provided product facts.')
  const [audioLanguage, setAudioLanguage] = useState('English')
  const [musicMood, setMusicMood] = useState('Minimal electronic')
  const [manualFrameOverrides, setManualFrameOverrides] = useState<Record<string, number>>({})
  const [durationDrafts, setDurationDrafts] = useState<Record<string, string>>({})
  const imageSequence = useRef(0)
  const specificationSignature = useMemo(
    () => specification ? JSON.stringify(specification) : null,
    [specification],
  )
  const savedSpecificationIsCurrent = specificationSignature !== null
    && specificationSignature === savedSpecificationSignature
  const treatmentSignature = useMemo(
    () => creativeTreatment ? JSON.stringify(creativeTreatment) : null,
    [creativeTreatment],
  )
  const savedTreatmentIsCurrent = treatmentSignature !== null
    && treatmentSignature === savedTreatmentSignature
  const treatmentIsStale = Boolean(
    creativeTreatment
    && specification
    && creativeTreatment.sourceSpecificationUpdatedAtUnixMs !== specification.metadata.updatedAtUnixMs,
  )
  const renderedSpecificationIsCurrent = specificationSignature !== null
    && specificationSignature === renderedSpecificationSignature
  const renderResultBelongsToCurrentProject = Boolean(
    project && renderResultProjectId === project.id,
  )

  useEffect(() => {
    return () => {
      imagePreviewUrlsRef.current.forEach((url) => URL.revokeObjectURL(url))
      storedImagePreviewUrlsRef.current.forEach((url) => URL.revokeObjectURL(url))
    }
  }, [])

  useEffect(() => {
    if (!desktop) return
    let active = true
    let stopListening: (() => void) | undefined
    void listen<MotionGraphicsRenderProgress>('motion-graphics-render-progress', (event) => {
      setRenderProgress(event.payload)
    }).then((stop) => {
      if (active) stopListening = stop
      else stop()
    }).catch((cause: unknown) => {
      if (active) setOperationError(cause instanceof Error ? cause.message : String(cause))
    })
    return () => {
      active = false
      stopListening?.()
    }
  }, [desktop])

  const setSelectedFiles = useCallback((selected: File[]) => {
    imagePreviewUrlsRef.current.forEach((url) => URL.revokeObjectURL(url))
    const previewUrls = selected.map((file) => URL.createObjectURL(file))
    imagePreviewUrlsRef.current = previewUrls
    setFiles(selected)
    setImagePreviewUrls(previewUrls)
  }, [])

  const replaceStoredImagePreviews = useCallback((urls: Record<string, string>) => {
    storedImagePreviewUrlsRef.current.forEach((url) => URL.revokeObjectURL(url))
    storedImagePreviewUrlsRef.current = Object.values(urls)
    setStoredImagePreviewUrls(urls)
  }, [])

  const restoreStoredImagePreviews = useCallback(async (
    projectId: number,
    value: ProductionSpecification,
  ) => {
    const sequence = ++imageRestoreSequence.current
    const urls: Record<string, string> = {}
    const failures: string[] = []
    for (const image of value.productImages) {
      try {
        const encoded = await readProductionSpecificationImage(projectId, image.id)
        if (encoded) urls[image.id] = createImagePreviewUrl(image.contentType, encoded)
      } catch (cause) {
        failures.push(`${image.fileName}: ${cause instanceof Error ? cause.message : String(cause)}`)
      }
    }
    if (sequence !== imageRestoreSequence.current) {
      Object.values(urls).forEach((url) => URL.revokeObjectURL(url))
      return { restored: 0, missing: value.productImages.length }
    }
    replaceStoredImagePreviews(urls)
    if (failures.length > 0) {
      throw new Error(`Could not restore some managed product images. ${failures.join(' ')}`)
    }
    return {
      restored: Object.keys(urls).length,
      missing: value.productImages.length - Object.keys(urls).length,
    }
  }, [replaceStoredImagePreviews])

  const imageUrlsById = useMemo(() => {
    const urls = { ...storedImagePreviewUrls }
    imageDrafts.forEach((draft, index) => {
      const selectedUrl = imagePreviewUrls[index]
      if (selectedUrl) urls[draft.reference.id] = selectedUrl
    })
    return urls
  }, [imageDrafts, imagePreviewUrls, storedImagePreviewUrls])

  const videoFormat = useMemo(() => makeVideoFormat(aspectRatio, duration), [aspectRatio, duration])
  const factsParse = useMemo(() => {
    try {
      return { facts: parseVerifiedSpecifications(factsText), error: null }
    } catch (cause) {
      return { facts: [], error: cause instanceof Error ? cause.message : String(cause) }
    }
  }, [factsText])

  const resetForm = useCallback(() => {
    setSpecification(null)
    setSavedSpecificationSignature(null)
    setCreativeTreatment(null)
    setSavedTreatmentSignature(null)
    setRenderedSpecificationSignature(null)
    setRenderResult(null)
    setRenderResultProjectId(null)
    setPreviewDiagnostics(null)
    setRenderRecoveryStatus('missing')
    setValidationStatus('not-validated')
    setImageDrafts([])
    setSelectedFiles([])
    replaceStoredImagePreviews({})
    setReselectedImageFiles({})
    setImageLoading(false)
    setProductName('')
    setCategory('')
    setDescription('')
    setFactsText('')
    setPrompt('')
    setObjectivesText('')
    setTargetAudience('')
    setAspectRatio('9:16')
    setDuration(15)
    setCalloutCount(2)
    setVisualDirectionDraft(DEFAULT_VISUAL_DIRECTION)
    setAutoVisualDirection(true)
    setNarrationInstruction('Optional narration; use only user-provided product facts.')
    setAudioLanguage('English')
    setMusicMood('Minimal electronic')
    setManualFrameOverrides({})
    setDurationDrafts({})
  }, [replaceStoredImagePreviews, setSelectedFiles])

  const applySpecification = useCallback((value: ProductionSpecification | null, persisted = false) => {
    setSpecification(value)
    setSavedSpecificationSignature(value && persisted ? JSON.stringify(value) : null)
    setCreativeTreatment(null)
    setSavedTreatmentSignature(null)
    setRenderedSpecificationSignature(null)
    setRenderResult(null)
    setRenderResultProjectId(null)
    setPreviewDiagnostics(null)
    setRenderRecoveryStatus('missing')
    setValidationStatus('not-validated')
    if (!value) {
      setImageDrafts([])
      setManualFrameOverrides({})
      setDurationDrafts({})
      return
    }
    setImageDrafts(restoreImageDrafts(value))
    setProductName(value.product.name)
    setCategory(value.product.category)
    setDescription(value.product.description)
    setFactsText(formatVerifiedSpecifications(value.product.verifiedSpecifications))
    setPrompt(value.userPrompt)
    setObjectivesText(value.productionObjectives.join('\n'))
    setTargetAudience(value.targetAudience)
    setAspectRatio(value.videoFormat.aspectRatio)
    setDuration(value.videoFormat.totalDurationSeconds)
    setVisualDirectionDraft(value.visualDirection)
    setAutoVisualDirection(false)
    setNarrationInstruction(value.audio.narrationInstruction)
    setAudioLanguage(value.audio.language)
    setMusicMood(value.audio.musicMood)
    setManualFrameOverrides(Object.fromEntries(
      value.storyboard.flatMap((scene, index) => {
        const frames = value.manualSceneFrames[index]
        return frames === null || frames === undefined ? [] : [[scene.id, frames]]
      }),
    ))
    setDurationDrafts({})
  }, [])

  const applyRestoredRender = useCallback((
    projectId: number,
    saved: ProductionSpecification,
    record: ProductionSpecificationRenderRecord | null,
  ) => {
    if (record && record.projectId !== projectId) {
      throw new Error('The saved MP4 render belongs to a different project and was not opened.')
    }
    if (!record) {
      setRenderResult(null)
      setRenderResultProjectId(null)
      setRenderedSpecificationSignature(null)
      setPreviewDiagnostics(null)
      setRenderRecoveryStatus('missing')
      return
    }
    if (record.specificationUpdatedAtUnixMs !== saved.metadata.updatedAtUnixMs) {
      setRenderResult(null)
      setRenderResultProjectId(null)
      setRenderedSpecificationSignature(null)
      setPreviewDiagnostics(null)
      setRenderRecoveryStatus('stale')
      return
    }
    setRenderResult(record.result)
    setRenderResultProjectId(projectId)
    setRenderedSpecificationSignature(JSON.stringify(saved))
    setPreviewDiagnostics(null)
    setRenderRecoveryStatus('available')
  }, [])

  useEffect(() => {
    if (!activeProjectId || !desktop) return
    let active = true
    const projectId = Number(activeProjectId)
    void Promise.allSettled([
      getProductionSpecification(projectId),
      getLatestProductionRender(projectId),
      getCreativeTreatment(projectId),
    ])
      .then(async ([savedResult, renderResultResult, treatmentResult]) => {
        if (!active) return
        if (savedResult.status === 'rejected') throw savedResult.reason
        setSelectedFiles([])
        replaceStoredImagePreviews({})
        setReselectedImageFiles({})
        const saved = savedResult.value
        if (!saved) {
          resetForm()
          return
        }
        applySpecification(saved, true)
        if (treatmentResult.status === 'fulfilled') {
          setCreativeTreatment(treatmentResult.value)
          setSavedTreatmentSignature(
            treatmentResult.value ? JSON.stringify(treatmentResult.value) : null,
          )
        } else {
          setOperationError(treatmentResult.reason instanceof Error
            ? treatmentResult.reason.message
            : String(treatmentResult.reason))
        }
        if (renderResultResult.status === 'fulfilled') {
          applyRestoredRender(projectId, saved, renderResultResult.value)
        } else {
          setRenderRecoveryStatus('error')
          setOperationError(renderResultResult.reason instanceof Error
            ? renderResultResult.reason.message
            : String(renderResultResult.reason))
        }
        try {
          await restoreStoredImagePreviews(projectId, saved)
        } catch (cause) {
          if (active) setOperationError(cause instanceof Error ? cause.message : String(cause))
        }
      })
      .catch((cause: unknown) => {
        if (active) {
          setRenderRecoveryStatus('error')
          setOperationError(cause instanceof Error ? cause.message : String(cause))
        }
      })
      .finally(() => {
        if (active) setLoadingSpecification(false)
      })
    return () => {
      active = false
      imageRestoreSequence.current += 1
    }
  }, [
    activeProjectId,
    applySpecification,
    applyRestoredRender,
    desktop,
    replaceStoredImagePreviews,
    resetForm,
    restoreStoredImagePreviews,
    setSelectedFiles,
  ])

  useEffect(() => {
    if (files.length === 0) return
    let active = true
    const sequence = ++imageSequence.current
    async function readFiles() {
      try {
        await Promise.resolve()
        if (!active || sequence !== imageSequence.current) return
        setImageLoading(true)
        const analyzed: SpecificationImageDraft[] = []
        for (const [index, file] of files.entries()) {
          analyzed.push(await analyzeImage(file, index, aspectRatio, calloutCount))
          if (!active || sequence !== imageSequence.current) return
          setImageDrafts([...analyzed])
        }
        setNotice('Image samples were analyzed locally. Original image files are not copied into project storage.')
      } catch (cause) {
        if (active && sequence === imageSequence.current) {
          setImageError(cause instanceof Error ? cause.message : String(cause))
        }
      } finally {
        if (active && sequence === imageSequence.current) setImageLoading(false)
      }
    }
    void readFiles()
    return () => {
      active = false
    }
  }, [aspectRatio, calloutCount, files])

  function updateSpecification(update: (current: ProductionSpecification) => ProductionSpecification) {
    setValidationStatus('not-validated')
    setSpecification((current) => current ? update(current) : current)
  }

  async function generateSpecification() {
    setOperationError(null)
    setNotice(null)
    if (!project) {
      setOperationError('Select an existing project first.')
      return
    }
    if (imageLoading) {
      setOperationError('Wait for local image analysis to finish.')
      return
    }
    if (factsParse.error) {
      setValidationStatus('invalid')
      setOperationError(factsParse.error)
      return
    }
    const request: GenerateSpecificationRequest = {
      projectId: project.id,
      projectName: project.name,
      product: {
        name: productName,
        category,
        description,
        verifiedSpecifications: factsParse.facts,
      },
      userPrompt: prompt,
      productionObjectives: objectivesText.split('\n').map((line) => line.trim()).filter(Boolean),
      targetAudience,
      videoFormat,
      visualDirection: autoVisualDirection ? null : visualDirectionDraft,
      productImages: imageDrafts.map((image) => image.reference),
      compositions: imageDrafts.map((image) => image.composition),
      audio: { narrationInstruction, language: audioLanguage, musicMood },
    }
    setGenerating(true)
    try {
      const generated = await generateLocalProductionSpecification(request)
      applySpecification(generated)
      setNotice('Production specification generated locally. No LLM, external service, or network request was used.')
    } catch (cause) {
      setOperationError(cause instanceof Error ? cause.message : String(cause))
    } finally {
      setGenerating(false)
    }
  }

  async function validateSpecification() {
    if (!specification) return
    if (factsParse.error) {
      setValidationStatus('invalid')
      setOperationError(factsParse.error)
      return
    }
    setValidating(true)
    setOperationError(null)
    try {
      await validateProductionSpecification(specification)
      setValidationStatus('valid')
      setNotice('Specification is valid. Scene frames exactly match the requested duration.')
    } catch (cause) {
      setValidationStatus('invalid')
      setOperationError(cause instanceof Error ? cause.message : String(cause))
    } finally {
      setValidating(false)
    }
  }

  async function saveSpecification() {
    if (!specification || !project) return
    if (factsParse.error) {
      setOperationError(factsParse.error)
      return
    }
    setSaving(true)
    setOperationError(null)
    try {
      const uploads: ProductionSpecificationImageUpload[] = []
      let totalUploadBytes = 0
      for (const image of specification.productImages) {
        const draftIndex = imageDrafts.findIndex((draft) => draft.reference.id === image.id)
        const file = reselectedImageFiles[image.id]
          ?? (draftIndex >= 0 ? files[draftIndex] : undefined)
        if (!file) continue
        if (file.type !== image.contentType || file.size > 25 * 1024 * 1024) {
          throw new Error(`“${file.name}” must match its image type and be no larger than 25 MB.`)
        }
        totalUploadBytes += file.size
        if (totalUploadBytes > 100 * 1024 * 1024) {
          throw new Error('Keep total production image uploads below 100 MB per save.')
        }
        uploads.push({
          imageId: image.id,
          contentType: image.contentType,
          base64Data: await readFileAsBase64(file),
        })
      }
      const saved = await saveProductionSpecification(project.id, specification, uploads)
      applySpecification(saved, true)
      const treatment = await getCreativeTreatment(project.id)
      setCreativeTreatment(treatment)
      setSavedTreatmentSignature(treatment ? JSON.stringify(treatment) : null)
      setNotice('Production specification saved to this project.')
    } catch (cause) {
      setOperationError(cause instanceof Error ? cause.message : String(cause))
    } finally {
      setSaving(false)
    }
  }

  async function createTreatmentFromSavedSpecification() {
    if (!project || !specification || !savedSpecificationIsCurrent) {
      setOperationError('Save the current Production Specification before creating its treatment.')
      return
    }
    setOperationError(null)
    setNotice(null)
    try {
      const treatment = await createCreativeTreatment(project.id)
      setCreativeTreatment(treatment)
      setSavedTreatmentSignature(null)
      setNotice('Manual Creative Treatment created from the saved specification. No AI generation was used.')
    } catch (cause) {
      setOperationError(cause instanceof Error ? cause.message : String(cause))
    }
  }

  async function saveTreatment() {
    if (!project || !creativeTreatment) return
    if (!savedSpecificationIsCurrent || treatmentIsStale) {
      setOperationError('Save the current Production Specification and refresh this treatment before saving.')
      return
    }
    setSavingTreatment(true)
    setOperationError(null)
    setNotice(null)
    try {
      const saved = await saveCreativeTreatment(project.id, creativeTreatment)
      setCreativeTreatment(saved)
      setSavedTreatmentSignature(JSON.stringify(saved))
      setNotice('Creative Treatment saved to this project.')
    } catch (cause) {
      setOperationError(cause instanceof Error ? cause.message : String(cause))
    } finally {
      setSavingTreatment(false)
    }
  }

  async function approveTreatment() {
    if (!project || !creativeTreatment) return
    if (!savedSpecificationIsCurrent || treatmentIsStale || !savedTreatmentIsCurrent) {
      setOperationError('Save the current Production Specification and Creative Treatment before approval.')
      return
    }
    setApprovingTreatment(true)
    setOperationError(null)
    setNotice(null)
    try {
      const result = await approveCreativeTreatment(project.id)
      applySpecification(result.specification, true)
      setCreativeTreatment(result.treatment)
      setSavedTreatmentSignature(JSON.stringify(result.treatment))
      setNotice('Creative Treatment approved and mapped into the saved Production Specification. Validate it before rendering.')
    } catch (cause) {
      setOperationError(cause instanceof Error ? cause.message : String(cause))
    } finally {
      setApprovingTreatment(false)
    }
  }

  async function reopenSpecification() {
    if (!project) return
    setLoadingSpecification(true)
    setRenderRecoveryStatus('loading')
    setOperationError(null)
    setSelectedFiles([])
    replaceStoredImagePreviews({})
    setReselectedImageFiles({})
    try {
      const saved = await getProductionSpecification(project.id)
      if (!saved) {
        setRenderResult(null)
        setRenderResultProjectId(null)
        setRenderedSpecificationSignature(null)
        setPreviewDiagnostics(null)
        setRenderRecoveryStatus('missing')
        setOperationError('This project has no saved production specification yet.')
      } else {
        applySpecification(saved, true)
        const [renderRecordResult, imageRestoreResult, treatmentResult] = await Promise.allSettled([
          getLatestProductionRender(project.id),
          restoreStoredImagePreviews(project.id, saved),
          getCreativeTreatment(project.id),
        ])
        if (treatmentResult.status === 'fulfilled') {
          setCreativeTreatment(treatmentResult.value)
          setSavedTreatmentSignature(
            treatmentResult.value ? JSON.stringify(treatmentResult.value) : null,
          )
        } else {
          setOperationError(treatmentResult.reason instanceof Error
            ? treatmentResult.reason.message
            : String(treatmentResult.reason))
        }
        if (renderRecordResult.status === 'fulfilled') {
          applyRestoredRender(project.id, saved, renderRecordResult.value)
        } else {
          setRenderRecoveryStatus('error')
          setOperationError(renderRecordResult.reason instanceof Error
            ? renderRecordResult.reason.message
            : String(renderRecordResult.reason))
        }
        if (imageRestoreResult.status === 'rejected') {
          setOperationError(imageRestoreResult.reason instanceof Error
            ? imageRestoreResult.reason.message
            : String(imageRestoreResult.reason))
          return
        }
        const restored = imageRestoreResult.value
        const missingMessage = restored.missing > 0
          ? ` ${restored.missing} source image${restored.missing === 1 ? ' is' : 's are'} missing; reselect to preview and save a managed copy.`
          : ''
        setNotice(`Saved production specification reopened. ${restored.restored} managed image preview${restored.restored === 1 ? '' : 's'} restored.${missingMessage}`)
      }
    } catch (cause) {
      setRenderRecoveryStatus('error')
      setOperationError(cause instanceof Error ? cause.message : String(cause))
    } finally {
      setLoadingSpecification(false)
    }
  }

  async function renderSpecification(renderer: ProductionRenderEngine = 'opuscar') {
    if (!specification || !project) return
    if (!savedSpecificationIsCurrent || validationStatus !== 'valid') {
      setOperationError('Save and validate the current production specification before rendering.')
      return
    }
    setRendering(true)
    setRenderProgress({
      phase: 'preparing',
      currentFrame: 0,
      totalFrames: specification.videoFormat.totalFrames,
      message: 'Preparing the saved production specification…',
    })
    setRenderResult(null)
    setRenderResultProjectId(null)
    setRenderedSpecificationSignature(null)
    setPreviewDiagnostics(null)
    setRenderRecoveryStatus('loading')
    setOperationError(null)
    setNotice(null)
    try {
      const result = await renderProductionSpecificationVideo(
        project.id,
        specification.metadata.updatedAtUnixMs,
        renderer,
        getCinematicRenderSettings(),
      )
      setRenderResult(result)
      setRenderResultProjectId(project.id)
      setRenderedSpecificationSignature(JSON.stringify(specification))
      setRenderRecoveryStatus('available')
      setNotice(renderer === 'opuscar'
        ? 'Lemo-Opuscar MP4 rendered and passed FFprobe and full-decode validation.'
        : 'Phase 6F fallback MP4 rendered and passed FFprobe and full-decode validation.')
    } catch (cause) {
      setRenderRecoveryStatus('error')
      setOperationError(cause instanceof Error ? cause.message : String(cause))
    } finally {
      setRendering(false)
    }
  }

  async function setSceneDuration(sceneId: string, seconds: number) {
    if (!specification || !Number.isFinite(seconds) || seconds <= 0) return
    const nextOverrides = {
      ...manualFrameOverrides,
      [sceneId]: Math.max(1, Math.round(seconds * specification.videoFormat.fps)),
    }
    const manualFrames = specification.storyboard.map((scene) => nextOverrides[scene.id] ?? null)
    try {
      const updated = await resequenceProductionSpecification(specification, manualFrames)
      setValidationStatus('not-validated')
      setManualFrameOverrides(nextOverrides)
      setSpecification(updated)
      setDurationDrafts((current) => {
        const next = { ...current }
        delete next[sceneId]
        return next
      })
      setOperationError(null)
    } catch (cause) {
      setOperationError(cause instanceof Error ? cause.message : String(cause))
    }
  }

  async function resetSceneDurations() {
    if (!specification) return
    try {
      const updated = await resequenceProductionSpecification(
        specification,
        specification.storyboard.map(() => null),
      )
      setValidationStatus('not-validated')
      setManualFrameOverrides({})
      setSpecification(updated)
      setOperationError(null)
    } catch (cause) {
      setOperationError(cause instanceof Error ? cause.message : String(cause))
    }
  }

  function updateCompositionCandidate(imageId: string, candidateId: string) {
    updateSpecification((current) => ({
      ...current,
      compositions: current.compositions.map((composition) => {
        if (composition.imageId !== imageId) return composition
        const candidate = composition.analysis.candidates.find((item) => item.id === candidateId)
        if (!candidate) return composition
        const callouts: ProductionCallout[] = candidate.callouts.map((placement, index) => {
          const previous = composition.callouts[index]
          return {
            ...placement,
            id: `${imageId}-${placement.id}`,
            imageId,
            text: previous?.text ?? `Detail ${index + 1}`,
            animation: previous?.animation ?? { style: 'fade-slide', startFrame: 0, endFrame: 1 },
          }
        })
        return {
          ...composition,
          selectedCandidateId: candidate.id,
          selectedTextPosition: candidate.textPosition,
          callouts,
        }
      }),
    }))
  }

  function updateCallout(imageId: string, calloutId: string, update: (callout: ProductionCallout) => ProductionCallout) {
    updateSpecification((current) => ({
      ...current,
      compositions: current.compositions.map((composition) => composition.imageId !== imageId
        ? composition
        : {
            ...composition,
            callouts: composition.callouts.map((callout) => callout.id === calloutId
              ? update(callout)
              : callout),
          }),
    }))
  }

  function updateCalloutPoint(
    imageId: string,
    callout: ProductionCallout,
    field: 'anchor' | 'label',
    axis: 'x' | 'y',
    percent: number,
    safeMargins: CompositionAnalysisResult['safeMargins'],
  ) {
    updateCallout(imageId, callout.id, (current) => {
      const minimum = field === 'label'
        ? axis === 'x' ? safeMargins.left : safeMargins.top
        : 0
      const maximum = field === 'label'
        ? 1
          - (axis === 'x' ? safeMargins.right : safeMargins.bottom)
          - (axis === 'x' ? current.label.width : current.label.height)
        : 1
      const value = Math.min(
        Math.max(minimum, maximum),
        Math.max(minimum, Number.isFinite(percent) ? percent / 100 : minimum),
      )
      const anchor = field === 'anchor'
        ? { ...current.anchor, [axis]: value }
        : current.anchor
      const label = field === 'label'
        ? { ...current.label, [axis]: value }
        : current.label
      return { ...current, anchor, label, ...normalizeCalloutGeometry(anchor, label) }
    })
  }

  const generationDisabled = !desktop
    || !project
    || generating
    || imageLoading
    || Boolean(imageError)
    || loadingSpecification
    || Boolean(factsParse.error)
    || imageDrafts.length === 0

  return (
    <div className="production-spec-page">
      <PageHeading
        eyebrow="LOCAL PRODUCTION PLANNING · PHASE 6C"
        title="Production specification"
        description="Turn supplied product facts and local image composition into a validated, editable production document."
        action={<Link className="button button-secondary" to="/production/motion-graphics">Open Motion Graphics</Link>}
      />

      {!desktop && (
        <div className="motion-graphics-error" role="status">
          The local generator and project persistence are available in the Lemo Studio desktop app.
        </div>
      )}
      {!projectsLoading && projects.length === 0 && (
        <div className="motion-graphics-empty">
          Create a project before drafting a production specification. <Link to="/projects/new">Create project</Link>
        </div>
      )}

      <section aria-labelledby="product-brief-heading" className="spec-workflow-section">
        <div className="spec-workflow-heading">
          <span>01</span>
          <div>
            <h2 id="product-brief-heading">Product Brief</h2>
            <p>Product facts, photos, format, duration, and creative intent.</p>
          </div>
        </div>
      <section className="motion-graphics-card spec-brief-card">
        <div className="motion-graphics-card-heading">
          <span className="settings-icon violet"><FileText size={18} /></span>
          <div>
            <h2>Production brief</h2>
            <p>All product claims and verified facts are supplied by you; the local generator creates only structural suggestions.</p>
          </div>
        </div>
        <div className="spec-toolbar">
          <label className="form-field">
            <span>Project</span>
            <select
              aria-label="Production specification project"
              disabled={projectsLoading || projects.length === 0}
              onChange={(event) => {
                const nextProjectId = event.target.value
                if (!nextProjectId) return
                setSpecification(null)
                setSavedSpecificationSignature(null)
                setRenderedSpecificationSignature(null)
                setRenderResult(null)
                setRenderResultProjectId(null)
                setPreviewDiagnostics(null)
                setRenderRecoveryStatus('loading')
                setValidationStatus('not-validated')
                setSelectedFiles([])
                replaceStoredImagePreviews({})
                setReselectedImageFiles({})
                setImageDrafts([])
                setImageLoading(false)
                setLoadingSpecification(true)
                setOperationError(null)
                setNotice(null)
                navigate(`/projects/${nextProjectId}/specification`)
              }}
              value={activeProjectId}
            >
              {projects.length === 0 && <option value="">No projects available</option>}
              {projects.map((item) => <option key={item.id} value={item.id}>{item.name}</option>)}
            </select>
          </label>
          <label className="form-field">
            <span>Aspect ratio</span>
            <select
              aria-label="Specification aspect ratio"
              disabled={Boolean(specification)}
              onChange={(event) => {
                setImageLoading(files.length > 0)
                setImageError(null)
                setImageDrafts([])
                setAspectRatio(event.target.value as MotionGraphicsAspectRatio)
              }}
              value={aspectRatio}
            >
              <option value="9:16">9:16 · 720 × 1280</option>
              <option value="16:9">16:9 · 1280 × 720</option>
              <option value="1:1">1:1 · 1080 × 1080</option>
            </select>
          </label>
          <label className="form-field">
            <span>Duration</span>
            <select
              aria-label="Specification duration"
              disabled={Boolean(specification)}
              onChange={(event) => setDuration(Number(event.target.value))}
              value={duration}
            >
              {[15, 30, 60].map((seconds) => <option key={seconds} value={seconds}>{seconds} seconds</option>)}
            </select>
          </label>
          <label className="form-field">
            <span>Composition callouts per photo</span>
            <input
              aria-label="Callout count per product image"
              disabled={Boolean(specification)}
              max={8}
              min={0}
              onChange={(event) => {
                setImageLoading(files.length > 0)
                setImageError(null)
                setImageDrafts([])
                setCalloutCount(Number(event.target.value))
              }}
              type="number"
              value={calloutCount}
            />
          </label>
        </div>
        {specification && (
          <div className="spec-editor-grid spec-audio-fields">
          </div>
        )}
        {!specification && <div className="spec-form-grid">
          <label className="form-field">
            <span>Product name</span>
            <input onChange={(event) => setProductName(event.target.value)} value={productName} />
          </label>
          <label className="form-field">
            <span>Category</span>
            <input onChange={(event) => setCategory(event.target.value)} value={category} />
          </label>
          <label className="form-field spec-span-all">
            <span>Product description</span>
            <textarea onChange={(event) => setDescription(event.target.value)} rows={2} value={description} />
          </label>
          <label className="form-field spec-span-all">
            <span>User-supplied verified specifications — one per line: Name | Value | Source</span>
            <textarea
              onChange={(event) => setFactsText(event.target.value)}
              placeholder="Example: Weight | 250 g | Product label or source URL"
              rows={3}
              value={factsText}
            />
            <small>The app records your supplied source but does not independently verify it.</small>
            {factsParse.error && <small className="spec-field-error" role="alert">{factsParse.error}</small>}
          </label>
          <label className="form-field spec-span-all">
            <span>Creative prompt</span>
            <textarea onChange={(event) => setPrompt(event.target.value)} rows={3} value={prompt} />
          </label>
          <label className="form-field">
            <span>Production objectives — one per line</span>
            <textarea onChange={(event) => setObjectivesText(event.target.value)} rows={3} value={objectivesText} />
          </label>
          <label className="form-field">
            <span>Target audience</span>
            <textarea onChange={(event) => setTargetAudience(event.target.value)} rows={3} value={targetAudience} />
          </label>
          <label className="form-field">
            <span>Product images (local analysis only; up to {MAX_UI_IMAGES})</span>
            <input
              accept="image/jpeg,image/png,image/webp"
              aria-label="Choose product images for the production specification"
              disabled={!desktop || Boolean(specification)}
              multiple
              onChange={(event) => {
                const selected = Array.from(event.currentTarget.files ?? [])
                if (selected.length > MAX_UI_IMAGES) {
                  setImageError(`Select no more than ${MAX_UI_IMAGES} images at once.`)
                  event.currentTarget.value = ''
                  return
                }
                setSelectedFiles(selected)
                replaceStoredImagePreviews({})
                setReselectedImageFiles({})
                setImageLoading(selected.length > 0)
                setImageError(null)
                setImageDrafts([])
                setSpecification(null)
                setSavedSpecificationSignature(null)
                setRenderedSpecificationSignature(null)
                setRenderResult(null)
                setRenderResultProjectId(null)
                setPreviewDiagnostics(null)
                setRenderRecoveryStatus('missing')
                setValidationStatus('not-validated')
                setNotice(null)
                setOperationError(null)
                event.currentTarget.value = ''
              }}
              type="file"
            />
          </label>
        </div>}
        {specification && (
          <>
            <div className="spec-image-list" aria-label="Product image references">
              {specification.productImages.map((image) => (
                <span key={image.id}>
                  <ImagePlus size={14} /> {image.fileName} · {image.width} × {image.height} · project copy saved with the specification
                </span>
              ))}
            </div>
            <p className="smart-local-note">
              Image copies are stored in project-managed files, not SQLite. When a copy is missing, use Reselect Image in the preview and save again to restore it.
            </p>
          </>
        )}
        {files.length > 0 && (
          <div aria-busy={imageLoading} className="motion-graphics-progress" role="status">
            {imageLoading
              ? `Analyzing ${files.length} selected image${files.length === 1 ? '' : 's'} locally…`
              : imageDrafts.length === files.length
                ? `${imageDrafts.length} image${imageDrafts.length === 1 ? '' : 's'} loaded and ready for local generation.`
                : `${files.length} image${files.length === 1 ? '' : 's'} selected.`}
          </div>
        )}
        {imageError && <div className="motion-graphics-error" role="alert">{imageError}</div>}
        {files.length > 0 && (
          <div aria-label="Selected product image previews" className="spec-selected-image-list">
            {files.map((file, index) => {
              const reference = imageDrafts[index]?.reference
              return (
                <article className="spec-selected-image" key={`${file.name}-${file.lastModified}-${index}`}>
                  {imagePreviewUrls[index] && <img alt={`${file.name} preview`} src={imagePreviewUrls[index]} />}
                  <div>
                    <strong>{file.name}</strong>
                    <small>{reference ? `${reference.width} × ${reference.height} · analyzed` : `${(file.size / (1024 * 1024)).toFixed(2)} MB`}</small>
                  </div>
                </article>
              )
            })}
          </div>
        )}
        {specification && (
          <div className="spec-actions">
            <button className="button button-secondary" disabled={loadingSpecification} onClick={() => void reopenSpecification()} type="button">
              Reopen saved version
            </button>
            <button className="button button-secondary" onClick={resetForm} type="button">New draft</button>
          </div>
        )}
        {!specification && (
          <div className="motion-graphics-actions">
            <button
              className="button button-primary"
              disabled={generationDisabled}
              onClick={() => void generateSpecification()}
              type="button"
            >
              <Sparkles size={14} /> {generating ? 'Building locally…' : 'Generate local specification'}
            </button>
            <span>No LLM provider or external request is used.</span>
          </div>
        )}
      </section>
      </section>

      {!specification && (
        <section aria-labelledby="draft-plan-heading" className="spec-workflow-section">
          <div className="spec-workflow-heading">
            <span>02</span>
            <div>
              <h2 id="draft-plan-heading">AI Production Plan</h2>
              <p>Set the visual direction and audio guidance for the local draft.</p>
            </div>
          </div>
          <section className="motion-graphics-card">
            <div className="spec-visual-direction-section">
              <label className="form-field spec-auto-direction">
                <span>Visual Director</span>
                <input
                  checked={autoVisualDirection}
                  onChange={(event) => setAutoVisualDirection(event.target.checked)}
                  type="checkbox"
                />
                <small>Local keyword rules choose a starting direction from your prompt and category; no AI model or network is used.</small>
              </label>
              <VisualDirectionFields
                disabled={autoVisualDirection}
                onChange={setVisualDirectionDraft}
                value={visualDirectionDraft}
              />
            </div>
            <div className="spec-form-grid spec-audio-fields">
              <label className="form-field">
                <span>Narration instruction</span>
                <input onChange={(event) => setNarrationInstruction(event.target.value)} value={narrationInstruction} />
              </label>
              <label className="form-field">
                <span>Narration language</span>
                <input onChange={(event) => setAudioLanguage(event.target.value)} value={audioLanguage} />
              </label>
              <label className="form-field">
                <span>Music mood</span>
                <input onChange={(event) => setMusicMood(event.target.value)} value={musicMood} />
              </label>
            </div>
          </section>
        </section>
      )}

      {specification && (
        <>
          <section aria-labelledby="production-plan-heading" className="spec-workflow-section">
            <div className="spec-workflow-heading">
              <span>02</span>
              <div>
                <h2 id="production-plan-heading">AI Production Plan</h2>
                <p>Review and refine the locally generated storyboard, visual direction, composition, and timing.</p>
              </div>
            </div>
          <section className="motion-graphics-card">
            <div className="motion-graphics-card-heading">
              <span className="settings-icon"><ShieldCheck size={18} /></span>
              <div>
                <h2>Editable production specification · schema v{specification.schemaVersion}</h2>
                <p>{specification.videoFormat.width} × {specification.videoFormat.height} · {specification.videoFormat.fps} FPS · {specification.videoFormat.totalDurationSeconds}s · {specification.timeline.totalFrames} frames</p>
              </div>
            </div>
            <div className="spec-editor-grid">
              <label className="form-field">
                <span>Product name</span>
                <input onChange={(event) => {
                  setProductName(event.target.value)
                  updateSpecification((current) => ({ ...current, product: { ...current.product, name: event.target.value } }))
                }} value={specification.product.name} />
              </label>
              <label className="form-field">
                <span>Category</span>
                <input onChange={(event) => {
                  setCategory(event.target.value)
                  updateSpecification((current) => ({ ...current, product: { ...current.product, category: event.target.value } }))
                }} value={specification.product.category} />
              </label>
              <label className="form-field spec-span-all">
                <span>Product description</span>
                <textarea onChange={(event) => {
                  setDescription(event.target.value)
                  updateSpecification((current) => ({ ...current, product: { ...current.product, description: event.target.value } }))
                }} rows={2} value={specification.product.description} />
              </label>
              <label className="form-field spec-span-all">
                <span>Verified specifications — user-supplied sources</span>
                <textarea onChange={(event) => {
                  setFactsText(event.target.value)
                  try {
                    const verifiedSpecifications = parseVerifiedSpecifications(event.target.value)
                    updateSpecification((current) => ({
                      ...current,
                      product: { ...current.product, verifiedSpecifications },
                    }))
                  } catch {
                    setOperationError('Complete each verified specification as Name | Value | Source.')
                  }
                }} rows={3} value={factsText} />
                {factsParse.error && <small className="spec-field-error" role="alert">{factsParse.error}</small>}
              </label>
              <label className="form-field spec-span-all">
                <span>Creative prompt</span>
                <textarea onChange={(event) => {
                  setPrompt(event.target.value)
                  updateSpecification((current) => ({ ...current, userPrompt: event.target.value }))
                }} rows={3} value={specification.userPrompt} />
              </label>
              <label className="form-field">
                <span>Production objectives</span>
                <textarea onChange={(event) => {
                  const objectives = event.target.value.split('\n').map((line) => line.trim()).filter(Boolean)
                  setObjectivesText(event.target.value)
                  updateSpecification((current) => ({ ...current, productionObjectives: objectives }))
                }} rows={3} value={objectivesText} />
              </label>
              <label className="form-field">
                <span>Target audience</span>
                <textarea onChange={(event) => {
                  setTargetAudience(event.target.value)
                  updateSpecification((current) => ({ ...current, targetAudience: event.target.value }))
                }} rows={3} value={specification.targetAudience} />
              </label>
              <label className="form-field">
                <span>Narration instruction</span>
                <input onChange={(event) => {
                  setNarrationInstruction(event.target.value)
                  updateSpecification((current) => ({
                    ...current,
                    audio: { ...current.audio, narrationInstruction: event.target.value },
                  }))
                }} value={specification.audio.narrationInstruction} />
              </label>
              <label className="form-field">
                <span>Music mood</span>
                <input onChange={(event) => {
                  setMusicMood(event.target.value)
                  updateSpecification((current) => ({
                    ...current,
                    audio: { ...current.audio, musicMood: event.target.value },
                  }))
                }} value={specification.audio.musicMood} />
              </label>
              <label className="form-field">
                <span>Narration language</span>
                <input onChange={(event) => {
                  setAudioLanguage(event.target.value)
                  updateSpecification((current) => ({
                    ...current,
                    audio: { ...current.audio, language: event.target.value },
                  }))
                }} value={specification.audio.language} />
              </label>
            </div>
          </section>

          <section aria-label="Visual Direction" className="motion-graphics-card spec-visual-direction-card">
            <div className="motion-graphics-card-heading">
              <span className="settings-icon violet"><Sparkles size={18} /></span>
              <div>
                <h2>Visual Direction</h2>
                <p>Edit the palette, typography, camera, transitions, animation preset, lighting, and contrast for this specification.</p>
              </div>
            </div>
            <VisualDirectionFields
              onChange={(visualDirection) => {
                setVisualDirectionDraft(visualDirection)
                updateSpecification((current) => ({ ...current, visualDirection }))
              }}
              value={specification.visualDirection}
            />
          </section>

          <section className="motion-graphics-card">
            <div className="motion-graphics-card-heading">
              <span className="settings-icon violet"><ImagePlus size={18} /></span>
              <div>
                <h2>Composition and callouts</h2>
                <p>Candidate geometry is the Phase 6B heuristic output; positions remain normalized and editable.</p>
              </div>
            </div>
            <div className="spec-composition-list">
              {specification.compositions.map((composition) => (
                <article className="spec-composition" key={composition.imageId}>
                  <h3>{specification.productImages.find((image) => image.id === composition.imageId)?.fileName ?? composition.imageId}</h3>
                  <label className="form-field">
                    <span>Selected layout</span>
                    <select
                      onChange={(event) => updateCompositionCandidate(composition.imageId, event.target.value)}
                      value={composition.selectedCandidateId}
                    >
                      {composition.analysis.candidates.map((candidate) => (
                        <option key={candidate.id} value={candidate.id}>{candidate.name} · score {candidate.score.toFixed(2)}</option>
                      ))}
                    </select>
                  </label>
                  {composition.callouts.map((callout, index) => (
                    <div className="spec-callout" key={callout.id}>
                      <h4>Callout {index + 1} · {callout.id}</h4>
                      <label className="form-field">
                        <span>Label text</span>
                        <input
                          onChange={(event) => updateCallout(composition.imageId, callout.id, (value) => ({ ...value, text: event.target.value }))}
                          value={callout.text}
                        />
                      </label>
                    </div>
                  ))}
                </article>
              ))}
            </div>
          </section>

          <section className="motion-graphics-card spec-storyboard-card">
            <div className="motion-graphics-card-heading">
              <span className="settings-icon"><FileText size={18} /></span>
              <div>
                <h2>Storyboard and smart timeline</h2>
                <p>{specification.timeline.scenes.length} scenes · {specification.videoFormat.totalDurationSeconds} seconds. Descriptions are suggestions unless edited.</p>
              </div>
            </div>
            <div className="spec-scene-list">
              {specification.storyboard.map((scene, index) => (
                <article className="spec-scene" key={scene.id}>
                  <div className="spec-scene-heading">
                    <span>Scene {index + 1} · {scene.phase}</span>
                    <small>{scene.descriptionOrigin === 'user-edited' ? 'Edited by you' : 'Suggested'}</small>
                  </div>
                  <div className="spec-scene-fields">
                    <label className="form-field">
                      <span>Title</span>
                      <input onChange={(event) => updateSpecification((current) => ({
                        ...current,
                        storyboard: current.storyboard.map((item) => item.id === scene.id
                          ? { ...item, title: event.target.value }
                          : item),
                      }))} value={scene.title} />
                    </label>
                    <label className="form-field">
                      <span>Transition</span>
                      <input onChange={(event) => updateSpecification((current) => ({
                        ...current,
                        storyboard: current.storyboard.map((item) => item.id === scene.id
                          ? { ...item, transition: event.target.value }
                          : item),
                      }))} value={scene.transition} />
                    </label>
                  </div>
                  <label className="form-field">
                    <span>Scene description</span>
                    <textarea onChange={(event) => updateSpecification((current) => ({
                      ...current,
                      storyboard: current.storyboard.map((item) => item.id === scene.id
                        ? { ...item, description: event.target.value, descriptionOrigin: 'user-edited' }
                        : item),
                    }))} rows={2} value={scene.description} />
                  </label>
                  <small>Image reference: {specification.productImages.find((image) => image.id === scene.imageId)?.fileName ?? scene.imageId}</small>
                </article>
              ))}
            </div>
          </section>

          <details className="motion-graphics-card spec-advanced-settings">
            <summary>
              <strong>Advanced Settings</strong>
              <span>Normalized coordinates, entrance frame ranges, and manual scene timing.</span>
            </summary>
            <div className="spec-advanced-body">
              <button className="button button-secondary" onClick={() => void resetSceneDurations()} type="button">
                Reset automatic scene timing
              </button>
              <p className="smart-local-note">
                Frame ranges are half-open: start is the first entrance frame; end is the first fully revealed frame and is not included in the entrance.
              </p>
              {specification.compositions.map((composition) => (
                <article className="spec-composition" key={composition.imageId}>
                  <h3>{specification.productImages.find((image) => image.id === composition.imageId)?.fileName ?? composition.imageId} · normalized layout</h3>
                  <div className="spec-coordinate-row">
                    {(['x', 'y'] as const).map((axis) => (
                      <label className="form-field" key={axis}>
                        <span>Supporting text {axis.toUpperCase()} %</span>
                        <input
                          max={100}
                          min={0}
                          onChange={(event) => {
                            const position = composition.selectedTextPosition
                            const max = 1 - (axis === 'x' ? position.width : position.height)
                            const value = clamp(Number(event.target.value) / 100, max)
                            updateSpecification((current) => ({
                              ...current,
                              compositions: current.compositions.map((item) => item.imageId === composition.imageId
                                ? { ...item, selectedTextPosition: { ...item.selectedTextPosition, [axis]: value } }
                                : item),
                            }))
                          }}
                          type="number"
                          value={(composition.selectedTextPosition[axis] * 100).toFixed(1)}
                        />
                      </label>
                    ))}
                  </div>
                  {composition.callouts.map((callout, index) => (
                    <div className="spec-callout" key={callout.id}>
                      <h4>Callout {index + 1} geometry</h4>
                      <div className="spec-coordinate-row">
                        {([
                          ['Anchor X %', 'anchor', 'x', callout.anchor.x],
                          ['Anchor Y %', 'anchor', 'y', callout.anchor.y],
                          ['Label X %', 'label', 'x', callout.label.x],
                          ['Label Y %', 'label', 'y', callout.label.y],
                        ] as const).map(([label, field, axis, value]) => {
                          const minimum = field === 'label'
                            ? axis === 'x'
                              ? composition.analysis.safeMargins.left
                              : composition.analysis.safeMargins.top
                            : 0
                          const maximum = field === 'label'
                            ? Math.max(
                                minimum,
                                1
                                  - (axis === 'x'
                                    ? composition.analysis.safeMargins.right
                                    : composition.analysis.safeMargins.bottom)
                                  - (axis === 'x' ? callout.label.width : callout.label.height),
                              )
                            : 1
                          return (
                            <label className="form-field" key={label}>
                              <span>{label}</span>
                              <input
                                max={maximum * 100}
                                min={minimum * 100}
                                onChange={(event) => updateCalloutPoint(
                                  composition.imageId,
                                  callout,
                                  field,
                                  axis,
                                  Number(event.target.value),
                                  composition.analysis.safeMargins,
                                )}
                                type="number"
                                value={(value * 100).toFixed(1)}
                              />
                            </label>
                          )
                        })}
                      </div>
                      <small>
                        Entrance frames [{callout.animation.startFrame}, {callout.animation.endFrame}) · {callout.animation.endFrame - callout.animation.startFrame} frames · {callout.animation.style}
                      </small>
                    </div>
                  ))}
                </article>
              ))}
              <div className="spec-scene-list">
                {specification.storyboard.map((scene, index) => (
                  <article className="spec-scene" key={scene.id}>
                    <div className="spec-scene-heading">
                      <span>Scene {index + 1} · frames [{scene.startFrame}, {scene.endFrame})</span>
                      <small>{scene.durationFrames} frames · {scene.durationSeconds.toFixed(2)}s</small>
                    </div>
                    <label className="form-field">
                      <span>Scene duration (seconds)</span>
                      <input
                        min={1 / specification.videoFormat.fps}
                        onBlur={() => {
                          const draft = durationDrafts[scene.id]
                          if (draft && Number.isFinite(Number(draft))) {
                            void setSceneDuration(scene.id, Number(draft))
                          }
                        }}
                        onChange={(event) => setDurationDrafts((current) => ({
                          ...current,
                          [scene.id]: event.target.value,
                        }))}
                        step={1 / specification.videoFormat.fps}
                        type="number"
                        value={durationDrafts[scene.id] ?? scene.durationSeconds}
                      />
                    </label>
                  </article>
                ))}
              </div>
            </div>
          </details>

          </section>

          <section aria-labelledby="creative-treatment-workflow-heading" className="spec-workflow-section">
            <div className="spec-workflow-heading">
              <span>03</span>
              <div>
                <h2 id="creative-treatment-workflow-heading">Creative Treatment</h2>
                <p>Persisted shot-list contract and review handoff. This milestone does not provide an AI Director or image generation.</p>
              </div>
            </div>
            {creativeTreatment ? (
              <CreativeTreatmentEditor
                approving={approvingTreatment}
                images={specification.productImages}
                onApprove={() => void approveTreatment()}
                onChange={(next) => {
                  setCreativeTreatment(next)
                  setSavedTreatmentSignature(null)
                }}
                onRefresh={() => void createTreatmentFromSavedSpecification()}
                onSave={() => void saveTreatment()}
                saved={savedTreatmentIsCurrent}
                saving={savingTreatment}
                stale={!savedSpecificationIsCurrent || treatmentIsStale}
                treatment={creativeTreatment}
              />
            ) : (
              <section className="motion-graphics-card">
                <p>A manual treatment can be started from the saved storyboard, image references, and frame timing.</p>
                <button
                  className="button button-secondary"
                  disabled={!savedSpecificationIsCurrent || loadingSpecification}
                  onClick={() => void createTreatmentFromSavedSpecification()}
                  type="button"
                >
                  <ShieldCheck size={14} /> Create manual treatment from saved specification
                </button>
              </section>
            )}
          </section>

          <section aria-labelledby="review-approval-heading" className="spec-workflow-section">
            <div className="spec-workflow-heading">
              <span>04</span>
              <div>
                <h2 id="review-approval-heading">Review &amp; Approval</h2>
                <p>Preview the full timeline, validate the plan, and save it to the project.</p>
              </div>
            </div>
            <CalloutPreviewPlayer
              imageUrls={imageUrlsById}
              onImageReselected={(imageId, file) => {
                setReselectedImageFiles((current) => ({ ...current, [imageId]: file }))
              }}
              specification={specification}
            />
          <section className="motion-graphics-card spec-summary-card">
            <h2>Provenance and render plan</h2>
            <p><strong>Generator:</strong> {specification.metadata.generationSource === 'local'
              ? 'Deterministic local generator'
              : specification.metadata.generationSource === 'affiliate-workflow-adapter'
                ? 'Affiliate Workflow adapter'
                : `Provider contract: ${specification.metadata.providerId ?? 'unknown'}`}</p>
            <p>{specification.generatedSuggestions.join(' ')}</p>
            <p><strong>Render target:</strong> {specification.renderSettings.container.toUpperCase()} · {specification.renderSettings.videoCodec.toUpperCase()} · {specification.videoFormat.width} × {specification.videoFormat.height} · {specification.videoFormat.fps} FPS</p>
            <p className="smart-local-note">The saved specification and project-managed images feed the existing local renderer. No narration or audio is generated.</p>
            <ul>{specification.qualityControl.map((item) => <li key={item}>{item}</li>)}</ul>
            <p className={`spec-validation-status spec-validation-${validationStatus}`} role="status">
              {validationStatus === 'valid'
                ? savedSpecificationIsCurrent
                  ? 'Validation passed · current saved version is ready to render'
                  : 'Validation passed · save this version before rendering'
                : validationStatus === 'invalid'
                  ? 'Validation required · resolve the reported issue'
                  : 'Not validated · review the plan before approval'}
            </p>
            <details>
              <summary>View structured JSON</summary>
              <pre className="spec-json">{JSON.stringify(specification, null, 2)}</pre>
            </details>
            {rendering && renderProgress && (
              <div aria-busy="true" className="motion-graphics-progress" role="status">
                {renderProgress.message}
                {renderProgress.totalFrames > 0
                  ? ` · ${renderProgress.currentFrame} / ${renderProgress.totalFrames} frames`
                  : ''}
              </div>
            )}
            {renderRecoveryStatus === 'loading' && (
              <p className="motion-graphics-progress" role="status">Checking for a saved MP4 render for this project…</p>
            )}
            {renderRecoveryStatus === 'missing' && (
              <p className="motion-graphics-empty" role="status">No valid saved MP4 render is available for this project.</p>
            )}
            {renderRecoveryStatus === 'stale' && (
              <p className="motion-graphics-empty" role="status">A saved render exists for this project, but it belongs to a different saved specification version.</p>
            )}
            {renderRecoveryStatus === 'error' && (
              <p className="motion-graphics-error" role="alert">The saved MP4 render could not be restored safely.</p>
            )}
            {renderRecoveryStatus === 'available' && renderResultBelongsToCurrentProject
              && renderResult && !renderedSpecificationIsCurrent && (
              <p className="motion-graphics-empty" role="status">The saved render does not match the current unsaved specification edits.</p>
            )}
            {renderResultBelongsToCurrentProject && renderResult && renderedSpecificationIsCurrent && (
              <div className="motion-graphics-output">
                <h2>Rendered MP4 preview</h2>
                <video
                  aria-label="Rendered production specification MP4"
                  className="motion-graphics-video"
                  controls
                  preload="metadata"
                  onError={(event) => {
                    const video = event.currentTarget
                    const code = video.error?.code ?? 0
                    const diagnostics: ProductionPreviewDiagnostics = {
                      outputPath: renderResult.outputPath,
                      code,
                      name: mediaErrorNames[code] ?? (code ? 'MEDIA_ERR_UNKNOWN' : 'MEDIA_STATE_SNAPSHOT'),
                      message: video.error?.message || 'The WebView did not provide a MediaError message.',
                      source: video.currentSrc || video.src,
                      networkState: video.networkState,
                      readyState: video.readyState,
                      mp4Support: video.canPlayType('video/mp4'),
                      h264Support: video.canPlayType('video/mp4; codecs="avc1.64001f"'),
                      aacSupport: video.canPlayType('audio/mp4; codecs="mp4a.40.2"'),
                    }
                    console.error('[production-preview] media playback failed', diagnostics)
                    setPreviewDiagnostics(diagnostics)
                  }}
                  src={convertFileSrc(renderResult.outputPath)}
                />
                {previewDiagnostics && (
                  <details open>
                    <summary>Playback diagnostics</summary>
                    <pre className="spec-json" role="alert">{JSON.stringify(previewDiagnostics, null, 2)}</pre>
                  </details>
                )}
                <div className="motion-graphics-output-details">
                  <strong>{renderResult.width} × {renderResult.height} · {renderResult.fps} FPS · {renderResult.durationSeconds}s · {renderResult.codec.toUpperCase()}</strong>
                  <code>{renderResult.outputPath}</code>
                </div>
              </div>
            )}
          </section>
          <div className="spec-actions spec-footer-actions">
            <button className="button button-secondary" disabled={validating || Boolean(factsParse.error)} onClick={() => void validateSpecification()} type="button">
              <Check size={14} /> {validating ? 'Validating…' : 'Validate specification'}
            </button>
            <button className="button button-secondary" disabled={saving || loadingSpecification || rendering || Boolean(factsParse.error)} onClick={() => void saveSpecification()} type="button">
              <Save size={14} /> {saving ? 'Saving…' : 'Save to project'}
            </button>
            <button
              className="button button-primary"
              disabled={!desktop || !project || !savedSpecificationIsCurrent || validationStatus !== 'valid' || saving || loadingSpecification || rendering || Boolean(factsParse.error)}
              onClick={() => void renderSpecification('opuscar')}
              type="button"
            >
              <Clapperboard size={14} /> {rendering ? 'Rendering…' : 'Render MP4 · Lemo-Opuscar'}
            </button>
            <button
              className="button button-secondary"
              disabled={!desktop || !project || !savedSpecificationIsCurrent || validationStatus !== 'valid' || saving || loadingSpecification || rendering || Boolean(factsParse.error)}
              onClick={() => void renderSpecification('phase6f-fallback')}
              type="button"
            >
              {rendering ? 'Rendering…' : 'Phase 6F fallback'}
            </button>
          </div>
          </section>
        </>
      )}
      {loadingSpecification && <div className="motion-graphics-progress" role="status">Loading the project specification…</div>}
      {operationError && <div className="motion-graphics-error" role="alert">{operationError}</div>}
      {notice && <div className="spec-success" role="status">{notice}</div>}
    </div>
  )
}
