import { FolderOpen, Plus, RefreshCw } from 'lucide-react'
import { Link } from 'react-router-dom'
import { PageHeading } from '../components/PageHeading'
import { ProjectList } from '../components/ProjectList'
import { StatusNotice } from '../components/StatusNotice'
import { useProjects } from '../context/useProjects'

export function ProjectsPage() {
  const { projects, loading, error, refresh } = useProjects()

  return (
    <div>
      <PageHeading
        eyebrow="YOUR CREATIVE WORKSPACE"
        title="My projects"
        description="Every idea you have started, all in one place."
        action={
          <Link className="button button-primary" to="/projects/new">
            <Plus size={16} /> New project
          </Link>
        }
      />
      <section className="projects-panel">
        <div className="panel-heading">
          <div className="panel-heading-title">
            <span className="panel-icon"><FolderOpen size={17} /></span>
            <strong>All projects</strong>
            {!loading && !error && <span className="project-count">{projects.length}</span>}
          </div>
          {!loading && !error && projects.length > 0 && (
            <button className="icon-button" onClick={() => void refresh()} type="button" aria-label="Refresh projects">
              <RefreshCw size={15} />
            </button>
          )}
        </div>
        {error ? (
          <div className="panel-state">
            <StatusNotice message={error} onRetry={() => void refresh()} />
          </div>
        ) : loading ? (
          <div className="panel-state loading-state"><span className="loading-spinner" /> Loading your projects…</div>
        ) : (
          <ProjectList projects={projects} />
        )}
      </section>
    </div>
  )
}
