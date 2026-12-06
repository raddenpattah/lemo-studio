import { Check, Clapperboard, Cpu, Database, FolderOpen, KeyRound, ShieldCheck, Sparkles } from 'lucide-react'
import { useEffect, useState } from 'react'
import { PageHeading } from '../components/PageHeading'
import { useProjects } from '../context/useProjects'
import {
  getCinematicRenderSettings,
  saveCinematicRenderSettings,
} from '../lib/cinematicRenderer'
import {
  defaultGeminiModel,
  getGeminiSettings,
  saveGeminiSettings,
} from '../lib/geminiDirector'
import { listVideoGenerationProviders } from '../lib/videoGenerationStore'
import type { VideoProviderDescriptor } from '../types/videoGeneration'

export function SettingsPage() {
  const { loading, error } = useProjects()
  const [videoProviders, setVideoProviders] = useState<VideoProviderDescriptor[]>([])
  const [providerError, setProviderError] = useState<string | null>(null)
  const projectStatus = loading ? 'Checking' : error ? 'Unavailable' : 'Available'
  const projectStatusClass = loading || error ? 'status-pending' : 'status-ready'
  const [enginePath, setEnginePath] = useState(() => getCinematicRenderSettings().enginePath)
  const [ffmpegDirectory, setFfmpegDirectory] = useState(() => getCinematicRenderSettings().ffmpegDirectory)
  const [renderSettingsMessage, setRenderSettingsMessage] = useState<string | null>(null)
  const [geminiApiKey, setGeminiApiKey] = useState(() => getGeminiSettings().apiKey)
  const [geminiModel, setGeminiModel] = useState(() => getGeminiSettings().model)
  const [geminiMessage, setGeminiMessage] = useState<string | null>(null)
  const rendererPathStatus = enginePath.trim() ? 'Path saved' : 'Needs setup'

  useEffect(() => {
    let active = true
    listVideoGenerationProviders()
      .then((providers) => {
        if (active) setVideoProviders(providers)
      })
      .catch((cause: unknown) => {
        if (active) setProviderError(cause instanceof Error ? cause.message : String(cause))
      })
    return () => {
      active = false
    }
  }, [])

  function saveGemini() {
    try {
      saveGeminiSettings({ apiKey: geminiApiKey, model: geminiModel })
      setGeminiMessage('Gemini settings saved on this device.')
    } catch (cause) {
      setGeminiMessage(cause instanceof Error ? cause.message : String(cause))
    }
  }

  function saveRenderSettings() {
    try {
      saveCinematicRenderSettings({ enginePath, ffmpegDirectory })
      setRenderSettingsMessage('Rendering paths saved on this device.')
    } catch (cause) {
      setRenderSettingsMessage(cause instanceof Error ? cause.message : String(cause))
    }
  }

  return (
    <div className="settings-page">
      <PageHeading
        eyebrow="YOUR STUDIO"
        title="Settings & AI providers"
        description="A clear view of what is — and isn't — connected to Lemo Studio."
      />
      <div className="settings-grid">
        <section className="settings-card">
          <div className="settings-card-heading">
            <span className="settings-icon"><Database size={18} /></span>
            <div><h2>Project storage</h2><p>Where your project details live.</p></div>
          </div>
          <div className="settings-detail-row">
            <span><span className="setting-status-dot" /> Local SQLite database</span>
            <strong>On this device</strong>
          </div>
          <div className="settings-card-note"><ShieldCheck size={15} /> Project metadata stays on your computer. There is no account or cloud sync.</div>
        </section>

        <section className="settings-card">
          <div className="settings-card-heading">
            <span className="settings-icon violet"><Sparkles size={18} /></span>
            <div><h2>AI providers</h2><p>Connect an AI service only when you choose to.</p></div>
          </div>
          {providerError ? (
            <div className="provider-empty" role="alert">
              <span className="provider-empty-icon"><KeyRound size={17} /></span>
              <span><strong>Provider status unavailable</strong><small>{providerError}</small></span>
            </div>
          ) : videoProviders.length === 0 ? (
            <div className="provider-empty">
              <span className="provider-empty-icon"><KeyRound size={17} /></span>
              <span><strong>No video providers registered</strong><small>No API keys are stored or used.</small></span>
              <span className="provider-status">NOT SET UP</span>
            </div>
          ) : (
            <div className="provider-list">
              {videoProviders.map((provider) => (
                <article className="provider-entry" key={provider.id}>
                  <div className="provider-entry-heading">
                    <span className="provider-empty-icon"><Sparkles size={16} /></span>
                    <span><strong>{provider.displayName}</strong><small>{provider.id}</small></span>
                    <span className="provider-status">{provider.mockOnly ? 'MOCK ONLY' : provider.availability.toUpperCase()}</span>
                  </div>
                  <div className="provider-entry-details">
                    <p><strong>Models:</strong> {provider.capabilities.models.join(', ')}</p>
                    <p><strong>Configuration:</strong> {provider.configurationStatus.replaceAll('_', ' ')}</p>
                    <p><strong>Modes:</strong> {provider.capabilities.modes.map((mode) => mode === 'imageToVideo' ? 'image-to-video' : 'text-to-video').join(', ')}</p>
                    <p><strong>Output:</strong> {provider.capabilities.aspectRatios.join(', ')} · {provider.capabilities.resolutions.join(', ')} · {provider.capabilities.minDurationSeconds}–{provider.capabilities.maxDurationSeconds}s</p>
                    <p><strong>Audio generation:</strong> {provider.capabilities.supportsAudioGeneration ? 'Supported' : 'Not supported'}</p>
                    {provider.id === 'huggingface_wan22' && (
                      <div className="provider-mock-notice" role="note">
                        <strong>Mock Only</strong>
                        <span>Live generation unavailable</span>
                        <span>Image upload unavailable</span>
                        <span>ZeroGPU usage inactive</span>
                      </div>
                    )}
                    {provider.pricing && (
                      <>
                        <p><strong>Reference pricing:</strong> {provider.pricing.ratesPerSecond.map((rate) => `${rate.resolution} $${rate.usdPerSecond.toFixed(3)}/s`).join(' · ')}</p>
                        <small className="provider-pricing-note">{provider.pricing.note} <a href={provider.pricing.sourceUrl} rel="noreferrer" target="_blank">Official pricing</a></small>
                      </>
                    )}
                  </div>
                </article>
              ))}
            </div>
          )}
          <div className="settings-card-note"><Check size={15} /> Gemini and WAN 2.2 are mock-only. Live video generation and external requests are disabled; no API key or ZeroGPU usage is enabled in this build.</div>
        </section>

        <section className="settings-card">
          <div className="settings-card-heading">
            <span className="settings-icon"><Sparkles size={18} /></span>
            <div><h2>Gemini AI — script & storyboard</h2><p>Let Gemini write the script and direct the storyboard from your product brief.</p></div>
          </div>
          <label className="form-field render-setting-field">
            <span>Gemini API key</span>
            <input
              autoCapitalize="off"
              autoCorrect="off"
              onChange={(event) => {
                setGeminiApiKey(event.target.value)
                setGeminiMessage(null)
              }}
              placeholder="Your Google AI Studio API key"
              spellCheck={false}
              type="password"
              value={geminiApiKey}
            />
            <small>Get a free key from Google AI Studio (aistudio.google.com). The key is stored only in this browser profile on this device.</small>
          </label>
          <label className="form-field render-setting-field">
            <span>Model</span>
            <input
              autoCapitalize="off"
              autoCorrect="off"
              onChange={(event) => {
                setGeminiModel(event.target.value)
                setGeminiMessage(null)
              }}
              placeholder={defaultGeminiModel}
              spellCheck={false}
              value={geminiModel}
            />
            <small>Default: {defaultGeminiModel}. The free tier is enough for script and storyboard generation.</small>
          </label>
          <div className="render-settings-footer">
            <button className="button button-secondary" onClick={saveGemini} type="button">
              <KeyRound size={14} /> Save Gemini settings
            </button>
            {geminiMessage && <span role="status">{geminiMessage}</span>}
          </div>
          <div className="settings-card-note"><ShieldCheck size={15} /> Requests go to Google only when you click a Generate button with a key saved. Without a key, the local demo generator is used and no external requests are made.</div>
        </section>

        <section className="settings-card render-settings-card">
          <div className="settings-card-heading">
            <span className="settings-icon"><Clapperboard size={18} /></span>
            <div><h2>Cinematic Engine</h2><p>Configure the local renderer and its video encoder.</p></div>
          </div>
          <label className="form-field render-setting-field">
            <span>Lemo-Opuscar repository folder</span>
            <input
              autoCapitalize="off"
              autoCorrect="off"
              onChange={(event) => {
                setEnginePath(event.target.value)
                setRenderSettingsMessage(null)
              }}
              placeholder="C:\path\to\lemo-opuscar"
              spellCheck={false}
              value={enginePath}
            />
            <small>Choose the folder containing core\render\video.mjs and node_modules\playwright-core.</small>
          </label>
          <label className="form-field render-setting-field">
            <span>FFmpeg folder <span className="optional-label">OPTIONAL IF ON PATH</span></span>
            <input
              autoCapitalize="off"
              autoCorrect="off"
              onChange={(event) => {
                setFfmpegDirectory(event.target.value)
                setRenderSettingsMessage(null)
              }}
              placeholder="C:\path\to\ffmpeg\bin"
              spellCheck={false}
              value={ffmpegDirectory}
            />
            <small>Requires FFmpeg 7+ with libx264. Audio rendering also needs an AAC encoder and ffprobe. Node.js 20+ and the matching Playwright Chromium must also be installed.</small>
          </label>
          <div className="render-settings-footer">
            <button className="button button-secondary" onClick={saveRenderSettings} type="button">
              <FolderOpen size={14} /> Save renderer settings
            </button>
            {renderSettingsMessage && <span role="status">{renderSettingsMessage}</span>}
          </div>
          <div className="settings-card-note"><ShieldCheck size={15} /> Paths are stored locally. Renders are written under this app's local project data; the engine repository is read-only.</div>
        </section>

        <section className="settings-card system-card">
          <div className="settings-card-heading">
            <span className="settings-icon muted"><Cpu size={18} /></span>
            <div><h2>Studio status</h2><p>Foundation build · Version 0.1.0</p></div>
          </div>
          <div className="system-status-rows">
            <div><span>Project metadata</span><strong className={projectStatusClass}><span /> {projectStatus}</strong></div>
            <div><span>Affiliate workflow</span><strong className="status-ready"><span /> Available</strong></div>
            <div><span>Local renderer</span><strong className="status-pending"><span /> {rendererPathStatus}</strong></div>
          </div>
        </section>
      </div>
    </div>
  )
}
