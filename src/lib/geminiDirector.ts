import type {
  AdScript,
  AffiliateWorkflow,
  CameraMovement,
  SceneTransition,
  StoryboardScene,
} from '../types/affiliate'

// ---------------------------------------------------------------------------
// Gemini "director": writes the advertising script and directs the storyboard
// (scene order, photo choice, camera movement, transitions) from the product
// brief. Opt-in: nothing is sent anywhere unless the user saves their own
// Gemini API key in Settings and clicks Generate. When no key is saved, or a
// request fails, callers fall back to the local demo generator.
// ---------------------------------------------------------------------------

const apiKeyStorageKey = 'lemo-studio.gemini-api-key'
const modelStorageKey = 'lemo-studio.gemini-model'

export const defaultGeminiModel = 'gemini-2.5-flash'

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

async function callGeminiJson<T>(prompt: string, responseSchema: GeminiSchema): Promise<T> {
  const { apiKey, model } = getGeminiSettings()
  if (!apiKey) {
    throw new Error('Gemini API key belum diisi. Tambahkan di Settings & AI providers.')
  }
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
        body: JSON.stringify({
          contents: [{ parts: [{ text: prompt }] }],
          generationConfig: {
            temperature: 0.85,
            responseMimeType: 'application/json',
            responseSchema,
          },
        }),
      },
    )
  } catch {
    throw new Error('Tidak bisa menghubungi Gemini. Periksa koneksi internet kamu.')
  }
  if (response.status === 400 || response.status === 401 || response.status === 403) {
    throw new Error('API key Gemini ditolak. Periksa key dan model di Settings.')
  }
  if (response.status === 429) {
    throw new Error('Kuota Gemini (tier gratis) sedang habis. Coba lagi nanti.')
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
    '- closingCta: ajakan bertindak yang spesifik dan ringan, 1 kalimat.',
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
}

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
          transition: { type: 'STRING', enum: ['cut', 'fade', 'dissolve'] },
        },
        required: ['title', 'narration', 'onScreenText', 'visualDescription', 'durationSeconds', 'photoIndex', 'cameraMovement', 'transition'],
      },
    },
  },
  required: ['scenes'],
}

const cameraMovements: CameraMovement[] = ['zoom', 'pan', 'static']
const transitions: SceneTransition[] = ['cut', 'fade', 'dissolve']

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
  const sceneCount = product.duration === 15 ? '3-4' : product.duration === 30 ? '5-6' : '7-8'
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
    '- transition: "cut" untuk tempo cepat, "dissolve" untuk perpindahan halus, "fade" hanya untuk adegan terakhir bila cocok.',
    '- visualDescription: 1 kalimat menjelaskan apa yang terlihat di adegan itu.',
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
    }
  })
}
