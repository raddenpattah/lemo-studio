import { ArrowRight, BadgePercent, CirclePlus, FolderOpen } from 'lucide-react'
import { Link } from 'react-router-dom'
import { PageHeading } from './PageHeading'
import { useProjects } from '../context/useProjects'

export function AffiliateProjectList() {
  const { projects, loading, error } = useProjects()
  const affiliateProjects = projects.filter((project) => project.productionType === 'affiliate')

  return (
    <div className="affiliate-landing">
      <PageHeading
        eyebrow="PRODUCT STORYTELLING"
        title="Affiliate video production"
        description="Build a product brief, shape a script, and arrange an editable storyboard."
        action={
          <Link className="button button-primary" to="/production/affiliate/new">
            <CirclePlus size={16} /> New affiliate project
          </Link>
        }
      />

      <div className="affiliate-landing-note">
        <span className="affiliate-landing-icon"><BadgePercent size={18} /></span>
        <span>
          <strong>A practical workflow, built around your product facts.</strong>
          <small>Scripts are generated locally. The Render stage uses the configured local Cinematic Engine.</small>
        </span>
      </div>

      <section className="projects-panel affiliate-existing">
        <div className="panel-heading">
          <div className="panel-heading-title">
            <span className="panel-icon"><FolderOpen size={17} /></span>
            <strong>Affiliate projects</strong>
            {!loading && !error && <span className="project-count">{affiliateProjects.length}</span>}
          </div>
        </div>
        {error ? (
          <div className="affiliate-landing-empty" role="status">{error}</div>
        ) : loading ? (
          <div className="affiliate-landing-empty loading-state">
            <span className="loading-spinner" /> Loading your projects…
          </div>
        ) : affiliateProjects.length ? (
          <div className="project-list">
            {affiliateProjects.map((project) => (
              <Link
                className="project-row affiliate-project-link"
                key={project.id}
                to={`/production/affiliate/${project.id}`}
              >
                <span className="project-type-icon affiliate"><BadgePercent size={17} /></span>
                <span className="project-row-name">
                  <strong>{project.name}</strong>
                  <span>{project.description || 'Product brief not added yet'}</span>
                </span>
                <span className="project-type-label affiliate">Affiliate video</span>
                <span className="affiliate-project-open">Open <ArrowRight size={13} /></span>
              </Link>
            ))}
          </div>
        ) : (
          <div className="affiliate-landing-empty">
            <span className="empty-icon"><BadgePercent size={19} /></span>
            <strong>Your first product story starts here.</strong>
            <span>Create a brief to generate a script and editable storyboard.</span>
            <Link className="text-link" to="/production/affiliate/new">
              Start an affiliate project <ArrowRight size={14} />
            </Link>
          </div>
        )}
      </section>
      <p className="affiliate-landing-footnote">Storyboard preview is separate from the Render stage, which creates a real MP4.</p>
    </div>
  )
}
