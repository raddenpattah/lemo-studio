import { invoke } from '@tauri-apps/api/core'
import type { NewProject, Project } from '../types/project'

export function listProjects() {
  return invoke<Project[]>('list_projects')
}

export function createProject(project: NewProject) {
  return invoke<Project>('create_project', {
    name: project.name,
    productionType: project.productionType,
    description: project.description,
  })
}
