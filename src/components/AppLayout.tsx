import {
  BadgePercent,
  Clapperboard,
  ClipboardCheck,
  CircleHelp,
  CirclePlus,
  FolderOpen,
  LayoutDashboard,
  Sparkles,
  Settings2,
  SwatchBook,
} from 'lucide-react'
import { NavLink, Outlet, useLocation } from 'react-router-dom'
import type { LucideIcon } from 'lucide-react'

const navigation: {
  label: string
  items: { label: string; to: string; icon: LucideIcon }[]
}[] = [
  {
    label: 'WORKSPACE',
    items: [
      { label: 'Dashboard', to: '/', icon: LayoutDashboard },
      { label: 'New project', to: '/projects/new', icon: CirclePlus },
    ],
  },
  {
    label: 'PRODUCTION',
    items: [
      { label: 'Documentary', to: '/production/documentary', icon: Clapperboard },
      { label: 'Affiliate video', to: '/production/affiliate', icon: BadgePercent },
      { label: '2D motion graphics', to: '/production/specification', icon: Sparkles },
      { label: 'Motion graphics engine', to: '/production/motion-graphics', icon: ClipboardCheck },
      { label: 'My projects', to: '/projects', icon: FolderOpen },
    ],
  },
  {
    label: 'LIBRARY',
    items: [{ label: 'Style library', to: '/styles', icon: SwatchBook }],
  },
]

const pageNames: Record<string, string> = {
  '/': 'Dashboard',
  '/projects/new': 'New project',
  '/projects': 'My projects',
  '/production/documentary': 'Documentary production',
  '/production/affiliate': 'Affiliate video production',
  '/production/motion-graphics': 'Motion graphics engine',
  '/production/specification': 'Production specification',
  '/styles': 'Style library',
  '/settings': 'Settings & AI providers',
}

export function AppLayout() {
  const { pathname } = useLocation()
  const pageName = pathname.startsWith('/projects/') && pathname.endsWith('/specification')
    ? 'Production specification'
    : pageNames[pathname] ?? 'Dashboard'

  return (
    <div className="app-shell">
      <aside className="sidebar">
        <NavLink className="brand" to="/" aria-label="Lemo Studio dashboard">
          <span className="brand-mark" aria-hidden="true">
            <span />
            <span />
            <span />
            <span />
          </span>
          <span className="brand-wordmark">
            <strong>lemo</strong>
            <span>STUDIO</span>
          </span>
        </NavLink>

        <div className="workspace-switcher">
          <span className="workspace-avatar">L</span>
          <span className="workspace-copy">
            <span>Workspace</span>
            <strong>Personal studio</strong>
          </span>
          <span className="workspace-chevron" aria-hidden="true">⌄</span>
        </div>

        <nav className="sidebar-navigation" aria-label="Main navigation">
          {navigation.map((group) => (
            <div className="nav-group" key={group.label}>
              <span className="nav-group-label">{group.label}</span>
              {group.items.map(({ label, to, icon: Icon }) => (
                <NavLink
                  className={({ isActive }) => `nav-link${isActive ? ' active' : ''}`}
                  end={to === '/' || to === '/projects'}
                  key={to}
                  to={to}
                >
                  <Icon size={17} strokeWidth={1.8} aria-hidden="true" />
                  <span>{label}</span>
                  {to === '/projects/new' && (
                    <span className="nav-shortcut" aria-hidden="true">N</span>
                  )}
                </NavLink>
              ))}
            </div>
          ))}
        </nav>

        <div className="sidebar-spacer" />
        <div className="sidebar-note">
          <span className="sidebar-note-icon"><CircleHelp size={17} /></span>
          <span>
            <strong>Made for your next story</strong>
            <small>A calm space to create.</small>
          </span>
        </div>
        <NavLink className={({ isActive }) => `nav-link settings-link${isActive ? ' active' : ''}`} to="/settings">
          <Settings2 size={17} strokeWidth={1.8} aria-hidden="true" />
          <span>Settings & AI providers</span>
        </NavLink>
        <div className="sidebar-footer">
          <span className="connection-dot" />
          <span>Local workspace</span>
          <span className="version-label">v0.1.0</span>
        </div>
      </aside>

      <main className="main-panel">
        <header className="topbar">
          <div className="breadcrumb">
            <span>LEMO STUDIO</span>
            <span className="breadcrumb-divider">/</span>
            <strong>{pageName}</strong>
          </div>
          <div className="topbar-right">
            <span className="foundation-status">
              <span className="status-dot" />
              Foundation build
            </span>
            <span className="user-avatar" aria-label="Personal workspace">L</span>
          </div>
        </header>
        <div className="page-content">
          <Outlet />
        </div>
      </main>
    </div>
  )
}
