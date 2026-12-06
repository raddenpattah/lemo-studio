import { convertFileSrc, isTauri } from '@tauri-apps/api/core'
import { listen } from '@tauri-apps/api/event'
import {
  ArrowDown,
  ArrowLeft,
  ArrowRight,
  ArrowUp,
  BadgePercent,
  Check,
  Clapperboard,
  Clock3,
  FileImage,
  ImagePlus,
  Mic2,
  Music2,
  Plus,
  RefreshCw,
  Save,
  Scissors,
  Sparkles,
  Trash2,
  Upload,
  X,
} from 'lucide-react'
import { useCallback, useEffect, useMemo, useRef, useState, type ChangeEvent } from 'react'
import { Link, useNavigate, useParams } from 'react-router-dom'
import { useProjects } from '../context/useProjects'
import { generateDemoScript, generateDemoStoryboard } from '../lib/affiliateGenerator'
import {
  generateBriefWithGemini,
  generateNarrationSpeech,
  generateScriptWithGemini,
  generateStoryboardWithGemini,
  getTtsVoice,
  hasSavedTtsVoice,
  hasGeminiApiKey,
  saveTtsVoice,
  suggestTtsVoice,
  ttsVoiceOptions,
} from '../lib/geminiDirector'
import { analyzeComposition, buildSmartTimeline, type CompositionAnalysisRequest } from '../lib/motionGraphics'
import { MOTION_MODES, isMotionMode } from '../lib/motionModes'
import {
  isCutoutFileName,
  removePhotoBackground,
  type PhotoBackgroundSource,
} from '../lib/backgroundRemoval'
import {
  adaptAffiliateWorkflowToProductionSpecification,
  createAffiliateSpecificationRequest,
  createAffiliateTimelineRequest,
  extractAffiliatePhotoBase64,
} from '../lib/affiliateProductionAdapter'
import {
  getCinematicRenderSettings,
  getLatestAffiliateRender,
  openAffiliateRenderFolder,
  renderAffiliateVideo,
  type AffiliateRenderProgress,
  type AffiliateRenderResult,
} from '../lib/cinematicRenderer'
import {
  getAffiliateWorkflow,
  readAffiliatePhoto,
  saveAffiliateWorkflow,
} from '../lib/affiliateStore'
import {
  generateLocalProductionSpecification,
  getProductionSpecification,
  saveProductionSpecification,
  validateProductionSpecification,
  type ProductionSpecificationImageUpload,
  type SpecificationImageDraft,
} from '../lib/productionSpecification'
import {
  affiliateStages,
  emptyAffiliateWorkflow,
  type AdScript,
  type AffiliateAudioAsset,
  type AffiliateAudioKind,
  type AffiliateStage,
  type AffiliateWorkflow,
  type AffiliateWorkflowStep,
  type CameraMovement,
  type NewAffiliateAudioUpload,
  type NewProductPhoto,
  type ProductBrief,
  type ProductPhoto,
  type SceneTransition,
  type StoryboardScene,
  type SceneStyle,
} from '../types/affiliate'
import type { NewProject } from '../types/project'
import { PageHeading } from '../components/PageHeading'
import { StatusNotice } from '../components/StatusNotice'

const browserOnlyMessage = 'Affiliate projects can be saved when Lemo Studio is running as a desktop app.'
const maxPhotos = 10
const maxPhotoSize = 8 * 1024 * 1024
const maxAudioSize = 50 * 1024 * 1024
const audioAccept = '.wav,.mp3,.m4a,.aac,audio/wav,audio/mpeg,audio/mp4,audio/aac'
const mediaErrorNames: Record<number, string> = {
  1: 'MEDIA_ERR_ABORTED',
  2: 'MEDIA_ERR_NETWORK',
  3: 'MEDIA_ERR_DECODE',
  4: 'MEDIA_ERR_SRC_NOT_SUPPORTED',
}

interface PreviewDiagnostics {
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

const scriptFields: { key: keyof AdScript; label: string; hint: string }[] = [
  { key: 'hook', label: 'Hook', hint: 'An opening based only on the information you supplied.' },
  { key: 'productIntroduction', label: 'Product introduction', hint: 'Introduce the product without adding unsupported claims.' },
  { key: 'mainBenefits', label: 'Main benefits', hint: 'Uses only the features or benefits in your brief.' },
  { key: 'supportingInformation', label: 'Supporting information', hint: 'Price or neutral wording when details are not provided.' },
  { key: 'closingCta', label: 'Closing CTA', hint: 'Your call to action, or a neutral invitation.' },
  { key: 'narration', label: 'Narration', hint: 'A complete, editable voice-over draft.' },
]

const sceneFieldLabels: { key: 'visualDescription' | 'onScreenText' | 'narration'; label: string }[] = [
  { key: 'visualDescription', label: 'Visual description' },
  { key: 'onScreenText', label: 'On-screen text' },
  { key: 'narration', label: 'Narration' },
]

function photoContentType(file: File): string | null {
  const extension = file.name.split('.').pop()?.toLowerCase()
  const expected = extension === 'jpg' || extension === 'jpeg'
    ? 'image/jpeg'
    : extension === 'png'
      ? 'image/png'
      : extension === 'webp'
        ? 'image/webp'
        : null
  if (!expected || (file.type && file.type !== expected)) return null
  return expected
}

function audioContentType(file: File): AffiliateAudioAsset['contentType'] | null {
  const extension = file.name.split('.').pop()?.toLowerCase()
  const types = {
    wav: { contentType: 'audio/wav', aliases: ['audio/wav', 'audio/x-wav', 'audio/wave'] },
    mp3: { contentType: 'audio/mpeg', aliases: ['audio/mpeg', 'audio/mp3', 'audio/x-mpeg'] },
    m4a: { contentType: 'audio/mp4', aliases: ['audio/mp4', 'audio/x-m4a'] },
    aac: { contentType: 'audio/aac', aliases: ['audio/aac', 'audio/x-aac'] },
  } as const
  if (!extension || !(extension in types)) return null
  const selected = types[extension as keyof typeof types]
  if (file.type && !selected.aliases.some((alias) => alias === file.type)) return null
  return selected.contentType
}

function fileAsBase64(file: File): Promise<string> {
  return new Promise((resolve, reject) => {
    const reader = new FileReader()
    reader.onload = () => {
      const result = reader.result
      if (typeof result !== 'string' || !result.includes(',')) {
        reject(new Error(`Could not read “${file.name}”.`))
        return
      }
      resolve(result.slice(result.indexOf(',') + 1))
    }
    reader.onerror = () => reject(new Error(`Could not read “${file.name}”.`))
    reader.readAsDataURL(file)
  })
}

function formatBytes(bytes: number) {
  return `${(bytes / (1024 * 1024)).toFixed(1)} MB`
}

function offsetMilliseconds(value: string) {
  const seconds = Number(value)
  return Number.isFinite(seconds)
    ? Math.round(Math.min(600, Math.max(0, seconds)) * 1000)
    : 0
}

function imageUrls(previews: Record<string, string>, photoId: string | null) {
  return photoId ? previews[photoId] : undefined
}

function formatSeconds(seconds: number) {
  return `${Math.floor(seconds / 60)}:${String(seconds % 60).padStart(2, '0')}`
}

function safeProjectDescription(description: string) {
  return description.trim().slice(0, 1200)
}

export function AffiliateWorkflowPage() {
  const { projectId: routeId = 'new' } = useParams()
  const isNew = routeId === 'new'
  const numericProjectId = isNew ? null : Number(routeId)
  const desktop = isTauri()
  const navigate = useNavigate()
  const {
    projects,
    loading: projectsLoading,
    create: createProject,
    refresh: refreshProjects,
  } = useProjects()

  const [workflow, setWorkflow] = useState<AffiliateWorkflow>(() => emptyAffiliateWorkflow())
  const [activeStage, setActiveStage] = useState<AffiliateWorkflowStep>('product')
  const [currentProjectId, setCurrentProjectId] = useState<number | null>(null)
  const [previews, setPreviews] = useState<Record<string, string>>({})
  const [uploads, setUploads] = useState<Record<string, File>>({})
  const [audioUploads, setAudioUploads] = useState<Record<string, File>>({})
  const [loadingWorkflow, setLoadingWorkflow] = useState(!isNew && desktop)
  const [saving, setSaving] = useState(false)
  const [saveMessage, setSaveMessage] = useState<string | null>(null)
  const [error, setError] = useState<string | null>(desktop ? null : browserOnlyMessage)
  const [photoError, setPhotoError] = useState<string | null>(null)
  const [cutoutPhotoId, setCutoutPhotoId] = useState<string | null>(null)
  const [cutoutProgress, setCutoutProgress] = useState(0)
  const [cutoutNote, setCutoutNote] = useState<string | null>(null)
  const [audioError, setAudioError] = useState<string | null>(null)
  const [sceneError, setSceneError] = useState<string | null>(null)
  const [generating, setGenerating] = useState(false)
  const [ttsVoice, setTtsVoice] = useState<string>(() => getTtsVoice())
  const ttsTouchedRef = useRef(false)
  // Until the user picks a voice themselves (or has one saved), preselect
  // the voice that matches the product's audience — female for women's
  // products, male for men's.
  useEffect(() => {
    if (ttsTouchedRef.current || hasSavedTtsVoice()) return
    const suggestion = suggestTtsVoice(workflow)
    if (suggestion) setTtsVoice(suggestion)
  }, [workflow.product])
  const [generatingTts, setGeneratingTts] = useState(false)
  const [ttsMessage, setTtsMessage] = useState<string | null>(null)
  const [generationNote, setGenerationNote] = useState<string | null>(null)
  const geminiReady = hasGeminiApiKey()
  const [previewIndex, setPreviewIndex] = useState(0)
  const [rendering, setRendering] = useState(false)
  const [renderProgress, setRenderProgress] = useState<AffiliateRenderProgress | null>(null)
  const [renderError, setRenderError] = useState<string | null>(null)
  const [productionSpecificationState, setProductionSpecificationState] = useState<{
    projectId: number
    status: 'available' | 'missing' | 'error'
    error?: string
  } | null>(null)
  const [creatingProductionSpecification, setCreatingProductionSpecification] = useState(false)
  const [renderResult, setRenderResult] = useState<AffiliateRenderResult | null>(null)
  const [previewDiagnostics, setPreviewDiagnostics] = useState<PreviewDiagnostics | null>(null)
  const [openingRenderFolder, setOpeningRenderFolder] = useState(false)
  const previewUrls = useRef<string[]>([])
  const renderVideoRef = useRef<HTMLVideoElement | null>(null)

  const handlePreviewError = useCallback((video: HTMLVideoElement) => {
    const errorCode = video.error?.code ?? 0
    const diagnostics: PreviewDiagnostics = {
      outputPath: renderResult?.outputPath ?? '',
      code: errorCode,
      name: mediaErrorNames[errorCode] ?? (video.networkState === HTMLMediaElement.NETWORK_NO_SOURCE
        ? 'MEDIA_NO_SOURCE'
        : errorCode
          ? 'MEDIA_ERR_UNKNOWN'
          : 'MEDIA_STATE_SNAPSHOT'),
      message: video.error?.message || 'The WebView did not provide a MediaError message.',
      source: video.currentSrc || video.src,
      networkState: video.networkState,
      readyState: video.readyState,
      mp4Support: video.canPlayType('video/mp4'),
      h264Support: video.canPlayType('video/mp4; codecs="avc1.640028"'),
      aacSupport: video.canPlayType('audio/mp4; codecs="mp4a.40.2"'),
    }
    console.error('[affiliate-preview] media playback failed', diagnostics)
    setPreviewDiagnostics(diagnostics)
  }, [renderResult?.outputPath])

  const project = useMemo(
    () => projects.find((item) => item.id === currentProjectId),
    [currentProjectId, projects],
  )
  const productionSpecificationStatus = !desktop || !currentProjectId
    ? 'missing'
    : productionSpecificationState?.projectId === currentProjectId
      ? productionSpecificationState.status
      : 'loading'
  const productionSpecificationError = productionSpecificationState?.projectId === currentProjectId
    ? productionSpecificationState.error ?? null
    : null

  useEffect(() => {
    if (!desktop) {
      return
    }
    if (isNew) return
    if (!Number.isSafeInteger(numericProjectId) || !numericProjectId || projectsLoading) return
    if (currentProjectId === numericProjectId) return

    let disposed = false
    async function load() {
      try {
        const saved = await getAffiliateWorkflow(numericProjectId!)
        const projectInfo = projects.find((item) => item.id === numericProjectId)
        if (!projectInfo || projectInfo.productionType !== 'affiliate') {
          throw new Error('This affiliate project could not be found.')
        }
        const loadedWorkflow = saved ?? emptyAffiliateWorkflow(projectInfo.name, projectInfo.description)
        const previewResults = await Promise.all(loadedWorkflow.photos.map(async (photo) => {
          try {
            return { id: photo.id, url: await readAffiliatePhoto(numericProjectId!, photo.id) }
          } catch (cause) {
            return {
              id: photo.id,
              error: cause instanceof Error ? cause.message : String(cause),
            }
          }
        }))
        if (disposed) return
        previewUrls.current.forEach((url) => URL.revokeObjectURL(url))
        previewUrls.current = []
        setCurrentProjectId(numericProjectId!)
        setWorkflow(loadedWorkflow)
        setActiveStage(loadedWorkflow.status)
        const loadedPreviews: Record<string, string> = {}
        for (const result of previewResults) {
          if ('url' in result && result.url) loadedPreviews[result.id] = result.url
        }
        setPreviews(loadedPreviews)
        setUploads({})
        setError(null)
        setPhotoError(previewResults.find((result) => 'error' in result)?.error ?? null)
      } catch (cause) {
        if (!disposed) setError(cause instanceof Error ? cause.message : String(cause))
      } finally {
        if (!disposed) setLoadingWorkflow(false)
      }
    }
    void load()
    return () => {
      disposed = true
    }
  }, [currentProjectId, desktop, isNew, numericProjectId, projects, projectsLoading])

  useEffect(() => () => {
    previewUrls.current.forEach((url) => URL.revokeObjectURL(url))
  }, [])

  useEffect(() => {
    if (!desktop || !currentProjectId) return
    let disposed = false
    void getLatestAffiliateRender(currentProjectId)
      .then((result) => {
        if (!disposed) setRenderResult(result)
      })
      .catch((cause) => {
        if (!disposed) {
          setRenderError(cause instanceof Error ? cause.message : String(cause))
        }
      })
    return () => {
      disposed = true
    }
  }, [currentProjectId, desktop])

  useEffect(() => {
    if (!desktop || !currentProjectId) return

    let disposed = false
    void getProductionSpecification(currentProjectId)
      .then((specification) => {
        if (!disposed) {
          setProductionSpecificationState({
            projectId: currentProjectId,
            status: specification ? 'available' : 'missing',
          })
        }
      })
      .catch((cause) => {
        if (!disposed) {
          setProductionSpecificationState({
            projectId: currentProjectId,
            status: 'error',
            error: cause instanceof Error ? cause.message : String(cause),
          })
        }
      })
    return () => {
      disposed = true
    }
  }, [currentProjectId, desktop])

  useEffect(() => {
    const video = renderVideoRef.current
    if (!video || !renderResult) return
    const captureError = () => handlePreviewError(video)
    video.addEventListener('error', captureError)
    if (video.error) captureError()
    return () => {
      video.removeEventListener('error', captureError)
    }
  }, [activeStage, handlePreviewError, renderResult])

  const totalSceneDuration = workflow.scenes.reduce((total, scene) => total + scene.duration, 0)
  const activeStageIndex = affiliateStages.findIndex((stage) => stage.id === activeStage)

  function updateProduct(field: keyof ProductBrief, value: string | number) {
    setWorkflow((current) => ({
      ...current,
      product: { ...current.product, [field]: value },
    }))
    setSaveMessage(null)
  }

  async function handleUpload(event: ChangeEvent<HTMLInputElement>) {
    const files = Array.from(event.target.files ?? [])
    event.target.value = ''
    setPhotoError(null)
    setSaveMessage(null)
    if (!files.length) return
    if (workflow.photos.length + files.length > maxPhotos) {
      setPhotoError(`You can add up to ${maxPhotos} product photos.`)
      return
    }

    const accepted: { file: File; contentType: string; id: string; preview: string }[] = []
    try {
      for (const file of files) {
        const contentType = photoContentType(file)
        if (!contentType) {
          throw new Error(`“${file.name}” must be a JPG, JPEG, PNG, or WebP image.`)
        }
        if (!file.size || file.size > maxPhotoSize) {
          throw new Error(`“${file.name}” must be smaller than 8 MB.`)
        }
        const bitmap = await createImageBitmap(file)
        bitmap.close()
        accepted.push({
          file,
          contentType,
          id: crypto.randomUUID(),
          preview: URL.createObjectURL(file),
        })
      }
    } catch (cause) {
      accepted.forEach(({ preview }) => URL.revokeObjectURL(preview))
      setPhotoError(cause instanceof Error ? cause.message : String(cause))
      return
    }

    setWorkflow((current) => ({
      ...current,
      photos: [
        ...current.photos,
        ...accepted.map(({ file, contentType, id }) => ({
          id,
          fileName: file.name,
          contentType,
        })),
      ],
    }))
    setPreviews((current) => ({
      ...current,
      ...Object.fromEntries(accepted.map(({ id, preview }) => [id, preview])),
    }))
    previewUrls.current.push(...accepted.map(({ preview }) => preview))
    setUploads((current) => ({
      ...current,
      ...Object.fromEntries(accepted.map(({ id, file }) => [id, file])),
    }))
  }

  async function makeCutout(photo: ProductPhoto) {
    if (cutoutPhotoId) return
    if (workflow.photos.length >= maxPhotos) {
      setPhotoError(`You can add up to ${maxPhotos} product photos.`)
      return
    }
    setCutoutPhotoId(photo.id)
    setCutoutProgress(0)
    setCutoutNote(null)
    setPhotoError(null)
    try {
      // A staged (not yet saved) upload is sent as raw bytes; a saved
      // photo is processed straight from the app's own storage by the
      // native command; anything else falls back to its preview URL.
      const stagedFile = uploads[photo.id]
      let source: PhotoBackgroundSource
      if (stagedFile) {
        source = { kind: 'blob', blob: stagedFile }
      } else if (desktop && currentProjectId) {
        source = { kind: 'saved', projectId: currentProjectId, photoId: photo.id }
      } else {
        let sourceUrl = previews[photo.id]
        let revokeSource = false
        if (!sourceUrl && currentProjectId) {
          sourceUrl = await readAffiliatePhoto(currentProjectId, photo.id)
          revokeSource = true
        }
        if (!sourceUrl) throw new Error('foto sumber tidak bisa dibaca')
        const sourceBlob = await (await fetch(sourceUrl)).blob()
        if (revokeSource) URL.revokeObjectURL(sourceUrl)
        source = { kind: 'blob', blob: sourceBlob }
      }
      const cutoutBlob = await removePhotoBackground(source, setCutoutProgress)
      if (cutoutBlob.size > maxPhotoSize) throw new Error('hasil potongan melebihi 8 MB')
      const baseName = photo.fileName.replace(/\.[^.]+$/, '')
      const file = new File([cutoutBlob], `${baseName}-cutout.png`, { type: 'image/png' })
      const id = crypto.randomUUID()
      const preview = URL.createObjectURL(file)
      previewUrls.current.push(preview)
      setWorkflow((current) => ({
        ...current,
        photos: [...current.photos, { id, fileName: file.name, contentType: 'image/png' }],
      }))
      setPreviews((current) => ({ ...current, [id]: preview }))
      setUploads((current) => ({ ...current, [id]: file }))
      setCutoutNote(
        `Latar "${photo.fileName}" berhasil dilepas — potongannya ditambahkan sebagai foto baru. Pilih foto potongan itu untuk adegan storyboard supaya produknya melayang di mode motion.`,
      )
    } catch (cause) {
      setCutoutNote(
        `Gagal melepas latar (${cause instanceof Error ? cause.message : 'error tidak dikenal'}). Foto asli tetap bisa dipakai — di mode motion ia tampil sebagai kartu stiker.`,
      )
    } finally {
      setCutoutPhotoId(null)
    }
  }

  function removePhoto(photoId: string) {
    const preview = previews[photoId]
    if (preview?.startsWith('blob:')) {
      URL.revokeObjectURL(preview)
      previewUrls.current = previewUrls.current.filter((url) => url !== preview)
    }
    const remaining = workflow.photos.filter((photo) => photo.id !== photoId)
    const replacementId = remaining[0]?.id ?? null
    setWorkflow((current) => ({
      ...current,
      photos: remaining,
      scenes: current.scenes.map((scene) =>
        scene.imageId === photoId ? { ...scene, imageId: replacementId } : scene,
      ),
    }))
    setPreviews((current) => {
      const next = { ...current }
      delete next[photoId]
      return next
    })
    setUploads((current) => {
      const next = { ...current }
      delete next[photoId]
      return next
    })
  }

  async function handleAudioUpload(event: ChangeEvent<HTMLInputElement>, kind: AffiliateAudioKind) {
    const file = event.target.files?.[0]
    event.target.value = ''
    setAudioError(null)
    setSaveMessage(null)
    if (!file) return

    const contentType = audioContentType(file)
    if (!contentType) {
      setAudioError(`“${file.name}” must be a WAV, MP3, M4A, or AAC audio file.`)
      return
    }
    if (!file.size || file.size > maxAudioSize) {
      setAudioError(`“${file.name}” must be smaller than 50 MB.`)
      return
    }

    const asset: AffiliateAudioAsset = {
      id: crypto.randomUUID(),
      fileName: file.name,
      contentType,
      sizeBytes: file.size,
    }
    setWorkflow((current) => ({
      ...current,
      audio: { ...current.audio, [kind]: asset },
    }))
    setAudioUploads((current) => ({ ...current, [asset.id]: file }))
  }

  function removeAudio(kind: AffiliateAudioKind) {
    const selected = workflow.audio[kind]
    setWorkflow((current) => ({
      ...current,
      audio: { ...current.audio, [kind]: null },
    }))
    if (selected) {
      setAudioUploads((current) => {
        const next = { ...current }
        delete next[selected.id]
        return next
      })
    }
    setAudioError(null)
    setSaveMessage(null)
  }

  function updateAudioSettings(patch: Partial<AffiliateWorkflow['audio']>) {
    setWorkflow((current) => ({
      ...current,
      audio: { ...current.audio, ...patch },
    }))
    setSaveMessage(null)
  }

  async function persist(
    targetStage: AffiliateStage,
    nextWorkflow = workflow,
    extraAudioUploads?: Record<string, File>,
  ): Promise<boolean> {
    if (!desktop) {
      setError(browserOnlyMessage)
      return false
    }
    if (!nextWorkflow.product.productName.trim()) {
      setError('Product name is required.')
      setActiveStage('product')
      return false
    }

    setSaving(true)
    setError(null)
    setSaveMessage(null)
    try {
      let projectId = currentProjectId
      if (!projectId) {
        const newProject: NewProject = {
          name: nextWorkflow.product.productName.trim(),
          productionType: 'affiliate',
          description: safeProjectDescription(nextWorkflow.product.description),
        }
        const createdProject = await createProject(newProject)
        projectId = createdProject.id
        setCurrentProjectId(projectId)
      }

      const payload = { ...nextWorkflow, status: targetStage }
      const newUploads: NewProductPhoto[] = await Promise.all(
        Object.entries(uploads).map(async ([id, file]) => {
          const photo = payload.photos.find((item) => item.id === id)
          if (!photo) throw new Error(`The photo “${file.name}” is no longer in this brief.`)
          return {
            id,
            fileName: photo.fileName,
            contentType: photo.contentType,
            base64Data: await fileAsBase64(file),
          }
        }),
      )
      const allAudioUploads = { ...audioUploads, ...extraAudioUploads }
      const newAudioUploads: NewAffiliateAudioUpload[] = await Promise.all(
        [
          { kind: 'voiceOver' as const, asset: payload.audio.voiceOver },
          { kind: 'music' as const, asset: payload.audio.music },
        ].flatMap(({ kind, asset }) => {
          const file = asset ? allAudioUploads[asset.id] : undefined
          if (!asset || !file) return []
          return [fileAsBase64(file).then((base64Data) => ({
            id: asset.id,
            kind,
            fileName: asset.fileName,
            contentType: asset.contentType,
            base64Data,
          }))]
        }),
      )
      const saved = await saveAffiliateWorkflow(projectId, payload, newUploads, newAudioUploads)
      setWorkflow(saved)
      setActiveStage(targetStage)
      setUploads({})
      setAudioUploads({})
      await refreshProjects()
      setSaveMessage('Saved on this device.')
      if (isNew) {
        navigate(`/production/affiliate/${projectId}`, { replace: true })
      }
      return true
    } catch (cause) {
      setError(cause instanceof Error ? cause.message : String(cause))
      return false
    } finally {
      setSaving(false)
    }
  }

  async function continueToNextStage() {
    if (activeStage === 'render') return
    if (activeStage === 'product') {
      if (!workflow.product.productName.trim()) {
        setError('Add a product name before continuing.')
        return
      }
      if (!workflow.product.description.trim()) {
        setError('Add a product description before continuing.')
        return
      }
    }
    if (activeStage === 'script' && !workflow.script) {
      setError('Generate a demo script or add a script before continuing.')
      return
    }
    if (activeStage === 'storyboard' && workflow.scenes.length === 0) {
      setError('Generate or add at least one storyboard scene before continuing.')
      return
    }
    const next = affiliateStages[activeStageIndex + 1]
    if (!next) return
    if (next.id === 'render') {
      if (await persist('preview')) {
        setActiveStage('render')
        setError(null)
      }
      return
    }
    if (await persist(next.id)) {
      setError(null)
    }
  }

  async function autofillBrief() {
    if (!geminiReady) {
      setGenerationNote('Isi API key Gemini dulu di Settings & AI providers untuk memakai isi otomatis.')
      return
    }
    if (!workflow.product.productName.trim()) {
      setGenerationNote('Isi nama produk dulu \u2014 dari nama dan foto, AI akan melengkapi kolom lainnya.')
      return
    }
    setGenerating(true)
    setGenerationNote(null)
    try {
      const firstPhoto = workflow.photos[0]
      const preview = firstPhoto ? previews[firstPhoto.id] : undefined
      const draft = await generateBriefWithGemini(
        workflow,
        preview && preview.startsWith('data:') ? preview : undefined,
      )
      const fields: Array<[keyof typeof draft, string]> = [
        ['category', 'kategori'],
        ['description', 'deskripsi'],
        ['features', 'fitur'],
        ['targetAudience', 'target penonton'],
        ['callToAction', 'call to action'],
      ]
      const nextProduct = { ...workflow.product }
      const filled: string[] = []
      for (const [field, label] of fields) {
        if (!workflow.product[field].trim() && draft[field].trim()) {
          nextProduct[field] = draft[field]
          filled.push(label)
        }
      }
      const nextWorkflow = { ...workflow, product: nextProduct }
      setWorkflow(nextWorkflow)
      await persist('product', nextWorkflow)
      setGenerationNote(
        filled.length
          ? `AI mengisi: ${filled.join(', ')}. Ini masih draf \u2014 periksa keakuratannya, terutama fitur produk. Harga tidak pernah diisi AI.`
          : 'Semua kolom sudah terisi \u2014 tidak ada yang ditimpa AI.',
      )
    } catch (cause) {
      setGenerationNote(
        `Isi otomatis gagal (${cause instanceof Error ? cause.message : 'error tidak dikenal'}). Isi manual seperti biasa.`,
      )
    } finally {
      setGenerating(false)
    }
  }

  async function generateVoiceOver() {
    if (!geminiReady) {
      setTtsMessage('Isi API key Gemini dulu di Settings & AI providers.')
      return
    }
    const narration = workflow.script?.narration.trim()
    if (!narration) {
      setTtsMessage('Generate script dulu di tahap Script \u2014 suara dibuat dari teks narasinya.')
      return
    }
    setGeneratingTts(true)
    setTtsMessage(null)
    setAudioError(null)
    try {
      const { wavBytes, durationSeconds } = await generateNarrationSpeech(narration, ttsVoice)
      const file = new File([new Blob([new Uint8Array(wavBytes)], { type: 'audio/wav' })], 'narasi-ai.wav', {
        type: 'audio/wav',
      })
      const asset: AffiliateAudioAsset = {
        id: crypto.randomUUID(),
        fileName: 'narasi-ai.wav',
        contentType: 'audio/wav',
        sizeBytes: file.size,
        durationSeconds: Math.round(durationSeconds * 10) / 10,
      }
      const nextWorkflow = { ...workflow, audio: { ...workflow.audio, voiceOver: asset } }
      setWorkflow(nextWorkflow)
      setAudioUploads((current) => ({ ...current, [asset.id]: file }))
      const saved = await persist('preview', nextWorkflow, { [asset.id]: file })
      setTtsMessage(
        saved
          ? `Suara narasi selesai (${durationSeconds.toFixed(0)} detik, suara ${ttsVoice}) dan tersimpan sebagai voice-over.`
          : 'Suara berhasil dibuat, tapi penyimpanan gagal \u2014 lihat pesan error di atas.',
      )
    } catch (cause) {
      setTtsMessage(
        `Gagal membuat suara (${cause instanceof Error ? cause.message : 'error tidak dikenal'}).`,
      )
    } finally {
      setGeneratingTts(false)
    }
  }

  async function generateScript() {
    setGenerating(true)
    setGenerationNote(null)
    let script: ReturnType<typeof generateDemoScript>
    if (geminiReady) {
      try {
        script = await generateScriptWithGemini(workflow)
        setGenerationNote('Script ditulis oleh Gemini AI dari brief kamu. Periksa dan edit sebelum lanjut.')
      } catch (cause) {
        script = generateDemoScript(workflow)
        setGenerationNote(`${cause instanceof Error ? cause.message : String(cause)} Draft lokal dipakai sebagai gantinya.`)
      }
    } else {
      script = generateDemoScript(workflow)
    }
    const generatedWorkflow = { ...workflow, script }
    setWorkflow(generatedWorkflow)
    setGenerating(false)
    await persist('script', generatedWorkflow)
  }

  async function generateStoryboard() {
    if (!workflow.script) {
      setError('Generate or add the advertising script first.')
      return
    }
    setGenerating(true)
    setGenerationNote(null)
    let scenes: ReturnType<typeof generateDemoStoryboard>
    if (geminiReady) {
      try {
        scenes = await generateStoryboardWithGemini(workflow)
        setGenerationNote('Storyboard disutradarai oleh Gemini AI. Periksa urutan, foto, dan gerakan kameranya sebelum lanjut.')
      } catch (cause) {
        scenes = generateDemoStoryboard(workflow)
        setGenerationNote(`${cause instanceof Error ? cause.message : String(cause)} Storyboard lokal dipakai sebagai gantinya.`)
      }
    } else {
      scenes = generateDemoStoryboard(workflow)
    }
    const generatedWorkflow = { ...workflow, scenes }
    setWorkflow(generatedWorkflow)
    setSceneError(null)
    setGenerating(false)
    await persist('storyboard', generatedWorkflow)
    setPreviewIndex(0)
  }

  async function selectStage(stage: AffiliateWorkflowStep) {
    const index = affiliateStages.findIndex((item) => item.id === stage)
    if (index > activeStageIndex) return
    if (stage === activeStage) return
    if (stage === 'render') {
      if (await persist('preview')) {
        setActiveStage('render')
        setError(null)
      }
      return
    }
    if (await persist(stage)) setError(null)
  }

  async function renderVideo() {
    if (!currentProjectId) {
      setRenderError('Save this affiliate project before rendering.')
      return
    }
    if (!workflow.scenes.length) {
      setRenderError('Add at least one storyboard scene before rendering.')
      return
    }
    if (workflow.scenes.some((scene) => !scene.imageId)) {
      setRenderError('Select a product photo for every scene before rendering.')
      return
    }
    if (!await persist('preview')) return

    setActiveStage('render')
    setRendering(true)
    setRenderError(null)
    setRenderProgress({
      projectId: currentProjectId,
      phase: 'preparing',
      currentFrame: 0,
      totalFrames: 0,
      message: 'Preparing product photos and checking the renderer…',
    })
    let unlisten: (() => void) | undefined
    try {
      unlisten = await listen<AffiliateRenderProgress>('affiliate-render-progress', (event) => {
        if (event.payload.projectId === currentProjectId) {
          setRenderProgress(event.payload)
        }
      })
      const settings = getCinematicRenderSettings()
      const result = await renderAffiliateVideo(currentProjectId, settings)
      setRenderResult(result)
      setRenderProgress({
        projectId: currentProjectId,
        phase: 'complete',
        currentFrame: result.durationSeconds * result.fps,
        totalFrames: result.durationSeconds * result.fps,
        message: 'MP4 render completed.',
      })
    } catch (cause) {
      const message = cause instanceof Error ? cause.message : String(cause)
      setRenderError(message)
      setRenderProgress({
        projectId: currentProjectId,
        phase: 'failed',
        currentFrame: 0,
        totalFrames: 0,
        message,
      })
    } finally {
      unlisten?.()
      setRendering(false)
    }
  }

  async function openRenderFolder() {
    if (!currentProjectId) return
    setOpeningRenderFolder(true)
    setRenderError(null)
    try {
      await openAffiliateRenderFolder(currentProjectId)
    } catch (cause) {
      setRenderError(cause instanceof Error ? cause.message : String(cause))
    } finally {
      setOpeningRenderFolder(false)
    }
  }

  async function openProductionSpecificationReview() {
    if (!currentProjectId || !project || project.productionType !== 'affiliate') {
      if (currentProjectId) {
        setProductionSpecificationState({
          projectId: currentProjectId,
          status: 'missing',
          error: 'Save and open an existing Affiliate project before creating a Production Specification.',
        })
      }
      return
    }

    const projectId = currentProjectId
    setCreatingProductionSpecification(true)
    try {
      if (!await persist('preview')) return

      const savedWorkflow = await getAffiliateWorkflow(projectId)
      if (!savedWorkflow) {
        throw new Error('Save the Affiliate storyboard before opening Production Specification review.')
      }

      const existing = await getProductionSpecification(projectId)
      if (existing) {
        if (existing.project.projectId !== projectId) {
          throw new Error('The saved Production Specification belongs to a different project and was not opened.')
        }
        setProductionSpecificationState({ projectId, status: 'available' })
        navigate(`/projects/${projectId}/specification`)
        return
      }

      const timelineRequest = createAffiliateTimelineRequest(savedWorkflow)
      if (!savedWorkflow.photos.length) {
        throw new Error('Add at least one saved product photo before creating a Production Specification.')
      }

      const drafts: SpecificationImageDraft[] = []
      const uploads: ProductionSpecificationImageUpload[] = []
      for (const photo of savedWorkflow.photos) {
        const dataUrl = await readAffiliatePhoto(projectId, photo.id)
        const base64Data = extractAffiliatePhotoBase64(photo, dataUrl)
        const image = new Image()
        image.src = dataUrl
        try {
          await image.decode()
        } catch {
          throw new Error(`Saved product photo “${photo.fileName}” could not be decoded for local composition analysis.`)
        }
        const width = image.naturalWidth
        const height = image.naturalHeight
        if (!width || !height || width * height > 100_000_000) {
          throw new Error(`Saved product photo “${photo.fileName}” has invalid dimensions or exceeds 100 megapixels.`)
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
          targetAspectRatio: savedWorkflow.product.aspectRatio,
          sampleWidth,
          sampleHeight,
          rgbaSamples: Array.from(context.getImageData(0, 0, sampleWidth, sampleHeight).data),
          calloutCount: 0,
        }
        const analysis = await analyzeComposition(request)
        const selected = analysis.candidates[0]
        if (!selected) {
          throw new Error(`Saved product photo “${photo.fileName}” has no usable composition candidate.`)
        }
        const reference = {
          id: photo.id,
          fileName: photo.fileName,
          contentType: photo.contentType,
          width,
          height,
        }
        drafts.push({
          reference,
          composition: {
            imageId: photo.id,
            analysis,
            selectedCandidateId: selected.id,
            selectedTextPosition: selected.textPosition,
          },
        })
        uploads.push({
          imageId: photo.id,
          contentType: photo.contentType,
          base64Data,
        })
      }

      const request = createAffiliateSpecificationRequest(project, savedWorkflow, drafts)
      const generated = await generateLocalProductionSpecification(request)
      if (generated.project.projectId !== projectId) {
        throw new Error('The generated Production Specification does not belong to this Affiliate project.')
      }
      const timeline = await buildSmartTimeline(timelineRequest)
      const specification = adaptAffiliateWorkflowToProductionSpecification(
        generated,
        savedWorkflow,
        timeline,
      )
      await validateProductionSpecification(specification)
      await saveProductionSpecification(projectId, specification, uploads)
      setProductionSpecificationState({ projectId, status: 'available' })
      navigate(`/projects/${projectId}/specification`)
    } catch (cause) {
      setProductionSpecificationState({
        projectId,
        status: 'missing',
        error: cause instanceof Error ? cause.message : String(cause),
      })
    } finally {
      setCreatingProductionSpecification(false)
    }
  }

  async function saveCurrentProgress() {
    const renderStage = activeStage === 'render'
    const saved = await persist(renderStage ? 'preview' : activeStage)
    if (saved && renderStage) setActiveStage('render')
  }

  function editScript(field: keyof AdScript, value: string) {
    setWorkflow((current) => {
      if (!current.script) return current
      const script = { ...current.script, [field]: value }
      if (field !== 'narration') {
        script.narration = [
          script.hook,
          script.productIntroduction,
          script.mainBenefits,
          script.supportingInformation,
          script.closingCta,
        ]
          .filter(Boolean)
          .join(' ')
      }
      return { ...current, script }
    })
    setSaveMessage(null)
  }

  function editScene(sceneId: string, patch: Partial<StoryboardScene>) {
    setWorkflow((current) => ({
      ...current,
      scenes: current.scenes.map((scene) => scene.id === sceneId ? { ...scene, ...patch } : scene),
    }))
    setSaveMessage(null)
  }

  function addScene() {
    if (workflow.scenes.length >= 20) {
      setSceneError('A storyboard can contain at most 20 scenes.')
      return
    }
    setWorkflow((current) => ({
      ...current,
      scenes: [
        ...current.scenes,
        {
          id: crypto.randomUUID(),
          title: `Scene ${current.scenes.length + 1}`,
          duration: 3,
          imageId: current.photos[0]?.id ?? null,
          visualDescription: 'Add a visual description for this scene.',
          cameraMovement: 'static',
          onScreenText: '',
          narration: '',
          transition: 'cut',
        },
      ],
    }))
    setSceneError(null)
  }

  function moveScene(index: number, offset: -1 | 1) {
    const destination = index + offset
    if (destination < 0 || destination >= workflow.scenes.length) return
    setWorkflow((current) => {
      const scenes = [...current.scenes]
      ;[scenes[index], scenes[destination]] = [scenes[destination], scenes[index]]
      return { ...current, scenes }
    })
    if (previewIndex === index) setPreviewIndex(destination)
    else if (previewIndex === destination) setPreviewIndex(index)
  }

  function deleteScene(index: number) {
    setWorkflow((current) => ({
      ...current,
      scenes: current.scenes.filter((_, sceneIndex) => sceneIndex !== index),
    }))
    setPreviewIndex((current) => Math.max(0, Math.min(current, workflow.scenes.length - 2)))
  }

  const currentScene = workflow.scenes[previewIndex]
  const currentPreview = currentScene ? imageUrls(previews, currentScene.imageId) : undefined
  const validProjectRoute = Number.isSafeInteger(numericProjectId) && Boolean(numericProjectId)

  const waitingForProject = !isNew && validProjectRoute && !error && currentProjectId !== numericProjectId
  if (loadingWorkflow || waitingForProject) {
    return <div className="affiliate-loading"><span className="loading-spinner" /> Loading affiliate project…</div>
  }

  if (!isNew && (!validProjectRoute || error)) {
    return (
      <div className="affiliate-error-page">
        <StatusNotice message={error ?? 'This affiliate project could not be found.'} />
        <Link className="button button-secondary" to="/production/affiliate">
          <ArrowLeft size={15} /> Back to affiliate projects
        </Link>
      </div>
    )
  }

  const projectTitle = project?.name || workflow.product.productName || 'New affiliate project'

  return (
    <div className="affiliate-workflow-page">
      <div className="affiliate-workflow-topline">
        <Link className="back-link" to="/production/affiliate">
          <ArrowLeft size={15} /> Affiliate projects
        </Link>
        <span className="affiliate-project-title">
          <BadgePercent size={14} /> {projectTitle}
        </span>
      </div>

      <PageHeading
        eyebrow="PRODUCT STORYTELLING"
        title={isNew && !currentProjectId ? 'Start a product story' : 'Affiliate video workflow'}
        description="Build a product brief, shape the script, and arrange the storyboard at your own pace."
      />

      <nav className="affiliate-stepper" aria-label="Affiliate production stages">
        {affiliateStages.map((stage, index) => {
          const isComplete = index < activeStageIndex
          const disabled = index > activeStageIndex
          return (
            <button
              aria-current={stage.id === activeStage ? 'step' : undefined}
              className={`affiliate-step${stage.id === activeStage ? ' active' : ''}${isComplete ? ' complete' : ''}`}
              disabled={disabled || saving}
              key={stage.id}
              onClick={() => void selectStage(stage.id)}
              type="button"
            >
              <span className="affiliate-step-number">
                {isComplete ? <Check size={14} /> : String(index + 1).padStart(2, '0')}
              </span>
              <span>{stage.label}</span>
            </button>
          )
        })}
      </nav>

      {!desktop && <StatusNotice message={browserOnlyMessage} />}
      {error && <StatusNotice message={error} />}
      {photoError && activeStage !== 'product' && <StatusNotice message={photoError} />}
      {renderError && activeStage !== 'render' && <StatusNotice message={renderError} />}

      {activeStage === 'product' && (
        <section className="affiliate-stage-panel">
          <div className="affiliate-stage-heading">
            <span className="affiliate-section-index">01</span>
            <div>
              <h2>Tell us about the product.</h2>
              <p>
                Cukup isi nama produk dan tambahkan foto \u2014 sisanya bisa diisi otomatis oleh AI, lalu kamu periksa.
              </p>
              {generationNote && (
                <p className="affiliate-facts-note" role="status">{generationNote}</p>
              )}
            </div>
            <button
              className="button button-secondary"
              disabled={saving || generating}
              onClick={() => void autofillBrief()}
              type="button"
            >
              <Sparkles size={14} /> {generating ? 'Mengisi\u2026' : 'Isi otomatis pakai AI'}
            </button>
          </div>

          <div className="affiliate-form-grid">
            <label className="form-field affiliate-field full-width">
              <span>Product name <span className="required-mark">*</span></span>
              <input
                autoFocus
                maxLength={80}
                onChange={(event) => updateProduct('productName', event.target.value)}
                placeholder="e.g. Studio ceramic cup"
                required
                value={workflow.product.productName}
              />
            </label>
            <label className="form-field affiliate-field">
              <span>Product category</span>
              <input
                maxLength={120}
                onChange={(event) => updateProduct('category', event.target.value)}
                placeholder="e.g. Homeware"
                value={workflow.product.category}
              />
            </label>
            <label className="form-field affiliate-field">
              <span>Product price <span className="optional-label">OPTIONAL</span></span>
              <input
                maxLength={80}
                onChange={(event) => updateProduct('price', event.target.value)}
                placeholder="e.g. Rp 150.000"
                value={workflow.product.price}
              />
            </label>
            <label className="form-field affiliate-field full-width">
              <span>Product description <span className="required-mark">*</span></span>
              <textarea
                maxLength={1200}
                onChange={(event) => updateProduct('description', event.target.value)}
                placeholder="Describe the product using details you can verify."
                rows={3}
                value={workflow.product.description}
              />
              <small className="character-count">{workflow.product.description.length} / 1,200</small>
            </label>
            <label className="form-field affiliate-field full-width">
              <span>Features or benefits <span className="optional-label">OPTIONAL</span></span>
              <textarea
                maxLength={2000}
                onChange={(event) => updateProduct('features', event.target.value)}
                placeholder={'One feature per line, for example:\nHand-finished ceramic\nDishwasher safe'}
                rows={3}
                value={workflow.product.features}
              />
              <small>Only the details you enter here will be used as product benefits.</small>
            </label>
            <label className="form-field affiliate-field">
              <span>Target audience</span>
              <input
                maxLength={500}
                onChange={(event) => updateProduct('targetAudience', event.target.value)}
                placeholder="e.g. People setting up a home studio"
                value={workflow.product.targetAudience}
              />
            </label>
            <label className="form-field affiliate-field">
              <span>Call to action</span>
              <input
                maxLength={300}
                onChange={(event) => updateProduct('callToAction', event.target.value)}
                placeholder="e.g. See the full product details"
                value={workflow.product.callToAction}
              />
            </label>
            <label className="form-field affiliate-field">
              <span>Video duration</span>
              <select
                onChange={(event) => updateProduct('duration', Number(event.target.value))}
                value={workflow.product.duration}
              >
                <option value={15}>15 seconds</option>
                <option value={20}>20 seconds</option>
                <option value={30}>30 seconds</option>
                <option value={60}>60 seconds</option>
              </select>
            </label>
            <label className="form-field affiliate-field">
              <span>Aspect ratio</span>
              <input aria-readonly="true" readOnly value="9:16 · Vertical" />
            </label>
          </div>

          <div className="affiliate-upload-section">
            <div className="affiliate-upload-heading">
              <span className="affiliate-section-index">02</span>
              <div>
                <h3>Product photos</h3>
                <p>Add up to 10 original JPG, PNG, or WebP images, up to 8 MB each. Files are copied unchanged to this device.</p>
              </div>
              <span className="affiliate-photo-count">{workflow.photos.length} / {maxPhotos}</span>
            </div>
            <label className={`affiliate-upload-button${workflow.photos.length >= maxPhotos ? ' disabled' : ''}`}>
              <Upload size={15} /> Choose product photos
              <input
                accept="image/jpeg,image/png,image/webp,.jpg,.jpeg,.png,.webp"
                disabled={workflow.photos.length >= maxPhotos}
                multiple
                onChange={(event) => void handleUpload(event)}
                type="file"
              />
            </label>
            {photoError && <div className="form-error" role="alert">{photoError}</div>}
            {cutoutNote && <p className="affiliate-facts-note" role="status">{cutoutNote}</p>}
            {workflow.photos.length ? (
              <div className="affiliate-photo-grid">
                {workflow.photos.map((photo) => (
                  <article className="affiliate-photo-card" key={photo.id}>
                    {imageUrls(previews, photo.id) ? (
                      <img alt={photo.fileName} src={previews[photo.id]} />
                    ) : (
                      <span className="affiliate-photo-placeholder"><FileImage size={24} /></span>
                    )}
                    <span className="affiliate-photo-name" title={photo.fileName}>{photo.fileName}</span>
                    <button
                      aria-label={`Remove ${photo.fileName}`}
                      className="affiliate-photo-remove"
                      onClick={() => removePhoto(photo.id)}
                      type="button"
                    >
                      <X size={14} />
                    </button>
                    {!isCutoutFileName(photo.fileName) && (
                      <button
                        className="affiliate-photo-cutout"
                        disabled={cutoutPhotoId !== null || saving}
                        onClick={() => void makeCutout(photo)}
                        type="button"
                      >
                        <Scissors size={12} /> {cutoutPhotoId === photo.id ? `Melepas latar… ${cutoutProgress}%` : 'Lepas latar'}
                      </button>
                    )}
                  </article>
                ))}
              </div>
            ) : (
              <div className="affiliate-upload-empty">
                <ImagePlus size={19} />
                <span>Your product photos will appear here. Uploads are never altered.</span>
              </div>
            )}
          </div>
        </section>
      )}

      {activeStage === 'script' && (
        <section className="affiliate-stage-panel">
          <div className="affiliate-stage-heading">
            <span className="affiliate-section-index">02</span>
            <div>
              <h2>Shape the advertising script.</h2>
              <p>Local demo wording uses only facts from your brief. Edit any section before moving on.</p>
            </div>
            <button className="button button-secondary" disabled={saving || generating} onClick={() => void generateScript()} type="button">
              <RefreshCw size={14} /> {generating ? 'Generating…' : geminiReady ? 'Generate script with AI' : 'Generate demo script'}
            </button>
          </div>
          <div className="affiliate-facts-note">
            <Check size={15} /> {geminiReady
              ? 'Gemini AI writes from the facts in your brief. It is instructed not to invent reviews, discounts, specs, or certifications.'
              : 'No AI or paid service is used. Missing details stay neutral; no reviews, discounts, specs, or certifications are invented.'}
          </div>
          {generationNote && (
            <div className="affiliate-facts-note" role="status">
              <Check size={15} /> {generationNote}
            </div>
          )}
          {workflow.script ? (
            <div className="affiliate-script-grid">
              {scriptFields.map(({ key, label, hint }) => (
                <label className={`form-field affiliate-field${key === 'narration' ? ' full-width' : ''}`} key={key}>
                  <span>{label}</span>
                  <textarea
                    maxLength={3000}
                    onChange={(event) => editScript(key, event.target.value)}
                    rows={key === 'narration' ? 5 : 3}
                    value={workflow.script?.[key] ?? ''}
                  />
                  <small>{hint}</small>
                </label>
              ))}
            </div>
          ) : (
            <div className="affiliate-stage-empty">
              <span className="empty-icon"><FileImage size={20} /></span>
              <strong>Your script is ready to take shape.</strong>
              <span>Generate a local draft from the product information you entered.</span>
              <button className="button button-primary" disabled={saving || generating} onClick={() => void generateScript()} type="button">
                <RefreshCw size={14} /> {generating ? 'Generating…' : geminiReady ? 'Generate script with AI' : 'Generate demo script'}
              </button>
            </div>
          )}
        </section>
      )}

      {activeStage === 'storyboard' && (
        <section className="affiliate-stage-panel">
          <div className="affiliate-stage-heading">
            <span className="affiliate-section-index">03</span>
            <div>
              <h2>Arrange the storyboard.</h2>
              <p>Edit scenes, timing, visuals, and narration. The total below updates as you make changes.</p>
            </div>
            <button
              className="button button-secondary"
              disabled={saving || generating || !workflow.script}
              onClick={() => void generateStoryboard()}
              type="button"
            >
              <Clapperboard size={15} /> {generating ? 'Generating…' : geminiReady ? 'Generate storyboard with AI' : 'Generate storyboard'}
            </button>
          </div>
          <div className="affiliate-storyboard-summary">
            <span><Clapperboard size={15} /> {workflow.scenes.length} scenes</span>
            <span><Clock3 size={15} /> {formatSeconds(totalSceneDuration)} total</span>
            <span className="preview-ratio-badge">9:16 vertical</span>
            <label className="affiliate-mode-picker">
              <span>Video mode</span>
              <select
                onChange={(event) => setWorkflow((current) => ({ ...current, motionMode: event.target.value }))}
                value={workflow.motionMode ?? 'classic'}
              >
                <optgroup label="Motion Graphic 2D">
                  {MOTION_MODES.filter((mode) => mode.id !== 'classic').map((mode) => (
                    <option key={mode.id} value={mode.id}>{mode.label}</option>
                  ))}
                </optgroup>
                <optgroup label="Gaya Klasik">
                  <option value="classic">Klasik — foto layar penuh</option>
                </optgroup>
              </select>
            </label>
          </div>
          {isMotionMode(workflow.motionMode) && (totalSceneDuration < 15 || totalSceneDuration > 25) && (
            <div className="form-error" role="alert">
              Motion graphic modes need a total storyboard duration of 15–25 seconds (currently {totalSceneDuration}s). Adjust scene durations before rendering.
            </div>
          )}
          {sceneError && <div className="form-error" role="alert">{sceneError}</div>}
          {generationNote && (
            <div className="affiliate-facts-note" role="status">
              <Check size={15} /> {generationNote}
            </div>
          )}
          {workflow.scenes.length ? (
            <div className="affiliate-scene-list">
              {workflow.scenes.map((scene, index) => (
                <article className="affiliate-scene-card" key={scene.id}>
                  <div className="affiliate-scene-top">
                    <span className="affiliate-scene-number">{String(index + 1).padStart(2, '0')}</span>
                    <label className="affiliate-scene-title">
                      <span className="sr-only">Scene title</span>
                      <input
                        maxLength={120}
                        onChange={(event) => editScene(scene.id, { title: event.target.value })}
                        value={scene.title}
                      />
                    </label>
                    <span className="affiliate-scene-time">{formatSeconds(scene.duration)}</span>
                    <div className="affiliate-scene-actions">
                      <button aria-label={`Move scene ${index + 1} up`} className="icon-button" disabled={index === 0} onClick={() => moveScene(index, -1)} type="button"><ArrowUp size={14} /></button>
                      <button aria-label={`Move scene ${index + 1} down`} className="icon-button" disabled={index === workflow.scenes.length - 1} onClick={() => moveScene(index, 1)} type="button"><ArrowDown size={14} /></button>
                      <button aria-label={`Delete scene ${index + 1}`} className="icon-button scene-delete-button" onClick={() => deleteScene(index)} type="button"><Trash2 size={14} /></button>
                    </div>
                  </div>
                  <div className="affiliate-scene-fields">
                    <label className="form-field affiliate-field">
                      <span>Duration · seconds</span>
                      <input
                        max={60}
                        min={1}
                        onChange={(event) => {
                          const duration = Number(event.target.value)
                          if (Number.isInteger(duration) && duration >= 1 && duration <= 60) {
                            editScene(scene.id, { duration })
                          }
                        }}
                        type="number"
                        value={scene.duration}
                      />
                    </label>
                    <label className="form-field affiliate-field">
                      <span>Product image</span>
                      <select
                        onChange={(event) => editScene(scene.id, { imageId: event.target.value || null })}
                        value={scene.imageId ?? ''}
                      >
                        <option value="">No image selected</option>
                        {workflow.photos.map((photo) => <option key={photo.id} value={photo.id}>{photo.fileName}</option>)}
                      </select>
                    </label>
                    <label className="form-field affiliate-field">
                      <span>Camera movement</span>
                      <select
                        onChange={(event) => editScene(scene.id, { cameraMovement: event.target.value as CameraMovement })}
                        value={scene.cameraMovement}
                      >
                        <option value="static">Static</option>
                        <option value="zoom">Zoom</option>
                        <option value="pan">Pan</option>
                      </select>
                    </label>
                    <label className="form-field affiliate-field">
                      <span>Transition</span>
                      <select
                        onChange={(event) => editScene(scene.id, { transition: event.target.value as SceneTransition })}
                        value={scene.transition}
                      >
                        <option value="cut">Cut</option>
                        <option value="fade">Fade</option>
                        <option value="dissolve">Dissolve</option>
                        <option value="slide">Slide</option>
                        <option value="wipe">Wipe</option>
                        <option value="zoom">Zoom</option>
                        <option value="whip">Whip pan</option>
                        <option value="glitch">Glitch</option>
                        <option value="spin">Spin</option>
                        <option value="flash">Flash</option>
                        <option value="iris">Iris</option>
                        <option value="blur">Blur</option>
                        <option value="drop">Drop</option>
                      </select>
                    </label>
                    <label className="form-field affiliate-field">
                      <span>Visual style</span>
                      <select
                        onChange={(event) => editScene(scene.id, { style: event.target.value as SceneStyle })}
                        value={scene.style ?? 'standard'}
                      >
                        <option value="standard">Standard \u2014 teks di bawah</option>
                        <option value="hook">Hook \u2014 teks besar di tengah</option>
                        <option value="feature">Feature \u2014 teks dalam kartu</option>
                        <option value="endcard">End card \u2014 penutup + CTA</option>
                      </select>
                    </label>
                    {sceneFieldLabels.map(({ key, label }) => (
                      <label className={`form-field affiliate-field${key === 'visualDescription' ? ' full-width' : ''}`} key={key}>
                        <span>{label}</span>
                        <textarea
                          maxLength={key === 'narration' ? 3000 : 1200}
                          onChange={(event) => editScene(scene.id, { [key]: event.target.value })}
                          rows={2}
                          value={scene[key]}
                        />
                      </label>
                    ))}
                  </div>
                </article>
              ))}
            </div>
          ) : (
            <div className="affiliate-stage-empty">
              <span className="empty-icon"><Clapperboard size={20} /></span>
              <strong>No scenes in this storyboard yet.</strong>
              <span>Generate scenes from your script, or add a scene to begin.</span>
            </div>
          )}
          <button className="button button-secondary affiliate-add-scene" disabled={workflow.scenes.length >= 20} onClick={addScene} type="button">
            <Plus size={15} /> Add scene
          </button>
        </section>
      )}

      {activeStage === 'preview' && (
        <section className="affiliate-stage-panel affiliate-preview-stage">
          <div className="affiliate-stage-heading">
            <span className="affiliate-section-index">04</span>
            <div>
              <h2>Storyboard preview.</h2>
              <p>A scene-by-scene 9:16 planning preview — not a rendered video.</p>
            </div>
            <span className="affiliate-preview-label"><span /> PREVIEW</span>
          </div>
          {currentScene ? (
            <div className="affiliate-preview-layout">
              <div className="affiliate-phone-wrap">
                <span className="affiliate-preview-device-label">9:16 STORYBOARD PREVIEW</span>
                <div className={`affiliate-phone-frame motion-${currentScene.cameraMovement}`} key={currentScene.id}>
                  {currentPreview ? (
                    <img alt={workflow.photos.find((photo) => photo.id === currentScene.imageId)?.fileName || 'Selected product'} src={currentPreview} />
                  ) : (
                    <div className="affiliate-preview-image-empty">
                      <ImagePlus size={27} />
                      <span>Select a product image in the storyboard</span>
                    </div>
                  )}
                  <div className="affiliate-preview-gradient" />
                  <div className="affiliate-preview-scene-copy">
                    <span>{String(previewIndex + 1).padStart(2, '0')} / {String(workflow.scenes.length).padStart(2, '0')}</span>
                    <strong>{currentScene.onScreenText || currentScene.title}</strong>
                    {currentScene.narration && <small>{currentScene.narration}</small>}
                  </div>
                  <span className="affiliate-preview-duration">{currentScene.duration}s</span>
                </div>
                <span className="affiliate-preview-no-render">Storyboard preview only · MP4 rendering is a separate step</span>
              </div>
              <div className="affiliate-preview-controls">
                <span className="eyebrow">SCENE NAVIGATION</span>
                <h3>{currentScene.title}</h3>
                <p>{currentScene.visualDescription}</p>
                <div className="affiliate-preview-meta">
                  <span><Clock3 size={14} /> {formatSeconds(currentScene.duration)}</span>
                  <span><Clapperboard size={14} /> {currentScene.cameraMovement}</span>
                  <span>{currentScene.transition} transition</span>
                </div>
                <div className="affiliate-preview-nav">
                  <button
                    className="button button-secondary"
                    disabled={previewIndex <= 0}
                    onClick={() => setPreviewIndex((index) => Math.max(0, index - 1))}
                    type="button"
                  >
                    <ArrowLeft size={14} /> Previous scene
                  </button>
                  <button
                    className="button button-primary"
                    disabled={previewIndex >= workflow.scenes.length - 1}
                    onClick={() => setPreviewIndex((index) => Math.min(workflow.scenes.length - 1, index + 1))}
                    type="button"
                  >
                    Next scene <ArrowRight size={14} />
                  </button>
                </div>
                <div className="affiliate-preview-scene-picker">
                  {workflow.scenes.map((scene, index) => (
                    <button
                      aria-label={`Preview scene ${index + 1}`}
                      aria-pressed={index === previewIndex}
                      className={index === previewIndex ? 'selected' : ''}
                      key={scene.id}
                      onClick={() => setPreviewIndex(index)}
                      type="button"
                    >
                      {index + 1}
                    </button>
                  ))}
                </div>
                <div className="affiliate-preview-total"><Clock3 size={15} /> Total storyboard duration <strong>{formatSeconds(totalSceneDuration)}</strong></div>
              </div>
            </div>
          ) : (
            <div className="affiliate-stage-empty">
              <span className="empty-icon"><Clapperboard size={20} /></span>
              <strong>Your storyboard preview will appear here.</strong>
              <span>Generate at least one scene before opening the preview.</span>
            </div>
          )}
        </section>
      )}

      {activeStage === 'render' && (
        <section className="affiliate-stage-panel affiliate-render-stage">
          <div className="affiliate-stage-heading">
            <span className="affiliate-section-index">05</span>
            <div>
              <h2>Render the video.</h2>
              <p>Render the saved storyboard with Lemo-Opuscar Cinematic Engine V1. This creates a real H.264 MP4.</p>
            </div>
            <span className="affiliate-preview-label"><span /> CINEMATIC ENGINE</span>
          </div>

          {renderError && <StatusNotice message={renderError} />}
          {productionSpecificationError && <StatusNotice message={productionSpecificationError} />}

          <div className="affiliate-render-specs">
            <span><strong>1080 × 1920</strong><small>Portrait · 9:16</small></span>
            <span><strong>24 FPS</strong><small>H.264 MP4</small></span>
            <span><strong>{formatSeconds(totalSceneDuration)}</strong><small>Storyboard duration</small></span>
            <span><strong>{workflow.scenes.length} scenes</strong><small>Saved order</small></span>
          </div>

          <div className="affiliate-audio-panel">
            <div className="affiliate-audio-heading">
              <div>
                <h3>Audio tracks</h3>
                <p>Optional local files. Lemo Studio copies them into project storage and leaves your originals unchanged.</p>
              </div>
              <span>WAV · MP3 · M4A · AAC</span>
            </div>
            {audioError && <StatusNotice message={audioError} />}
            <div className="affiliate-audio-grid">
              <section className="affiliate-audio-track">
                <div className="affiliate-audio-track-heading"><Mic2 size={15} /><h4>Voice-over</h4></div>
                {workflow.audio.voiceOver ? (
                  <div className="affiliate-audio-selected">
                    <div><strong>{workflow.audio.voiceOver.fileName}</strong><small>{formatBytes(workflow.audio.voiceOver.sizeBytes)} · {workflow.audio.voiceOver.contentType}</small></div>
                    <button aria-label="Remove voice-over" className="icon-button" onClick={() => removeAudio('voiceOver')} type="button"><X size={14} /></button>
                  </div>
                ) : <p className="affiliate-audio-empty">No voice-over selected.</p>}
                <label className="affiliate-upload-button affiliate-audio-select">
                  <Upload size={13} /> {workflow.audio.voiceOver ? 'Replace voice-over' : 'Choose voice-over'}
                  <input aria-label="Choose voice-over audio" accept={audioAccept} onChange={(event) => void handleAudioUpload(event, 'voiceOver')} type="file" />
                </label>
                <div className="affiliate-tts-box">
                  <label className="affiliate-audio-control">
                    <span>Suara narasi AI (Gemini)</span>
                    <select
                      aria-label="Pilih suara AI"
                      onChange={(event) => {
                        ttsTouchedRef.current = true
                        setTtsVoice(event.target.value)
                        saveTtsVoice(event.target.value)
                      }}
                      value={ttsVoice}
                    >
                      {ttsVoiceOptions.map((voice) => (
                        <option key={voice.name} value={voice.name}>{voice.label}</option>
                      ))}
                    </select>
                  </label>
                  {suggestTtsVoice(workflow) && !hasSavedTtsVoice() && (
                    <p className="affiliate-facts-note">Suara di atas disarankan otomatis dari target penonton produk — ganti saja kalau kurang cocok.</p>
                  )}
                  <button
                    className="button button-secondary"
                    disabled={generatingTts || saving}
                    onClick={() => void generateVoiceOver()}
                    type="button"
                  >
                    <Mic2 size={14} /> {generatingTts ? 'Membuat suara\u2026' : 'Buat suara dari narasi'}
                  </button>
                  {ttsMessage && (
                    <p className="affiliate-facts-note" role="status">{ttsMessage}</p>
                  )}
                  {!workflow.script && (
                    <p className="affiliate-facts-note">Generate script dulu di tahap Script \u2014 suaranya dibuat dari teks narasi.</p>
                  )}
                </div>
                <label className="affiliate-audio-control">
                  <span>Voice-over volume <strong>{workflow.audio.voiceOverVolume}%</strong></span>
                  <input
                    max={100}
                    min={0}
                    onChange={(event) => updateAudioSettings({ voiceOverVolume: Number(event.target.value) })}
                    type="range"
                    value={workflow.audio.voiceOverVolume}
                  />
                </label>
                <label className="affiliate-audio-control affiliate-audio-offset">
                  <span>Start offset</span>
                  <span className="affiliate-audio-number"><input
                    aria-label="Voice-over start offset in seconds"
                    max={600}
                    min={0}
                    onChange={(event) => updateAudioSettings({ voiceOverStartOffsetMs: offsetMilliseconds(event.target.value) })}
                    step={0.1}
                    type="number"
                    value={(workflow.audio.voiceOverStartOffsetMs / 1000).toFixed(1)}
                  /> sec</span>
                </label>
              </section>

              <section className="affiliate-audio-track">
                <div className="affiliate-audio-track-heading"><Music2 size={15} /><h4>Background music</h4></div>
                {workflow.audio.music ? (
                  <div className="affiliate-audio-selected">
                    <div><strong>{workflow.audio.music.fileName}</strong><small>{formatBytes(workflow.audio.music.sizeBytes)} · {workflow.audio.music.contentType}</small></div>
                    <button aria-label="Remove background music" className="icon-button" onClick={() => removeAudio('music')} type="button"><X size={14} /></button>
                  </div>
                ) : <p className="affiliate-audio-empty">No background music selected.</p>}
                <label className="affiliate-upload-button affiliate-audio-select">
                  <Upload size={13} /> {workflow.audio.music ? 'Replace music' : 'Choose background music'}
                  <input aria-label="Choose background music" accept={audioAccept} onChange={(event) => void handleAudioUpload(event, 'music')} type="file" />
                </label>
                <label className="affiliate-audio-control">
                  <span>Music volume <strong>{workflow.audio.musicVolume}%</strong></span>
                  <input
                    max={100}
                    min={0}
                    onChange={(event) => updateAudioSettings({ musicVolume: Number(event.target.value) })}
                    type="range"
                    value={workflow.audio.musicVolume}
                  />
                </label>
                <label className="affiliate-audio-control affiliate-audio-fades">
                  <span>Fade in <strong>{workflow.audio.musicFadeInSeconds}s</strong></span>
                  <input
                    max={10}
                    min={0}
                    onChange={(event) => updateAudioSettings({ musicFadeInSeconds: Number(event.target.value) })}
                    type="range"
                    value={workflow.audio.musicFadeInSeconds}
                  />
                </label>
                <label className="affiliate-audio-control affiliate-audio-fades">
                  <span>Fade out <strong>{workflow.audio.musicFadeOutSeconds}s</strong></span>
                  <input
                    max={10}
                    min={0}
                    onChange={(event) => updateAudioSettings({ musicFadeOutSeconds: Number(event.target.value) })}
                    type="range"
                    value={workflow.audio.musicFadeOutSeconds}
                  />
                </label>
                <label className="affiliate-audio-control affiliate-audio-offset">
                  <span>Start offset</span>
                  <span className="affiliate-audio-number"><input
                    aria-label="Music start offset in seconds"
                    max={600}
                    min={0}
                    onChange={(event) => updateAudioSettings({ musicStartOffsetMs: offsetMilliseconds(event.target.value) })}
                    step={0.1}
                    type="number"
                    value={(workflow.audio.musicStartOffsetMs / 1000).toFixed(1)}
                  /> sec</span>
                </label>
              </section>
            </div>
            <p className="affiliate-audio-mix-note">Music defaults to 18% volume; a limiter helps prevent clipping when tracks are mixed.</p>
          </div>

          <div className="affiliate-render-actions">
            <button
              className="button button-secondary"
              disabled={
                !desktop
                || saving
                || loadingWorkflow
                || creatingProductionSpecification
                || productionSpecificationStatus === 'loading'
                || productionSpecificationStatus === 'error'
                || !workflow.scenes.length
              }
              onClick={() => void openProductionSpecificationReview()}
              type="button"
            >
              {creatingProductionSpecification
                ? <><span className="loading-spinner" /> Preparing review…</>
                : <><Sparkles size={15} /> {productionSpecificationStatus === 'available'
                  ? 'Open saved Production Specification'
                  : 'Review & render with Motion Graphics'}</>}
            </button>
            <button
              className="button button-primary"
              disabled={rendering || saving || !workflow.scenes.length}
              onClick={() => void renderVideo()}
              type="button"
            >
              {rendering ? <><span className="loading-spinner" /> Rendering…</> : <><Clapperboard size={15} /> Render Video</>}
            </button>
            <Link className="button button-secondary" to="/settings">Configure engine</Link>
          </div>
          <p className="affiliate-audio-mix-note">
            The Motion Graphics review path copies the saved Affiliate photos and storyboard into this project’s Production Specification. The existing Affiliate render remains unchanged; its selected voice-over and music are not included in the Phase 6F render path.
          </p>

          {renderProgress && (
            <div className={`affiliate-render-status phase-${renderProgress.phase}`} role="status" aria-live="polite">
              <strong>{renderProgress.phase === 'preparing'
                ? 'Preparing assets'
                : renderProgress.phase === 'rendering'
                  ? 'Rendering with Chromium + FFmpeg'
                  : renderProgress.phase === 'complete'
                    ? 'Render complete'
                    : 'Render failed'}</strong>
              <span>{renderProgress.message}</span>
              {renderProgress.phase === 'rendering' && renderProgress.totalFrames > 0 && (
                <div className="affiliate-render-progress">
                  <progress max={renderProgress.totalFrames} value={renderProgress.currentFrame} />
                  <small>{renderProgress.currentFrame.toLocaleString()} / {renderProgress.totalFrames.toLocaleString()} frames</small>
                </div>
              )}
            </div>
          )}

          {renderResult && (
            <div className="affiliate-render-result">
              <div className="affiliate-render-result-heading">
                <div><span className="eyebrow">LATEST RENDER</span><h3>Video preview</h3></div>
                <button className="button button-secondary" disabled={openingRenderFolder} onClick={() => void openRenderFolder()} type="button">
                  <FileImage size={14} /> {openingRenderFolder ? 'Opening…' : 'Open Output Folder'}
                </button>
              </div>
              <video
                className="affiliate-render-video"
                controls
                preload="metadata"
                ref={renderVideoRef}
                src={convertFileSrc(renderResult.outputPath)}
                onError={(event) => handlePreviewError(event.currentTarget)}
              />
              {previewDiagnostics?.outputPath === renderResult.outputPath && (
                <div className="affiliate-preview-diagnostics" role="alert">
                  <strong>{previewDiagnostics.name} ({previewDiagnostics.code})</strong>
                  <span>{previewDiagnostics.message}</span>
                  <details>
                    <summary>Playback diagnostics</summary>
                    <code>Source: {previewDiagnostics.source}</code>
                    <code>networkState {previewDiagnostics.networkState} · readyState {previewDiagnostics.readyState}</code>
                    <code>MP4 {previewDiagnostics.mp4Support || 'unsupported'} · H.264 {previewDiagnostics.h264Support || 'unsupported'} · AAC {previewDiagnostics.aacSupport || 'unsupported'}</code>
                  </details>
                </div>
              )}
              <div className="affiliate-render-file-details">
                <span>{renderResult.width} × {renderResult.height} · {renderResult.fps} FPS · {formatSeconds(renderResult.durationSeconds)}</span>
                <span>{renderResult.hasAudio ? 'Audio stream included' : 'Video-only MP4 · no voice-over or music source was attached'}</span>
                <code>{renderResult.outputPath}</code>
              </div>
            </div>
          )}
          {!renderResult && !rendering && (
            <div className="affiliate-render-empty">
              No MP4 has been rendered for this project yet. Your saved storyboard remains unchanged by rendering.
            </div>
          )}
        </section>
      )}

      <footer className="affiliate-workflow-footer">
        <div className="affiliate-footer-status">
          {saving ? (
            <><span className="loading-spinner" /> Saving project…</>
          ) : saveMessage ? (
            <><span className="connection-dot" /> {saveMessage}</>
          ) : currentProjectId ? (
            <><span className="connection-dot" /> Saved project · {projectTitle}</>
          ) : (
            <><span className="affiliate-footer-dot" /> Your project saves locally</>
          )}
        </div>
        <div className="affiliate-footer-actions">
          {activeStageIndex > 0 && (
            <button
              className="button button-secondary"
              disabled={saving}
              onClick={() => void selectStage(affiliateStages[activeStageIndex - 1].id)}
              type="button"
            >
              <ArrowLeft size={14} /> Previous
            </button>
          )}
          <button
            className="button button-secondary affiliate-save-button"
            disabled={saving || loadingWorkflow || !workflow.product.productName.trim()}
            onClick={() => void saveCurrentProgress()}
            type="button"
          >
            <Save size={14} /> Save progress
          </button>
          {activeStage !== 'preview' && activeStage !== 'render' ? (
            <button className="button button-primary" disabled={saving || loadingWorkflow} onClick={() => void continueToNextStage()} type="button">
              Save & continue <ArrowRight size={14} />
            </button>
          ) : activeStage === 'preview' ? (
            <button className="button button-primary" disabled={saving} onClick={() => void continueToNextStage()} type="button">
              Save & continue to Render <ArrowRight size={14} />
            </button>
          ) : null}
        </div>
      </footer>

      {currentProjectId && (
        <div className="affiliate-workflow-backlink">
          <Link className="text-link" to="/projects">
            <ArrowLeft size={14} /> All my projects
          </Link>
        </div>
      )}
    </div>
  )
}
