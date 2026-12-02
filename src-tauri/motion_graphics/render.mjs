import { createRequire } from 'node:module'
import { existsSync, readFileSync, statSync } from 'node:fs'
import path from 'node:path'
import { pathToFileURL } from 'node:url'
import { spawn } from 'node:child_process'
import { once } from 'node:events'

function option(name, fallback) {
  const index = process.argv.indexOf(name)
  return index < 0 ? fallback : process.argv[index + 1]
}

const engineRoot = option('--engine-root')
const playwrightPackage = option('--playwright-package', path.join(engineRoot || '', 'node_modules', 'playwright-core', 'package.json'))
const scenePath = option('--scene')
const frameOnly = process.argv.includes('--frame-only')
const frameTime = Number(option('--frame-time', '0'))
const frameOutput = option('--frame-out')
const outputPath = option('--output')
const fps = Number(option('--fps', '24'))
const totalFrames = Number(option('--frames', '0'))
const duration = Number(option('--duration', '0'))

function requireOptions(entries) {
  for (const [name, value] of entries) {
    if (!value) throw new Error(`Missing required option ${name}.`)
  }
}

requireOptions([['--engine-root', engineRoot], ['--scene', scenePath]])
if (frameOnly) requireOptions([['--frame-out', frameOutput]])
else requireOptions([['--output', outputPath]])

const requireFromRenderer = createRequire(playwrightPackage)
const { chromium } = requireFromRenderer('playwright-core')
const defaultBrowser = chromium.executablePath()
const browserCandidates = [
  process.env.LEMO_STUDIO_BROWSER_EXE,
  defaultBrowser,
  path.join(process.env['ProgramFiles(x86)'] || '', 'Microsoft', 'Edge', 'Application', 'msedge.exe'),
  path.join(process.env.ProgramFiles || '', 'Microsoft', 'Edge', 'Application', 'msedge.exe'),
  path.join(process.env.ProgramFiles || '', 'Google', 'Chrome', 'Application', 'chrome.exe'),
].filter(Boolean)
const browserExecutable = browserCandidates.find(candidate => existsSync(candidate))
if (!browserExecutable) {
  throw new Error(`No installed Chromium, Edge, or Chrome executable was found. Checked: ${browserCandidates.join('; ')}`)
}

const scene = JSON.parse(readFileSync(scenePath, 'utf8'))
const width = Number(scene.canvas?.width)
const height = Number(scene.canvas?.height)
const expectedFrames = Number(scene.totalFrames ?? Math.round(duration * fps))
if (
  !Number.isInteger(width) || width < 1 || width > 4096
  || !Number.isInteger(height) || height < 1 || height > 4096
  || (frameOnly
    ? !Number.isFinite(frameTime) || frameTime < 0
    : !Number.isInteger(fps) || fps < 1 || fps > 120
      || !Number.isInteger(totalFrames) || totalFrames < 1
      || expectedFrames !== totalFrames
      || !Number.isFinite(duration) || duration <= 0
      || Math.abs(duration * fps - totalFrames) > 0.001)
) {
  throw new Error('Invalid canvas, frame rate, frame count, or duration.')
}
const renderPage = path.join(path.dirname(scenePath), 'render.html')
const browser = await chromium.launch({
  headless: true,
  executablePath: browserExecutable,
  args: ['--disable-gpu', '--disable-dev-shm-usage'],
})

try {
  const context = await browser.newContext({
    viewport: { width, height },
    deviceScaleFactor: 1,
  })
  const page = await context.newPage()
  await page.goto(pathToFileURL(renderPage).href, { waitUntil: 'load' })
  await page.evaluate(async () => { await document.fonts.ready })

  async function drawFrame(time) {
    await page.evaluate(({ currentScene, currentTime }) => {
      window.renderFrame(currentScene, currentTime)
    }, { currentScene: scene, currentTime: time })
    await page.evaluate(async () => {
      const cache = window.__lemoStudioImageCache ??= new Map()
      const images = Array.from(document.querySelectorAll('#stage image'))
      await Promise.all(images.map((element) => {
        const href = element.getAttribute('href')
        if (!href) throw new Error('A rendered image is missing its source path.')
        const source = new URL(href, document.baseURI).href
        if (!cache.has(source)) {
          const image = new Image()
          image.src = source
          cache.set(source, image.decode())
        }
        return cache.get(source)
      }))
    })
  }

  async function renderFrame(time) {
    await drawFrame(time)
    return page.screenshot({ type: 'jpeg', quality: 88 })
  }

  if (frameOnly) {
    await drawFrame(frameTime)
    await page.screenshot({ path: frameOutput, type: 'png' })
    console.log(`frame ${frameTime.toFixed(3)}s saved`)
  } else {
    const ffmpeg = spawn('ffmpeg', [
      '-hide_banner', '-loglevel', 'error', '-y',
      '-f', 'image2pipe', '-vcodec', 'mjpeg', '-framerate', String(fps), '-i', '-',
      '-an', '-c:v', 'libx264', '-preset', 'veryfast', '-crf', '20',
      '-pix_fmt', 'yuv420p', '-t', String(duration), '-movflags', '+faststart', outputPath,
    ], { stdio: ['pipe', 'ignore', 'pipe'] })
    let ffmpegError = ''
    ffmpeg.stderr.on('data', chunk => {
      ffmpegError = (ffmpegError + chunk.toString()).slice(-8000)
    })
    const closePromise = once(ffmpeg, 'close')
    ffmpeg.stdin.on('error', () => {})

    try {
      for (let frame = 0; frame < totalFrames; frame += 1) {
        const bytes = await renderFrame(frame / fps)
        if (!ffmpeg.stdin.write(bytes)) await once(ffmpeg.stdin, 'drain')
        console.log(`frame ${frame + 1}/${totalFrames}`)
      }
      ffmpeg.stdin.end()
    } catch (error) {
      ffmpeg.stdin.destroy()
      ffmpeg.kill()
      await closePromise
      throw error
    }

    const [exitCode, signal] = await closePromise
    if (exitCode !== 0) {
      throw new Error(`FFmpeg failed with exit code ${exitCode}${signal ? ` (${signal})` : ''}: ${ffmpegError.trim()}`)
    }
    if (!existsSync(outputPath) || statSync(outputPath).size === 0) {
      throw new Error('FFmpeg did not create an MP4 file.')
    }
    console.log(`complete ${outputPath}`)
  }
  await context.close()
} finally {
  await browser.close()
}
