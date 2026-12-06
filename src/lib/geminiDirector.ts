import type {
  AdScript,
  AffiliateWorkflow,
  CameraMovement,
  ProductBrief,
  SceneStyle,
  SceneTransition,
  StoryboardScene,
} from '../types/affiliate'
import { isMotionMode } from './motionModes'

// ---------------------------------------------------------------------------
// Gemini "director": writes the advertising script and directs the storyboard
// (scene order, photo choice, camera movement, transitions) from the product
// brief. Opt-in: nothing is sent anywhere unless the user saves their own
// Gemini API key in Settings and clicks Generate. When no key is saved, or a
// request fails, callers fall back to the local demo generator.
// ---------------------------------------------------------------------------

const apiKeyStorageKey = 'lemo-studio.gemini-api-key'
const modelStorageKey = 'lemo-studio.gemini-model'

// Moving alias, not a pinned version: Google retired gemini-2.5-flash for
// new API keys (404 "no longer available to new users", late 2026), and the
// alias always resolves to the current Flash model.
export const defaultGeminiModel = 'gemini-flash-latest'

export interface GeminiSettings {
  apiKey: string
  model: string
}

export function getGeminiSettings(): GeminiSettings {
  if (typeof localStorage === 'undefined') {
    return { apiKey: '', model: defaultGeminiModel }
  }
  return {
    apiKey: localStorage.getItem(apiKeyStorageKey) ?? '',
    model: localStorage.getItem(modelStorageKey)?.trim() || defaultGeminiModel,
  }
}

export function saveGeminiSettings(settings: GeminiSettings) {
  localStorage.setItem(apiKeyStorageKey, settings.apiKey.trim())
  localStorage.setItem(modelStorageKey, settings.model.trim() || defaultGeminiModel)
}

export function hasGeminiApiKey(): boolean {
  return getGeminiSettings().apiKey.trim().length > 0
}

// --- Gemini REST call -------------------------------------------------------

interface GeminiSchema {
  type: string
  properties?: Record<string, GeminiSchema>
  items?: GeminiSchema
  required?: string[]
  enum?: string[]
}

async function callGeminiJson<T>(
  prompt: string,
  responseSchema: GeminiSchema,
  imageDataUrl?: string,
): Promise<T> {
  const { apiKey, model } = getGeminiSettings()
  if (!apiKey) {
    throw new Error('Gemini API key belum diisi. Tambahkan di Settings & AI providers.')
  }
  const parts: Record<string, unknown>[] = [{ text: prompt }]
  if (imageDataUrl) {
    const match = /^data:([^;]+);base64,(.+)$/s.exec(imageDataUrl)
    if (match) {
      parts.push({ inlineData: { mimeType: match[1], data: match[2] } })
    }
  }
  const body = JSON.stringify({
    contents: [{ parts }],
    generationConfig: {
      temperature: 0.85,
      responseMimeType: 'application/json',
      responseSchema,
    },
  })
  // A pinned model can 404 when Google retires it for new keys (happened to
  // gemini-2.5-flash). On 404, retry once with the moving alias.
  const candidateModels = model === defaultGeminiModel ? [model] : [model, defaultGeminiModel]
  let response: Response | undefined
  for (const candidate of candidateModels) {
    try {
      response = await fetch(
        `https://generativelanguage.googleapis.com/v1beta/models/${encodeURIComponent(candidate)}:generateContent`,
        {
          method: 'POST',
          headers: {
            'Content-Type': 'application/json',
            'x-goog-api-key': apiKey,
          },
          body,
        },
      )
    } catch {
      throw new Error('Tidak bisa menghubungi Gemini. Periksa koneksi internet kamu.')
    }
    if (response.status !== 404) break
  }
  if (!response) {
    throw new Error('Tidak bisa menghubungi Gemini. Periksa koneksi internet kamu.')
  }
  if (response.status === 400 || response.status === 401 || response.status === 403) {
    throw new Error('API key Gemini ditolak. Periksa key dan model di Settings.')
  }
  if (response.status === 429) {
    throw new Error('Kuota Gemini (tier gratis) sedang habis. Coba lagi nanti.')
  }
  if (response.status === 404) {
    throw new Error(
      'Model Gemini tidak ditemukan untuk API key ini. Di Settings, isi model dengan "gemini-flash-latest" lalu simpan.',
    )
  }
  if (!response.ok) {
    throw new Error(`Gemini membalas dengan error ${response.status}.`)
  }
  const payload = (await response.json()) as {
    candidates?: { content?: { parts?: { text?: string }[] } }[]
  }
  const text = payload.candidates?.[0]?.content?.parts
    ?.map((part) => part.text ?? '')
    .join('')
    .trim()
  if (!text) {
    throw new Error('Gemini tidak mengembalikan teks. Coba generate ulang.')
  }
  try {
    return JSON.parse(text) as T
  } catch {
    throw new Error('Jawaban Gemini tidak bisa dibaca. Coba generate ulang.')
  }
}

// --- Shared brief context ---------------------------------------------------

function briefContext(workflow: AffiliateWorkflow): string {
  const { product } = workflow
  const lines = [
    `Nama produk: ${product.productName || '(belum diisi)'}`,
    `Kategori: ${product.category || '(tidak disebutkan)'}`,
    `Deskripsi: ${product.description || '(tidak ada)'}`,
    `Fitur/keunggulan (dari penjual): ${product.features || '(tidak ada)'}`,
    `Harga: ${product.price || '(tidak disebutkan)'}`,
    `Target penonton: ${product.targetAudience || 'umum'}`,
    `Call to action yang diinginkan: ${product.callToAction || 'Lihat informasi produk selengkapnya'}`,
    `Durasi video: ${product.duration} detik (vertikal 9:16 untuk TikTok/Reels/Shorts)`,
  ]
  return lines.join('\n')
}

const honestyRules = [
  'ATURAN KERAS:',
  '- Hanya gunakan fakta dari brief. JANGAN mengarang diskon, testimoni, sertifikasi, angka, atau klaim medis/kesehatan yang tidak ada di brief.',
  '- Bahasa Indonesia yang natural dan santai, seperti kreator TikTok asli — bukan bahasa iklan kaku.',
  '- Hindari kata-kata klise kosong seperti "revolusioner", "terbaik di dunia", "wajib punya" tanpa alasan konkret.',
].join('\n')

// --- Brief auto-fill --------------------------------------------------------

export type BriefDraft = Pick<
  ProductBrief,
  'category' | 'description' | 'features' | 'targetAudience' | 'callToAction'
>

const briefSchema: GeminiSchema = {
  type: 'OBJECT',
  properties: {
    category: { type: 'STRING' },
    description: { type: 'STRING' },
    features: { type: 'STRING' },
    targetAudience: { type: 'STRING' },
    callToAction: { type: 'STRING' },
  },
  required: ['category', 'description', 'features', 'targetAudience', 'callToAction'],
}

/**
 * Draft the still-empty brief fields from the product name, whatever the
 * user already typed, and (when available) the first product photo.
 * Price is deliberately never generated — it must come from the seller.
 */
export async function generateBriefWithGemini(
  workflow: AffiliateWorkflow,
  photoDataUrl?: string,
): Promise<BriefDraft> {
  const { product } = workflow
  const known = [
    `Nama produk: ${product.productName || '(belum diisi)'}`,
    product.category ? `Kategori (dari pengguna): ${product.category}` : 'Kategori: (kosong)',
    product.description ? `Deskripsi (dari pengguna): ${product.description}` : 'Deskripsi: (kosong)',
    product.features ? `Fitur (dari pengguna): ${product.features}` : 'Fitur: (kosong)',
    product.targetAudience ? `Target penonton (dari pengguna): ${product.targetAudience}` : 'Target penonton: (kosong)',
    product.callToAction ? `Call to action (dari pengguna): ${product.callToAction}` : 'Call to action: (kosong)',
    `Durasi video: ${product.duration} detik`,
  ].join('\n')
  const prompt = [
    'Kamu adalah asisten riset produk untuk video afiliasi berbahasa Indonesia.',
    'Lengkapi draf brief produk berikut berdasarkan nama produk, isian pengguna, dan foto produk bila terlampir.',
    '',
    known,
    '',
    'ATURAN KERAS:',
    '- Informasi dari pengguna adalah fakta; jangan diubah maknanya.',
    '- Untuk kolom kosong, tulis draf yang masuk akal untuk JENIS produk ini dan konsisten dengan foto. Ini draf awal yang akan diperiksa manusia — tetap hindari klaim spesifik yang tidak bisa diverifikasi: jangan mengarang harga, angka/spesifikasi teknis, sertifikasi, garansi, atau klaim medis/kesehatan.',
    '- features: 3-5 baris, satu fitur per baris, tanpa nomor atau bullet. Fokus pada manfaat yang relevan untuk pembeli.',
    '- description: 2-3 kalimat natural tentang produk dan kegunaannya.',
    '- category: kategori produk singkat, misalnya "Skincare", "Dapur", "Fashion".',
    '- targetAudience: siapa yang paling cocok membeli, 1 frasa singkat.',
    '- callToAction: 1 kalimat ajakan ringan khas video afiliasi TikTok. Tombol keranjang belanja ada di KIRI BAWAH layar — sebut posisinya, contoh: "Klik keranjang di kiri bawah buat cek harganya". Jangan menulis "keranjang kuning".',
    '- Bahasa Indonesia yang natural.',
    '',
    'Balas HANYA dengan JSON sesuai skema.',
  ].join('\n')

  const result = await callGeminiJson<BriefDraft>(prompt, briefSchema, photoDataUrl)
  return {
    category: String(result.category ?? '').trim(),
    description: String(result.description ?? '').trim(),
    features: String(result.features ?? '').trim(),
    targetAudience: String(result.targetAudience ?? '').trim(),
    callToAction: String(result.callToAction ?? '').trim(),
  }
}

// --- Text to speech ---------------------------------------------------------

const ttsVoiceStorageKey = 'lemo-studio.tts-voice'

export const ttsVoiceOptions: { name: string; label: string }[] = [
  { name: 'Kore', label: 'Kore — tegas (wanita)' },
  { name: 'Aoede', label: 'Aoede — santai (wanita)' },
  { name: 'Leda', label: 'Leda — muda (wanita)' },
  { name: 'Puck', label: 'Puck — ceria (pria)' },
  { name: 'Charon', label: 'Charon — informatif (pria)' },
  { name: 'Fenrir', label: 'Fenrir — bersemangat (pria)' },
]

export function getTtsVoice(): string {
  if (typeof localStorage === 'undefined') return 'Kore'
  const saved = localStorage.getItem(ttsVoiceStorageKey)
  return ttsVoiceOptions.some((voice) => voice.name === saved) ? (saved as string) : 'Kore'
}

export function saveTtsVoice(name: string) {
  localStorage.setItem(ttsVoiceStorageKey, name)
}

export function hasSavedTtsVoice(): boolean {
  if (typeof localStorage === 'undefined') return false
  const saved = localStorage.getItem(ttsVoiceStorageKey)
  return ttsVoiceOptions.some((voice) => voice.name === saved)
}

const femaleVoiceSignals = ['wanita', 'cewek', 'perempuan', 'ibu', 'mama', 'bunda', 'istri', 'putri']
const maleVoiceSignals = ['pria', 'cowok', 'cowo', 'laki-laki', 'lelaki', 'bapak', 'ayah', 'suami', 'putra']

/**
 * Suggest a narration voice matching the product's audience: women's
 * products get a female voice, men's products a male one. Returns null when
 * the brief gives no clear signal, so the caller's default applies.
 */
export function suggestTtsVoice(workflow: AffiliateWorkflow): string | null {
  const { product } = workflow
  const text = `${product.targetAudience} ${product.category} ${product.productName}`.toLowerCase()
  const female = femaleVoiceSignals.some((word) => text.includes(word))
  const male = maleVoiceSignals.some((word) => text.includes(word))
  if (male && !female) return 'Puck'
  if (female && !male) return 'Kore'
  return null
}

// Dedicated TTS models — the regular Flash models cannot return audio.
// Tried in order; a 404 (model retired / not enabled for this key) moves on
// to the next candidate.
const ttsModelCandidates = ['gemini-3.1-flash-tts-preview', 'gemini-2.5-flash-preview-tts']

function base64ToBytes(base64: string): Uint8Array {
  const binary = atob(base64)
  const bytes = new Uint8Array(binary.length)
  for (let index = 0; index < binary.length; index += 1) {
    bytes[index] = binary.charCodeAt(index)
  }
  return bytes
}

/** Wrap raw 16-bit mono PCM in a minimal WAV container. */
function pcmToWav(pcm: Uint8Array, sampleRate: number): Uint8Array {
  const wav = new Uint8Array(44 + pcm.length)
  const view = new DataView(wav.buffer)
  const writeText = (offset: number, text: string) => {
    for (let index = 0; index < text.length; index += 1) {
      view.setUint8(offset + index, text.charCodeAt(index))
    }
  }
  writeText(0, 'RIFF')
  view.setUint32(4, 36 + pcm.length, true)
  writeText(8, 'WAVE')
  writeText(12, 'fmt ')
  view.setUint32(16, 16, true)
  view.setUint16(20, 1, true) // PCM
  view.setUint16(22, 1, true) // mono
  view.setUint32(24, sampleRate, true)
  view.setUint32(28, sampleRate * 2, true) // byte rate
  view.setUint16(32, 2, true) // block align
  view.setUint16(34, 16, true) // bits per sample
  writeText(36, 'data')
  view.setUint32(40, pcm.length, true)
  wav.set(pcm, 44)
  return wav
}

export interface NarrationSpeech {
  wavBytes: Uint8Array
  durationSeconds: number
}

/**
 * Turn narration text into a spoken voice-over (WAV bytes) with Gemini TTS.
 * Uses the same API key as the script/brief generators. Language follows the
 * text — Indonesian narration is spoken in Indonesian automatically.
 */
export async function generateNarrationSpeech(
  text: string,
  voiceName: string,
): Promise<NarrationSpeech> {
  const { apiKey } = getGeminiSettings()
  if (!apiKey) {
    throw new Error('Gemini API key belum diisi. Tambahkan di Settings & AI providers.')
  }
  const body = JSON.stringify({
    contents: [{ parts: [{ text }] }],
    generationConfig: {
      responseModalities: ['AUDIO'],
      speechConfig: {
        voiceConfig: { prebuiltVoiceConfig: { voiceName } },
      },
    },
  })
  for (const model of ttsModelCandidates) {
    let response: Response
    try {
      response = await fetch(
        `https://generativelanguage.googleapis.com/v1beta/models/${encodeURIComponent(model)}:generateContent`,
        {
          method: 'POST',
          headers: {
            'Content-Type': 'application/json',
            'x-goog-api-key': apiKey,
          },
          body,
        },
      )
    } catch {
      throw new Error('Tidak bisa menghubungi Gemini. Periksa koneksi internet kamu.')
    }
    if (response.status === 404) {
      continue // model retired or not enabled for this key — try the next one
    }
    if (response.status === 400 || response.status === 401 || response.status === 403) {
      throw new Error('API key Gemini ditolak. Periksa key di Settings.')
    }
    if (response.status === 429) {
      throw new Error('Kuota Gemini (tier gratis) sedang habis. Coba lagi nanti.')
    }
    if (!response.ok) {
      throw new Error(`Gemini membalas dengan error ${response.status}.`)
    }
    const payload = (await response.json()) as {
      candidates?: {
        content?: { parts?: { inlineData?: { data?: string; mimeType?: string } }[] }
      }[]
    }
    const parts = payload.candidates?.[0]?.content?.parts ?? []
    const chunks: Uint8Array[] = []
    let sampleRate = 24000
    for (const part of parts) {
      if (part.inlineData?.data) {
        chunks.push(base64ToBytes(part.inlineData.data))
        const rateMatch = /rate=(\d+)/.exec(part.inlineData.mimeType ?? '')
        if (rateMatch) sampleRate = Number(rateMatch[1])
      }
    }
    if (!chunks.length) {
      throw new Error('Gemini tidak mengembalikan audio. Coba buat ulang.')
    }
    const pcmLength = chunks.reduce((total, chunk) => total + chunk.length, 0)
    const pcm = new Uint8Array(pcmLength)
    let offset = 0
    for (const chunk of chunks) {
      pcm.set(chunk, offset)
      offset += chunk.length
    }
    return {
      wavBytes: pcmToWav(pcm, sampleRate),
      durationSeconds: pcmLength / 2 / sampleRate,
    }
  }
  throw new Error(
    'Model text-to-speech Gemini tidak tersedia untuk API key ini. Coba lagi nanti atau periksa key di Settings.',
  )
}

// --- Script -----------------------------------------------------------------

const scriptSchema: GeminiSchema = {
  type: 'OBJECT',
  properties: {
    hook: { type: 'STRING' },
    productIntroduction: { type: 'STRING' },
    mainBenefits: { type: 'STRING' },
    supportingInformation: { type: 'STRING' },
    closingCta: { type: 'STRING' },
    narration: { type: 'STRING' },
  },
  required: ['hook', 'productIntroduction', 'mainBenefits', 'supportingInformation', 'closingCta', 'narration'],
}

export async function generateScriptWithGemini(workflow: AffiliateWorkflow): Promise<AdScript> {
  const { product } = workflow
  // Indonesian speech runs at roughly 2.2 words per second.
  const targetWords = Math.round(product.duration * 2.2)
  const prompt = [
    'Kamu adalah penulis naskah iklan video pendek (TikTok/Reels/Shorts) profesional berbahasa Indonesia.',
    'Tulis naskah iklan untuk produk berikut.',
    '',
    briefContext(workflow),
    '',
    honestyRules,
    '',
    'STRUKTUR NASKAH:',
    '- hook: 1 kalimat pembuka yang menghentikan scroll dalam 3 detik pertama (pertanyaan, pernyataan mengejutkan, atau situasi yang relatable). Maksimal 12 kata.',
    '- productIntroduction: perkenalkan produk dengan konteks pemakaian yang konkret, 1-2 kalimat.',
    '- mainBenefits: manfaat utama dari fitur di brief, ditulis sebagai pengalaman pengguna, bukan daftar spesifikasi. 2-3 kalimat.',
    '- supportingInformation: info pendukung yang ada di brief (harga bila ada, cara pakai, untuk siapa). 1-2 kalimat. Bila brief tidak punya info pendukung, tulis kalimat netral tentang memeriksa detail produk.',
    '- closingCta: ajakan bertindak yang spesifik dan ringan, 1 kalimat. Ini video afiliasi TikTok: tombol keranjang belanja ada di KIRI BAWAH layar, jadi CTA menyebut posisi itu — contoh: "Klik keranjang di kiri bawah buat cek harganya". Jangan menulis "keranjang kuning".',
    `- narration: gabungan semua bagian di atas menjadi satu teks narasi yang mengalir untuk dibacakan voice-over, total sekitar ${targetWords} kata (untuk ${product.duration} detik).`,
    '',
    'Balas HANYA dengan JSON sesuai skema.',
  ].join('\n')

  const result = await callGeminiJson<AdScript>(prompt, scriptSchema)
  const script: AdScript = {
    hook: String(result.hook ?? '').trim(),
    productIntroduction: String(result.productIntroduction ?? '').trim(),
    mainBenefits: String(result.mainBenefits ?? '').trim(),
    supportingInformation: String(result.supportingInformation ?? '').trim(),
    closingCta: String(result.closingCta ?? '').trim(),
    narration: String(result.narration ?? '').trim(),
  }
  if (!script.hook || !script.narration) {
    throw new Error('Naskah dari Gemini tidak lengkap. Coba generate ulang.')
  }
  return script
}

// --- Storyboard -------------------------------------------------------------

interface GeminiScene {
  title: string
  narration: string
  onScreenText: string
  visualDescription: string
  durationSeconds: number
  photoIndex: number
  cameraMovement: CameraMovement
  transition: SceneTransition
  style?: string
}

const sceneStyles: SceneStyle[] = ['standard', 'hook', 'feature', 'endcard']

const storyboardSchema: GeminiSchema = {
  type: 'OBJECT',
  properties: {
    scenes: {
      type: 'ARRAY',
      items: {
        type: 'OBJECT',
        properties: {
          title: { type: 'STRING' },
          narration: { type: 'STRING' },
          onScreenText: { type: 'STRING' },
          visualDescription: { type: 'STRING' },
          durationSeconds: { type: 'INTEGER' },
          photoIndex: { type: 'INTEGER' },
          cameraMovement: { type: 'STRING', enum: ['zoom', 'pan', 'static'] },
          transition: { type: 'STRING', enum: ['cut', 'fade', 'dissolve', 'slide', 'wipe', 'zoom', 'whip', 'glitch', 'spin', 'flash', 'iris', 'blur', 'drop'] },
          style: { type: 'STRING', enum: ['standard', 'hook', 'feature', 'endcard'] },
        },
        required: ['title', 'narration', 'onScreenText', 'visualDescription', 'durationSeconds', 'photoIndex', 'cameraMovement', 'transition', 'style'],
      },
    },
  },
  required: ['scenes'],
}

const cameraMovements: CameraMovement[] = ['zoom', 'pan', 'static']
const transitions: SceneTransition[] = ['cut', 'fade', 'dissolve', 'slide', 'wipe', 'zoom', 'whip', 'glitch', 'spin', 'flash', 'iris', 'blur', 'drop']

/**
 * Force whole-second scene durations to sum exactly to `totalSeconds`,
 * keeping every scene at least `minPerScene` seconds when possible.
 * Exported for tests.
 */
export function normalizeSceneDurations(durations: number[], totalSeconds: number): number[] {
  const minPerScene = 2
  const result = durations.map((value) => {
    const rounded = Math.round(Number.isFinite(value) ? value : minPerScene)
    return Math.max(1, rounded)
  })
  if (result.length === 0) return result
  let sum = result.reduce((total, value) => total + value, 0)
  // Distribute the difference evenly, one second per scene per pass, so no
  // single scene balloons or starves.
  let guard = 0
  while (sum < totalSeconds && guard < 1000) {
    guard += 1
    for (let i = 0; i < result.length && sum < totalSeconds; i += 1) {
      result[i] += 1
      sum += 1
    }
  }
  guard = 0
  while (sum > totalSeconds && guard < 1000) {
    guard += 1
    let shrunk = false
    const longestFirst = result
      .map((value, index) => ({ value, index }))
      .sort((a, b) => b.value - a.value)
    for (const { index } of longestFirst) {
      if (sum <= totalSeconds) break
      if (result[index] > minPerScene) {
        result[index] -= 1
        sum -= 1
        shrunk = true
      }
    }
    if (!shrunk) break
  }
  return result
}

export async function generateStoryboardWithGemini(
  workflow: AffiliateWorkflow,
): Promise<StoryboardScene[]> {
  const script = workflow.script
  if (!script) {
    throw new Error('Generate or add the advertising script first.')
  }
  const { product } = workflow
  const sceneCount = product.duration === 15 ? '3-4' : product.duration === 20 ? '4-5' : product.duration === 30 ? '5-6' : '7-8'
  const photoList = workflow.photos.length
    ? workflow.photos.map((photo, index) => `${index}: ${photo.fileName}`).join('\n')
    : '(belum ada foto)'
  const prompt = [
    'Kamu adalah sutradara video iklan pendek vertikal (TikTok/Reels/Shorts) berbahasa Indonesia.',
    'Susun storyboard dari naskah berikut. Kamu yang memutuskan urutan adegan, foto, gerakan kamera, dan transisi — berdasarkan isi naskah dan foto, bukan pola bergiliran.',
    '',
    briefContext(workflow),
    '',
    'NASKAH:',
    `Hook: ${script.hook}`,
    `Perkenalan: ${script.productIntroduction}`,
    `Manfaat: ${script.mainBenefits}`,
    `Info pendukung: ${script.supportingInformation}`,
    `Penutup/CTA: ${script.closingCta}`,
    `Narasi penuh: ${script.narration}`,
    '',
    'FOTO PRODUK YANG TERSEDIA (rujuk dengan nomor indeksnya):',
    photoList,
    '',
    honestyRules,
    '',
    'ATURAN STORYBOARD:',
    `- Buat ${sceneCount} adegan. Total durasi semua adegan harus ${product.duration} detik; tiap adegan bilangan bulat, minimal 2 detik.`,
    '- Adegan pertama adalah hook: durasi pendek (2-4 detik), teks layar paling kuat.',
    '- narration: potongan narasi untuk adegan itu; gabungan semua adegan harus sama dengan narasi penuh, tanpa mengubah kata-kata.',
    '- onScreenText: teks yang tampil di layar, maksimal 7 kata, boleh berbeda dari narasi (lebih ringkas dan memancing).',
    '- photoIndex: indeks foto yang paling cocok untuk adegan itu. Boleh mengulang foto bila perlu.',
    '- cameraMovement: "zoom" untuk penekanan/detail, "pan" untuk adegan yang terasa bergerak/menjelajah, "static" untuk momen tenang atau CTA. Variasikan dengan alasan, jangan berurutan sama semua.',
    '- transition: "cut" untuk tempo cepat, "dissolve" untuk perpindahan halus, "fade" lembut, "zoom" untuk penekanan dramatis, "whip" untuk energi tinggi, "glitch" untuk kesan digital, "spin" untuk kesan playful, "flash" untuk kejutan, "iris" untuk fokus ke produk, "blur" untuk perpindahan lembut, "slide"/"wipe" untuk perpindahan bersih, "drop" untuk kesan santai. Variasikan, dan jangan pakai efek heboh (whip/glitch/spin/flash) di dua adegan berurutan.',
    '- style: gaya visual adegan — variasikan supaya video tidak monoton. Adegan pertama WAJIB "hook" (teks besar di tengah layar), adegan terakhir WAJIB "endcard" (layar penutup dengan tombol CTA), adegan manfaat/detail produk pakai "feature" (teks di dalam kartu), sisanya "standard".',
    '- onScreenText adegan terakhir (endcard): CTA singkat maksimal 5 kata yang menyebut keranjang di KIRI BAWAH layar, contoh "Klik keranjang kiri bawah!". Jangan menulis "keranjang kuning".',
    '- visualDescription: 1 kalimat menjelaskan apa yang terlihat di adegan itu.',
    ...(isMotionMode(workflow.motionMode)
      ? [
          '',
          'CATATAN MODE MOTION GRAPHIC:',
          '- Video ini dirender sebagai motion graphic 2D: foto produk melayang di atas latar grafis dan teks layar bergerak kata per kata. Gerakan kamera, transisi, dan efek visual diatur oleh template mode, jadi fokuskan keputusanmu pada isi dan urutan adegan.',
          '- title: label adegan yang sangat singkat, maksimal 3 kata, karena akan tampil sebagai chip kecil di layar. Contoh: "D-Panthenol", "Tekstur Ringan", "Cara Pakai".',
          '- onScreenText: makin pendek makin kuat untuk tipografi kinetik — usahakan 3-5 kata.',
        ]
      : []),
    '',
    'Balas HANYA dengan JSON sesuai skema.',
  ].join('\n')

  const result = await callGeminiJson<{ scenes: GeminiScene[] }>(prompt, storyboardSchema)
  const rawScenes = Array.isArray(result.scenes) ? result.scenes : []
  if (rawScenes.length === 0) {
    throw new Error('Storyboard dari Gemini kosong. Coba generate ulang.')
  }
  const durations = normalizeSceneDurations(
    rawScenes.map((scene) => scene.durationSeconds),
    product.duration,
  )
  return rawScenes.map((scene, index) => {
    const photo =
      workflow.photos[scene.photoIndex] ??
      (workflow.photos.length ? workflow.photos[index % workflow.photos.length] : undefined)
    return {
      id: crypto.randomUUID(),
      title: String(scene.title || `Adegan ${index + 1}`).trim(),
      duration: durations[index],
      imageId: photo?.id ?? null,
      visualDescription: String(scene.visualDescription ?? '').trim(),
      cameraMovement: cameraMovements.includes(scene.cameraMovement) ? scene.cameraMovement : 'zoom',
      onScreenText: String(scene.onScreenText ?? '').trim(),
      narration: String(scene.narration ?? '').trim(),
      transition: transitions.includes(scene.transition) ? scene.transition : 'cut',
      style:
        index === 0
          ? 'hook'
          : index === rawScenes.length - 1 && rawScenes.length > 1
            ? 'endcard'
            : sceneStyles.includes(scene.style as SceneStyle)
              ? (scene.style as SceneStyle)
              : 'standard',
    }
  })
}
