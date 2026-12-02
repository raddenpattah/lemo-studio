import { ArrowDown, ArrowUp, Plus, Save, ShieldCheck, Trash2 } from 'lucide-react'
import {
  getCreativeTreatmentCapabilities,
  makeCreativeTreatmentScene,
  reflowCreativeTreatmentScenes,
  type CreativeTreatment,
  type CreativeTreatmentScene,
} from '../lib/creativeTreatment'
import type { ProductImageReference } from '../lib/productionSpecification'

const cameraDirections: CreativeTreatmentScene['cameraDirection'][] = [
  'static',
  'slow-push',
  'pan-left',
  'pan-right',
]
const compositions: CreativeTreatmentScene['composition'][] = [
  'centered-fit',
  'centered-crop',
  'off-center',
  'split-screen',
]
const transitions = ['cut', 'fade', 'slide-left', 'slide-right', 'fade-out', 'dissolve']

interface CreativeTreatmentEditorProps {
  treatment: CreativeTreatment
  images: ProductImageReference[]
  saved: boolean
  stale: boolean
  saving: boolean
  approving: boolean
  onChange: (treatment: CreativeTreatment) => void
  onSave: () => void
  onApprove: () => void
  onRefresh: () => void
}

function capabilityLabel(status: string) {
  return status === 'supported'
    ? 'Supported'
    : status === 'preserved-only'
      ? 'Preserved only'
      : 'Unsupported'
}

export function CreativeTreatmentEditor({
  treatment,
  images,
  saved,
  stale,
  saving,
  approving,
  onChange,
  onSave,
  onApprove,
  onRefresh,
}: CreativeTreatmentEditorProps) {
  function updateTreatment(update: Partial<CreativeTreatment>) {
    onChange({
      ...treatment,
      ...update,
      status: 'draft',
      approvedSpecificationUpdatedAtUnixMs: null,
      acknowledgeNonRenderedInstructions: false,
    })
  }

  function updateScene(sceneId: string, update: Partial<CreativeTreatmentScene>) {
    const changed = treatment.scenes.map((scene) => (
      scene.id === sceneId ? { ...scene, ...update } : scene
    ))
    updateTreatment({
      scenes: reflowCreativeTreatmentScenes(changed, treatment.fps),
    })
  }

  function reorderScene(index: number, offset: -1 | 1) {
    const target = index + offset
    if (target < 0 || target >= treatment.scenes.length) return
    const reordered = [...treatment.scenes]
    ;[reordered[index], reordered[target]] = [reordered[target], reordered[index]]
    updateTreatment({
      scenes: reflowCreativeTreatmentScenes(reordered, treatment.fps),
    })
  }

  function addScene() {
    const id = `scene-${crypto.randomUUID()}`
    const scene = makeCreativeTreatmentScene(
      treatment.fps,
      images[0]?.id ?? '',
      id,
    )
    updateTreatment({
      scenes: reflowCreativeTreatmentScenes([...treatment.scenes, scene], treatment.fps),
    })
  }

  function removeScene(index: number) {
    updateTreatment({
      scenes: reflowCreativeTreatmentScenes(
        treatment.scenes.filter((_, sceneIndex) => sceneIndex !== index),
        treatment.fps,
      ),
    })
  }

  const durationFrames = treatment.scenes.reduce((sum, scene) => sum + scene.durationFrames, 0)
  const sharedCamera = treatment.scenes.every((scene) => (
    scene.cameraDirection === treatment.scenes[0]?.cameraDirection
  ))
  const hasNonRenderedInstructions = treatment.scenes.some((scene, index) => (
    getCreativeTreatmentCapabilities(
      scene,
      index,
      treatment.scenes.length,
      sharedCamera,
    ).some((capability) => capability.status !== 'supported')
  ))
  const canApprove = saved && !stale && treatment.acknowledgeNonRenderedInstructions
    && treatment.scenes.length > 0

  return (
    <section aria-labelledby="creative-treatment-heading" className="motion-graphics-card">
      <div className="motion-graphics-card-heading">
        <span className="settings-icon violet"><ShieldCheck size={18} /></span>
        <div>
          <h2 id="creative-treatment-heading">Creative Treatment · schema v{treatment.schemaVersion}</h2>
          <p>
            Manual, editable planning only—not AI-generated. {treatment.scenes.length} scenes ·{' '}
            {durationFrames / treatment.fps}s · {durationFrames} frames · {treatment.status}
          </p>
        </div>
      </div>

      {stale && (
        <div className="motion-graphics-error" role="alert">
          This treatment was based on an older saved specification. Refresh it before saving or approving.
          <button className="button button-secondary" onClick={onRefresh} type="button">Refresh from current specification</button>
        </div>
      )}

      <div className="spec-form-grid">
        <label className="form-field spec-span-all">
          <span>Creative concept</span>
          <textarea
            onChange={(event) => updateTreatment({ concept: event.target.value })}
            rows={2}
            value={treatment.concept}
          />
        </label>
        <label className="form-field spec-span-all">
          <span>Artistic direction</span>
          <textarea
            onChange={(event) => updateTreatment({ artisticDirection: event.target.value })}
            rows={2}
            value={treatment.artisticDirection}
          />
          <small>Descriptive note only; Phase 6F does not interpret this prose as visual direction.</small>
        </label>
        <label className="form-field">
          <span>Project objectives — one per line</span>
          <textarea
            onChange={(event) => updateTreatment({
              projectObjectives: event.target.value.split(/\r?\n/).map((line) => line.trim()).filter(Boolean),
            })}
            rows={3}
            value={treatment.projectObjectives.join('\n')}
          />
        </label>
        <label className="form-field">
          <span>Target audience</span>
          <textarea
            onChange={(event) => updateTreatment({ targetAudience: event.target.value })}
            rows={3}
            value={treatment.targetAudience}
          />
        </label>
      </div>

      <div className="spec-scene-list">
        {treatment.scenes.map((scene, index) => {
          const primary = scene.assetSlots.find((slot) => slot.role === 'primary')
          const capabilities = getCreativeTreatmentCapabilities(
            scene,
            index,
            treatment.scenes.length,
            sharedCamera,
          )
          return (
            <article className="spec-scene" key={scene.id}>
              <div className="spec-scene-heading">
                <span>Scene {index + 1} · {scene.id}</span>
                <small>frames [{scene.startFrame}, {scene.endFrame})</small>
              </div>
              <div className="spec-actions">
                <button
                  aria-label={`Move scene ${index + 1} up`}
                  className="button button-secondary"
                  disabled={index === 0}
                  onClick={() => reorderScene(index, -1)}
                  type="button"
                >
                  <ArrowUp size={14} /> Move up
                </button>
                <button
                  aria-label={`Move scene ${index + 1} down`}
                  className="button button-secondary"
                  disabled={index === treatment.scenes.length - 1}
                  onClick={() => reorderScene(index, 1)}
                  type="button"
                >
                  <ArrowDown size={14} /> Move down
                </button>
                <button
                  aria-label={`Remove scene ${index + 1}`}
                  className="button button-secondary"
                  onClick={() => removeScene(index)}
                  type="button"
                >
                  <Trash2 size={14} /> Remove
                </button>
              </div>
              <div className="spec-scene-fields">
                <label className="form-field">
                  <span>Title</span>
                  <input onChange={(event) => updateScene(scene.id, { title: event.target.value })} value={scene.title} />
                </label>
                <label className="form-field">
                  <span>Duration (seconds)</span>
                  <input
                    min={1 / treatment.fps}
                    onChange={(event) => {
                      const seconds = Number(event.target.value)
                      if (!Number.isFinite(seconds) || seconds <= 0) return
                      updateScene(scene.id, { durationFrames: Math.max(1, Math.round(seconds * treatment.fps)) })
                    }}
                    step={1 / treatment.fps}
                    type="number"
                    value={scene.durationSeconds}
                  />
                </label>
                <label className="form-field">
                  <span>Camera direction</span>
                  <select
                    onChange={(event) => updateScene(scene.id, {
                      cameraDirection: event.target.value as CreativeTreatmentScene['cameraDirection'],
                    })}
                    value={scene.cameraDirection}
                  >
                    {cameraDirections.map((value) => <option key={value} value={value}>{value}</option>)}
                  </select>
                </label>
                <label className="form-field">
                  <span>Composition</span>
                  <select
                    onChange={(event) => updateScene(scene.id, {
                      composition: event.target.value as CreativeTreatmentScene['composition'],
                    })}
                    value={scene.composition}
                  >
                    {compositions.map((value) => <option key={value} value={value}>{value}</option>)}
                  </select>
                </label>
                <label className="form-field">
                  <span>Transition</span>
                  <select
                    onChange={(event) => updateScene(scene.id, { transition: event.target.value })}
                    value={transitions.includes(scene.transition) ? scene.transition : 'dissolve'}
                  >
                    {transitions.map((value) => <option key={value} value={value}>{value}</option>)}
                  </select>
                </label>
                <label className="form-field">
                  <span>Primary managed image</span>
                  <select
                    onChange={(event) => updateScene(scene.id, {
                      assetSlots: scene.assetSlots.map((slot) => slot.role === 'primary'
                        ? { ...slot, assetId: event.target.value }
                        : slot),
                    })}
                    value={primary?.assetId ?? ''}
                  >
                    {!images.some((image) => image.id === primary?.assetId) && (
                      <option value="">Select a managed image</option>
                    )}
                    {images.map((image) => <option key={image.id} value={image.id}>{image.fileName}</option>)}
                  </select>
                </label>
              </div>
              <label className="form-field">
                <span>Scene intent</span>
                <textarea onChange={(event) => updateScene(scene.id, { intent: event.target.value })} rows={2} value={scene.intent} />
              </label>
              <label className="form-field">
                <span>Visual action</span>
                <textarea onChange={(event) => updateScene(scene.id, { visualAction: event.target.value })} rows={2} value={scene.visualAction} />
              </label>
              <label className="form-field">
                <span>On-screen copy</span>
                <textarea onChange={(event) => updateScene(scene.id, { onScreenCopy: event.target.value })} rows={2} value={scene.onScreenCopy} />
              </label>
              <label className="form-field">
                <span>Narration text (preserved only)</span>
                <textarea onChange={(event) => updateScene(scene.id, { narrationText: event.target.value })} rows={2} value={scene.narrationText} />
              </label>
              <div aria-label={`Scene ${index + 1} render capability status`} className="spec-image-list">
                {capabilities.map((capability) => (
                  <span key={capability.instruction}>
                    <strong>{capabilityLabel(capability.status)} · {capability.instruction}:</strong> {capability.reason}
                  </span>
                ))}
              </div>
            </article>
          )
        })}
      </div>

      <div className="spec-actions">
        <button className="button button-secondary" onClick={addScene} type="button">
          <Plus size={14} /> Add scene
        </button>
      </div>

      {hasNonRenderedInstructions && (
        <label className="form-field">
          <span>
            <input
              checked={treatment.acknowledgeNonRenderedInstructions}
              onChange={(event) => onChange({
                ...treatment,
                acknowledgeNonRenderedInstructions: event.target.checked,
                status: 'draft',
                approvedSpecificationUpdatedAtUnixMs: null,
              })}
              type="checkbox"
            /> I understand preserved and unsupported instructions are notes only and will not be rendered.
          </span>
        </label>
      )}

      <div className="spec-actions">
        <button
          className="button button-secondary"
          disabled={saving || stale}
          onClick={onSave}
          type="button"
        >
          <Save size={14} /> {saving ? 'Saving treatment…' : saved ? 'Save treatment changes' : 'Save treatment'}
        </button>
        <button
          className="button button-primary"
          disabled={!canApprove || saving || approving}
          onClick={onApprove}
          type="button"
        >
          <ShieldCheck size={14} /> {approving ? 'Approving…' : 'Approve & apply to specification'}
        </button>
      </div>
      <p className="smart-local-note">
        Approval updates the existing specification. Only supported fields are mapped; project-managed images and existing callouts remain attached.
      </p>
    </section>
  )
}
