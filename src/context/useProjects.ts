import { useContext } from 'react'
import { ProjectContext } from './project-store-context'

export function useProjects() {
  const value = useContext(ProjectContext)
  if (!value) {
    throw new Error('useProjects must be used within a ProjectProvider.')
  }
  return value
}
