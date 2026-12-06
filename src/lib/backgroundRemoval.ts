// In-app background removal for product photos. Runs the IMG.LY
// background-removal model (ONNX/WASM) entirely in the webview, so the
// photo never leaves the device. The quantized model (about 40 MB)
// downloads once from the library CDN on first use and is cached by the
// webview afterwards. Imported lazily so the rest of the app does not
// pay for the bundle until a cut-out is actually requested.

export async function removePhotoBackground(
  source: Blob,
  onProgress?: (percent: number) => void,
): Promise<Blob> {
  const { removeBackground } = await import('@imgly/background-removal')
  return removeBackground(source, {
    model: 'isnet_quint8',
    output: { format: 'image/png', quality: 1 },
    progress: (_key, current, total) => {
      if (onProgress && total > 0) {
        onProgress(Math.min(100, Math.round((current / total) * 100)))
      }
    },
  })
}

export function isCutoutFileName(fileName: string): boolean {
  return /-cutout\.png$/i.test(fileName)
}
