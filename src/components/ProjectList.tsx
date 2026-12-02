import { ArrowUpRight, FileText } from 'lucide-react'
import { Link } from 'react-router-dom'
import type { Project } from '../types/project'

const typeLabels: Record<Project['productionType'], string> = {
  general: 'General',
  documentary: 'Documentary',
  affiliate: 'Affiliate video',
}

function formatDate(value: string) {
  const date = new Date(`${value.replace(' ', 'T')}Z`)
  return new Intl.DateTimeFormat(undefined, {
    month: 'short',
    day: 'numeric',
    year: 'numeric',
  }).format(date)
}

export function ProjectList({ projects }: { projects: Project[] }) {
  if (projects.length === 0) {
    return (
      <div className="empty-projects">
        <span className="empty-icon"><FileText size={20} /></span>
        <strong>No projects yet</strong>
        <p>Your next idea can start with a simple project brief.</p>
        <Link className="text-link" to="/projects/new">
          Create a project <ArrowUpRight size={14} />
        </Link>
      </div>
    )
  }

  return (
    <div className="project-list">
      {projects.map((project) => {
        const content = (
          <>
            <span className={`project-type-icon ${project.productionType}`}>
              <FileText size={17} strokeWidth={1.7} />
            </span>
            <span className="project-row-name">
              <strong>{project.name}</strong>
              <span>{project.description || 'No description'}</span>
            </span>
            <span className={`project-type-label ${project.productionType}`}>
              {typeLabels[project.productionType]}
            </span>
            <time dateTime={project.createdAt}>{formatDate(project.createdAt)}</time>
          </>
        )

        return (
          <Link
            className="project-row project-row-link"
            key={project.id}
            to={`/projects/${project.id}/specification`}
          >
            {content}
          </Link>
        )
      })}
    </div>
  )
}
