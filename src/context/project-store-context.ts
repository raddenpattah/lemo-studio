import { createContext } from 'react'
import type { NewProject, Project } from '../types/project'

export interface ProjectContextValue {
  projects: Project[]
  loading: boolean
  error: string | null
  refresh: () => Promise<void>
  create: (project: NewProject) => Promise<Project>
}

export const ProjectContext = createContext<ProjectContextValue | null>(null)
