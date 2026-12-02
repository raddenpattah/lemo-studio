import { invoke } from '@tauri-apps/api/core'

const enginePathKey = 'lemo-studio.cinematic-engine-path'
const ffmpegDirectoryKey = 'lemo-studio.ffmpeg-directory'

export interface CinematicRenderSettings {
  enginePath: string
  ffmpegDirectory: string
}

export interface AffiliateRenderResult {
  outputPath: string
  outputDirectory: string
  width: number
  height: number
  fps: number
  durationSeconds: number
  hasAudio: boolean
  createdAt: number
}

export interface AffiliateRenderProgress {
  projectId: number
  phase: 'preparing' | 'rendering' | 'complete' | 'failed'
  currentFrame: number
  totalFrames: number
  message: string
}

export function getCinematicRenderSettings(): CinematicRenderSettings {
  if (typeof localStorage === 'undefined') {
    return { enginePath: '', ffmpegDirectory: '' }
  }
  return {
    enginePath: localStorage.getItem(enginePathKey) ?? '',
    ffmpegDirectory: localStorage.getItem(ffmpegDirectoryKey) ?? '',
  }
}

export function saveCinematicRenderSettings(settings: CinematicRenderSettings) {
  localStorage.setItem(enginePathKey, settings.enginePath.trim())
  localStorage.setItem(ffmpegDirectoryKey, settings.ffmpegDirectory.trim())
}

export function renderAffiliateVideo(projectId: number, settings: CinematicRenderSettings) {
  return invoke<AffiliateRenderResult>('render_affiliate_video', {
    projectId,
    enginePath: settings.enginePath,
    ffmpegDirectory: settings.ffmpegDirectory,
  })
}

export function getLatestAffiliateRender(projectId: number) {
  return invoke<AffiliateRenderResult | null>('get_latest_affiliate_render', { projectId })
}

export function openAffiliateRenderFolder(projectId: number) {
  return invoke<void>('open_affiliate_render_folder', { projectId })
}
