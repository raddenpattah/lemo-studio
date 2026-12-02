import { ArrowLeft, Check, ChevronDown, FolderPlus } from 'lucide-react'
import { useState, type FormEvent } from 'react'
import { Link, useNavigate, useSearchParams } from 'react-router-dom'
import { PageHeading } from '../components/PageHeading'
import { StatusNotice } from '../components/StatusNotice'
import { useProjects } from '../context/useProjects'
import type { ProductionType } from '../types/project'

const projectTypes: { value: ProductionType; label: string; description: string }[] = [
  { value: 'general', label: 'General project', description: 'A new idea, ready to take shape' },
  { value: 'documentary', label: 'Documentary', description: 'A story grounded in the real world' },
  { value: 'affiliate', label: 'Affiliate video', description: 'A product story worth telling' },
]

export function NewProjectPage() {
  const [searchParams] = useSearchParams()
  const requestedType = searchParams.get('type')
  const initialType: ProductionType = requestedType === 'documentary' || requestedType === 'affiliate'
    ? requestedType
    : 'general'
  const [name, setName] = useState('')
  const [productionType, setProductionType] = useState<ProductionType>(initialType)
  const [description, setDescription] = useState('')
  const [saving, setSaving] = useState(false)
  const [error, setError] = useState<string | null>(null)
  const { create, error: storageError, loading, refresh } = useProjects()
  const navigate = useNavigate()

  async function handleSubmit(event: FormEvent<HTMLFormElement>) {
    event.preventDefault()
    setSaving(true)
    setError(null)
    try {
      const saved = await create({ name: name.trim(), productionType, description: description.trim() })
      navigate(
        productionType === 'affiliate'
          ? `/production/affiliate/${saved.id}`
          : '/projects',
      )
    } catch (cause) {
      setError(cause instanceof Error ? cause.message : String(cause))
    } finally {
      setSaving(false)
    }
  }

  return (
    <div className="form-page">
      <Link className="back-link" to="/">
        <ArrowLeft size={15} /> Back to dashboard
      </Link>
      <PageHeading
        eyebrow="A NEW BEGINNING"
        title="Create a project"
        description="Give your idea a name and a few details. You can shape the story as it grows."
      />

      <form className="project-form" onSubmit={(event) => void handleSubmit(event)}>
        {storageError && <StatusNotice message={storageError} onRetry={() => void refresh()} />}
        {loading && <StatusNotice message="Connecting to local project storage…" />}
        <div className="form-section-label"><span>01</span> THE BASICS</div>
        <label className="form-field">
          <span>Project name <span className="required-mark">*</span></span>
          <input
            autoFocus
            maxLength={80}
            onChange={(event) => setName(event.target.value)}
            placeholder="e.g. The quiet art of making"
            required
            value={name}
          />
          <small>A working title is perfect — you can always change it later.</small>
        </label>

        <label className="form-field select-field">
          <span>Production type</span>
          <span className="select-wrap">
            <select
              onChange={(event) => setProductionType(event.target.value as ProductionType)}
              value={productionType}
            >
              {projectTypes.map((type) => (
                <option key={type.value} value={type.value}>{type.label}</option>
              ))}
            </select>
            <ChevronDown size={16} aria-hidden="true" />
          </span>
          <small>{projectTypes.find((type) => type.value === productionType)?.description}</small>
        </label>

        <label className="form-field">
          <span>What is this project about? <span className="optional-label">OPTIONAL</span></span>
          <textarea
            maxLength={1200}
            onChange={(event) => setDescription(event.target.value)}
            placeholder="A sentence or two about the story you want to tell…"
            rows={4}
            value={description}
          />
          <small className="character-count">{description.length} / 1,200</small>
        </label>

        {error && <div className="form-error" role="alert">{error}</div>}

        <div className="form-footer">
          <span className="local-save-note">
            <span className={`connection-dot${storageError ? ' offline-dot' : ''}`} />
            {storageError ? 'Local storage unavailable' : 'Stored locally on this device'}
          </span>
          <button className="button button-primary" disabled={saving || loading || Boolean(storageError)} type="submit">
            {saving ? <span className="loading-spinner" /> : <FolderPlus size={16} />}
            {saving ? 'Creating project…' : 'Create project'}
          </button>
        </div>
      </form>

      <div className="form-privacy">
        <span className="privacy-check"><Check size={13} /></span>
        Project details stay on your device. No account or cloud service is required.
      </div>
    </div>
  )
}
