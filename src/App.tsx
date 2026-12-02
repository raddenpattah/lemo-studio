import { HashRouter, Route, Routes } from 'react-router-dom'
import { ProjectProvider } from './context/ProjectContext'
import { AppLayout } from './components/AppLayout'
import { DashboardPage } from './pages/DashboardPage'
import { AffiliateWorkflowPage } from './pages/AffiliateWorkflowPage'
import { LibraryPage } from './pages/LibraryPage'
import { MotionGraphicsPage } from './pages/MotionGraphicsPage'
import { ProductionSpecificationPage } from './pages/ProductionSpecificationPage'
import { NewProjectPage } from './pages/NewProjectPage'
import { ProductionPage } from './pages/ProductionPage'
import { ProjectsPage } from './pages/ProjectsPage'
import { SettingsPage } from './pages/SettingsPage'
import './App.css'

function App() {
  return (
    <ProjectProvider>
      <HashRouter>
        <Routes>
          <Route element={<AppLayout />}>
            <Route index element={<DashboardPage />} />
            <Route path="projects/new" element={<NewProjectPage />} />
            <Route path="projects" element={<ProjectsPage />} />
            <Route
              path="projects/:projectId/specification"
              element={<ProductionSpecificationPage />}
            />
            <Route
              path="production/documentary"
              element={<ProductionPage kind="documentary" />}
            />
            <Route
              path="production/affiliate"
              element={<ProductionPage kind="affiliate" />}
            />
            <Route path="production/affiliate/new" element={<AffiliateWorkflowPage key="new-affiliate" />} />
            <Route path="production/affiliate/:projectId" element={<AffiliateWorkflowPage key="affiliate-project" />} />
            <Route path="production/motion-graphics" element={<MotionGraphicsPage />} />
            <Route
              path="production/specification"
              element={<ProductionSpecificationPage />}
            />
            <Route path="styles" element={<LibraryPage />} />
            <Route path="settings" element={<SettingsPage />} />
            <Route path="*" element={<DashboardPage />} />
          </Route>
        </Routes>
      </HashRouter>
    </ProjectProvider>
  )
}

export default App
