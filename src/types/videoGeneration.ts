export type GenerationMode = 'textToVideo' | 'imageToVideo'

export type GenerationJobStatus =
  | 'draft'
  | 'queued'
  | 'submitting'
  | 'processing'
  | 'downloading'
  | 'succeeded'
  | 'failed'
  | 'cancelled'

export type ProviderCostPolicy = 'free' | 'may_incur_cost' | 'unknown'
export type ProviderAvailability = 'available' | 'unavailable'
export type ProviderConfigurationStatus = 'ready' | 'needs_configuration' | 'not_required'

export interface VideoProviderCapabilities {
  models: string[]
  modes: GenerationMode[]
  aspectRatios: string[]
  minDurationSeconds: number
  maxDurationSeconds: number
  resolutions: string[]
  supportsCancellation: boolean
  supportsAudioGeneration: boolean
}

export interface ProviderPriceRate {
  resolution: string
  usdPerSecond: number
}

export interface ProviderPricing {
  ratesPerSecond: ProviderPriceRate[]
  sourceUrl: string
  verifiedOn: string
  note: string
}

export interface ProviderCostQuota {
  estimatedCost: number | null
  currency: string | null
  quotaRemaining: number | null
  quotaUnit: string | null
}

export interface VideoProviderDescriptor {
  id: string
  displayName: string
  availability: ProviderAvailability
  configurationStatus: ProviderConfigurationStatus
  capabilities: VideoProviderCapabilities
  costPolicy: ProviderCostPolicy
  costQuota: ProviderCostQuota | null
  pricing: ProviderPricing | null
  mockOnly: boolean
}

export interface GenerationRequirements {
  mode: GenerationMode
  durationSeconds: number
  aspectRatio: string
  resolution: string
}

export interface GenerationJobRequest {
  projectId: number
  sceneId: string | null
  prompt: string
  negativePrompt: string | null
  referenceImageId: string | null
  durationSeconds: number
  aspectRatio: string
  resolution: string
  mode: GenerationMode
  providerId: string
  modelId: string
}

export interface VideoOutputMetadata {
  contentType: string
  fileSizeBytes: number
  durationSeconds: number
  width: number
  height: number
}

export interface GenerationJobError {
  code: string
  message: string
}

export interface GenerationJob {
  id: number
  request: GenerationJobRequest
  status: GenerationJobStatus
  progress: number | null
  providerJobId: string | null
  resultRelativePath: string | null
  resultMetadata: VideoOutputMetadata | null
  error: GenerationJobError | null
  retryOfJobId: number | null
  estimatedCostUsd: number | null
  costCurrency: string | null
  costApproved: boolean
  createdAt: string
  updatedAt: string
  finishedAt: string | null
}
