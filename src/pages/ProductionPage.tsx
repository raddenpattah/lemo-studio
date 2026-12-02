import { ArrowLeft, ArrowRight, Clapperboard, Clock3, CircleDashed } from 'lucide-react'
import { Link } from 'react-router-dom'
import { AffiliateProjectList } from '../components/AffiliateProjectList'
import { PageHeading } from '../components/PageHeading'

type ProductionKind = 'documentary' | 'affiliate'

const content: Record<ProductionKind, {
  eyebrow: string
  title: string
  description: string
  detail: string
  type: string
}> = {
  documentary: {
    eyebrow: 'STORY-LED FILMMAKING',
    title: 'Documentary production',
    description: 'A thoughtful home for the real stories you want to tell.',
    detail: 'Planning, research, and production workflows are not available yet. This space is a preview of the documentary module.',
    type: 'documentary',
  },
  affiliate: {
    eyebrow: 'PRODUCT STORYTELLING',
    title: 'Affiliate video production',
    description: 'Build product stories with a point of view — not just a pitch.',
    detail: 'Product briefs, shot planning, and video workflows are not available yet. This space is a preview of the affiliate module.',
    type: 'affiliate',
  },
}

export function ProductionPage({ kind }: { kind: ProductionKind }) {
  if (kind === 'affiliate') {
    return <AffiliateProjectList />
  }

  const module = content[kind]
  const Icon = Clapperboard

  return (
    <div className="production-page">
      <Link className="back-link" to="/">
        <ArrowLeft size={15} /> Back to dashboard
      </Link>
      <PageHeading
        eyebrow={module.eyebrow}
        title={module.title}
        description={module.description}
      />

      <section className={`module-preview ${module.type}`}>
        <div className="module-preview-art">
          <div className="module-preview-shape"><Icon size={40} strokeWidth={1.2} /></div>
          <span>LEMO STUDIO · 01</span>
        </div>
        <div className="module-preview-content">
          <span className="development-tag large"><span /> IN DEVELOPMENT</span>
          <h2>This production module<br />is still taking shape.</h2>
          <p>{module.detail}</p>
          <div className="module-plan">
            <CircleDashed size={16} />
            <span>Production tools will be announced when they are ready.</span>
          </div>
          <div className="module-preview-actions">
            <Link className="button button-primary" to={`/projects/new?type=${module.type}`}>
              Create a project brief <ArrowRight size={15} />
            </Link>
            <span><Clock3 size={14} /> No production or rendering tools are active</span>
          </div>
        </div>
      </section>

      <div className="module-footnote">
        <span className="module-footnote-mark">i</span>
        Projects created here are saved as local metadata only. No footage is processed or uploaded.
      </div>
    </div>
  )
}
