import { invoke } from '@tauri-apps/api/core'
import type {
  GenerationJob,
  GenerationJobRequest,
  GenerationRequirements,
  VideoProviderDescriptor,
} from '../types/videoGeneration'

export function listVideoGenerationProviders() {
  return invoke<VideoProviderDescriptor[]>('list_video_generation_providers')
}

export function listCompatibleVideoGenerationProviders(requirements: GenerationRequirements) {
  return invoke<VideoProviderDescriptor[]>(
    'list_compatible_video_generation_providers',
    { requirements },
  )
}

export function createVideoGenerationJob(request: GenerationJobRequest) {
  return invoke<GenerationJob>('create_video_generation_job', { request })
}

export function listVideoGenerationJobs(projectId: number) {
  return invoke<GenerationJob[]>('list_video_generation_jobs', { projectId })
}

export function queueVideoGenerationJob(jobId: number, userApprovedCost = false) {
  return invoke<GenerationJob>('queue_video_generation_job', {
    jobId,
    userApprovedCost,
  })
}

export function retryVideoGenerationJob(jobId: number) {
  return invoke<GenerationJob>('retry_video_generation_job', { jobId })
}

export function cancelVideoGenerationJob(jobId: number) {
  return invoke<GenerationJob>('cancel_video_generation_job', { jobId })
}
