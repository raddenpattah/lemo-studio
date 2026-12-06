import type { AdScript, AffiliateWorkflow, StoryboardScene } from '../types/affiliate'

export function generateDemoScript(workflow: AffiliateWorkflow): AdScript {
  const { product } = workflow
  const benefits = product.features
    .split(/\r?\n/)
    .map((feature) => feature.replace(/^[\s•*-]+/, '').trim())
    .filter(Boolean)

  const hook = product.targetAudience
    ? `Untuk ${product.targetAudience}, kenali ${product.productName}.`
    : product.category
      ? `Sedang melihat produk ${product.category}? Kenali ${product.productName}.`
      : `Kenali ${product.productName}.`
  const productIntroduction = product.description.trim()
    ? `${product.productName}: ${product.description.trim()}`
    : `Ini ${product.productName}.`
  const mainBenefits = benefits.length
    ? benefits.join('. ')
    : 'Lihat detail produk untuk mengetahui informasi selengkapnya.'
  const supportingInformation = product.price.trim()
    ? `Harga yang Anda cantumkan: ${product.price.trim()}.`
    : 'Periksa detail produk sebelum memilih.'
  const closingCta = product.callToAction.trim() || 'Lihat informasi produk selengkapnya.'
  const narration = [hook, productIntroduction, mainBenefits, supportingInformation, closingCta]
    .filter(Boolean)
    .join(' ')

  return {
    hook,
    productIntroduction,
    mainBenefits,
    supportingInformation,
    closingCta,
    narration,
  }
}

const sceneTitles = [
  'Buka cerita',
  'Kenali produk',
  'Sorot manfaat',
  'Tunjukkan detail',
  'Informasi pendukung',
  'Ajak melihat',
  'Penutup',
  'Informasi akhir',
]

export function generateDemoStoryboard(workflow: AffiliateWorkflow): StoryboardScene[] {
  const script = workflow.script
  if (!script) return []

  const count = workflow.product.duration === 15 ? 3 : workflow.product.duration === 20 ? 5 : workflow.product.duration === 30 ? 6 : 8
  const sections = [
    script.hook,
    script.productIntroduction,
    script.mainBenefits,
    script.supportingInformation,
    script.closingCta,
  ]
  const secondsPerScene = Math.floor(workflow.product.duration / count)
  const extraSeconds = workflow.product.duration % count

  return Array.from({ length: count }, (_, index) => {
    const narration = sections[Math.min(index, sections.length - 1)] || script.narration
    const image = workflow.photos.length
      ? workflow.photos[index % workflow.photos.length]
      : undefined

    return {
      id: crypto.randomUUID(),
      title: sceneTitles[index] ?? `Adegan ${index + 1}`,
      duration: secondsPerScene + (index < extraSeconds ? 1 : 0),
      imageId: image?.id ?? null,
      visualDescription: image
        ? `Tampilkan foto produk “${image.fileName}” yang dipilih pengguna.`
        : 'Tambahkan foto produk untuk menjadi referensi visual adegan ini.',
      cameraMovement: index % 3 === 0 ? 'static' : index % 3 === 1 ? 'zoom' : 'pan',
      onScreenText: narration,
      narration,
      transition: index === 0 ? 'cut' : index === count - 1 ? 'fade' : (['dissolve', 'zoom', 'slide', 'wipe', 'blur'] as const)[index % 5],
      style: index === 0 ? 'hook' : index === count - 1 ? 'endcard' : index % 2 === 1 ? 'feature' : 'standard',
    }
  })
}
