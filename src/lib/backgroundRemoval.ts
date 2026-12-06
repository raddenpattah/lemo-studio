// Background removal for product photos ("Lepas latar").
//
// Desktop app: the work runs natively in Rust (ISNet model via ONNX
// Runtime, see src-tauri/src/background_removal.rs) because the
// webview on Linux (WebKitGTK) cannot run the SIMD build of
// onnxruntime-web that the IMG.LY browser library needs — the button
// only ever worked in Chrome. The model downloads once on first use
// and is cached by the app; the photo never leaves the device.
//
// Browser preview (no Tauri): falls back to the IMG.LY ONNX/WASM
// library, imported lazily so the rest of the app does not pay for
// the bundle until a cut-out is actually requested. Saved photos can
// only be processed on desktop; in the browser the source must be a
// blob (e.g. a freshly staged upload).

import { invoke, isTauri } from '@tauri-apps/api/core'

export type PhotoBackgroundSource =
  | { kind: 'saved'; projectId: number; photoId: string }
  | { kind: 'blob'; blob: Blob }

async function blobToBase64(blob: Blob): Promise<string> {
  const bytes = new Uint8Array(await blob.arrayBuffer())
  let binary = ''
  const chunkSize = 0x8000
  for (let offset = 0; offset < bytes.length; offset += chunkSize) {
    binary += String.fromCharCode(...bytes.subarray(offset, offset + chunkSize))
  }
  return btoa(binary)
}

function base64ToPngBlob(base64: string): Blob {
  const binary = atob(base64)
  const bytes = new Uint8Array(binary.length)
  for (let index = 0; index < binary.length; index += 1) {
    bytes[index] = binary.charCodeAt(index)
  }
  return new Blob([bytes], { type: 'image/png' })
}

async function removeBackgroundNative(
  source: PhotoBackgroundSource,
  onProgress?: (percent: number) => void,
): Promise<Blob> {
  onProgress?.(10)
  const result =
    source.kind === 'saved'
      ? await invoke<string>('remove_photo_background', {
          projectId: source.projectId,
          photoId: source.photoId,
          sourceBase64: null,
        })
      : await invoke<string>('remove_photo_background', {
          projectId: null,
          photoId: null,
          sourceBase64: await blobToBase64(source.blob),
        })
  onProgress?.(100)
  return base64ToPngBlob(result)
}

async function removeBackgroundInBrowser(
  source: PhotoBackgroundSource,
  onProgress?: (percent: number) => void,
): Promise<Blob> {
  if (source.kind !== 'blob') {
    throw new Error('foto tersimpan hanya bisa diproses di aplikasi desktop')
  }
  const { removeBackground } = await import('@imgly/background-removal')
  return removeBackground(source.blob, {
    model: 'isnet_quint8',
    output: { format: 'image/png', quality: 1 },
    progress: (_key, current, total) => {
      if (onProgress && total > 0) {
        onProgress(Math.min(100, Math.round((current / total) * 100)))
      }
    },
  })
}

export async function removePhotoBackground(
  source: PhotoBackgroundSource,
  onProgress?: (percent: number) => void,
): Promise<Blob> {
  if (isTauri()) {
    return removeBackgroundNative(source, onProgress)
  }
  return removeBackgroundInBrowser(source, onProgress)
}

export function isCutoutFileName(fileName: string): boolean {
  return /-cutout\.png$/i.test(fileName)
}
