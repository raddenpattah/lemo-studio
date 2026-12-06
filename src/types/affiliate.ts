import type { Project } from './project'

export type AffiliateStage = 'product' | 'script' | 'storyboard' | 'preview'
export type AffiliateWorkflowStep = AffiliateStage | 'render'
export type CameraMovement = 'zoom' | 'pan' | 'static'
export type SceneTransition = 'cut' | 'fade' | 'dissolve' | 'slide' | 'wipe' | 'zoom' | 'whip' | 'glitch' | 'spin' | 'flash' | 'iris' | 'blur' | 'drop'
export type VideoDuration = 15 | 20 | 30 | 60

export interface ProductBrief {
  productName: string
  category: string
  description: string
  price: string
  features: string
  targetAudience: string
  callToAction: string
  duration: VideoDuration
  aspectRatio: '9:16'
}

export interface ProductPhoto {
  id: string
  fileName: string
  contentType: string
}

export type AffiliateAudioKind = 'voiceOver' | 'music'
export type AffiliateAudioContentType = 'audio/wav' | 'audio/mpeg' | 'audio/mp4' | 'audio/aac'

export interface AffiliateAudioAsset {
  id: string
  fileName: string
  contentType: AffiliateAudioContentType
  sizeBytes: number
  durationSeconds?: number
}

export interface AffiliateAudioSettings {
  voiceOver: AffiliateAudioAsset | null
  music: AffiliateAudioAsset | null
  voiceOverVolume: number
  musicVolume: number
  voiceOverStartOffsetMs: number
  musicStartOffsetMs: number
  musicFadeInSeconds: number
  musicFadeOutSeconds: number
}

export interface AdScript {
  hook: string
  productIntroduction: string
  mainBenefits: string
  supportingInformation: string
  closingCta: string
  narration: string
}

export type SceneStyle = 'standard' | 'hook' | 'feature' | 'endcard'

export interface StoryboardScene {
  id: string
  title: string
  duration: number
  imageId: string | null
  visualDescription: string
  cameraMovement: CameraMovement
  onScreenText: string
  narration: string
  transition: SceneTransition
  style?: SceneStyle
}

export interface AffiliateWorkflow {
  product: ProductBrief
  photos: ProductPhoto[]
  script: AdScript | null
  scenes: StoryboardScene[]
  audio: AffiliateAudioSettings
  motionMode?: string
  status: AffiliateStage
}

export interface NewProductPhoto {
  id: string
  fileName: string
  contentType: string
  base64Data: string
}

export interface NewAffiliateAudioUpload {
  id: string
  kind: AffiliateAudioKind
  fileName: string
  contentType: AffiliateAudioContentType
  base64Data: string
}

export interface AffiliateProject extends Project {
  workflow: AffiliateWorkflow | null
}

export const affiliateStages: { id: AffiliateWorkflowStep; label: string }[] = [
  { id: 'product', label: 'Product' },
  { id: 'script', label: 'Script' },
  { id: 'storyboard', label: 'Storyboard' },
  { id: 'preview', label: 'Preview' },
  { id: 'render', label: 'Render' },
]

export function emptyAffiliateWorkflow(productName = '', description = ''): AffiliateWorkflow {
  return {
    product: {
      productName,
      category: '',
      description,
      price: '',
      features: '',
      targetAudience: '',
      callToAction: '',
      duration: 20,
      aspectRatio: '9:16',
    },
    photos: [],
    script: null,
    scenes: [],
    motionMode: 'pastel-pop',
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
    status: 'product',
  }
}
