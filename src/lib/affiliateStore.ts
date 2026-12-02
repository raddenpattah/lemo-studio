import { invoke } from '@tauri-apps/api/core'
import type {
  AffiliateWorkflow,
  NewAffiliateAudioUpload,
  NewProductPhoto,
} from '../types/affiliate'

export function getAffiliateWorkflow(projectId: number) {
  return invoke<AffiliateWorkflow | null>('get_affiliate_workflow', { projectId })
}

export function saveAffiliateWorkflow(
  projectId: number,
  workflow: AffiliateWorkflow,
  uploads: NewProductPhoto[],
  audioUploads: NewAffiliateAudioUpload[],
) {
  return invoke<AffiliateWorkflow>('save_affiliate_workflow', {
    projectId,
    workflow,
    uploads,
    audioUploads,
  })
}

export function readAffiliatePhoto(projectId: number, imageId: string) {
  return invoke<string>('read_affiliate_photo', { projectId, imageId })
}
