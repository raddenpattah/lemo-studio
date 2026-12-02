export type ProductionType = 'general' | 'documentary' | 'affiliate'

export interface Project {
  id: number
  name: string
  productionType: ProductionType
  description: string
  createdAt: string
}

export interface NewProject {
  name: string
  productionType: ProductionType
  description: string
}
