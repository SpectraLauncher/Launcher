import { invoke, type Channel } from '@tauri-apps/api/core'
import type { Instance } from '~/types/launcher'
import type {
  ContentInstallProgress,
  ContentKind,
  InstalledItem,
  ModrinthCategory,
  ModrinthProjectFull,
  ModrinthSearchParams,
  ModrinthSearchResponse,
  ModrinthVersion,
} from '~/types/modrinth'

export function useSpectraContent() {
  const search = (params: ModrinthSearchParams) =>
    invoke<ModrinthSearchResponse>('spectra_content_search', { params })

  const project = (id: string) =>
    invoke<ModrinthProjectFull>('spectra_content_project', { id })

  const versions = (projectId: string, loaders?: string[], gameVersions?: string[]) =>
    invoke<ModrinthVersion[]>('spectra_content_versions', {
      projectId,
      loaders: loaders ?? null,
      gameVersions: gameVersions ?? null,
    })

  const categories = (projectType: ContentKind) =>
    invoke<ModrinthCategory[]>('spectra_content_categories', { projectType })

  const installWithDeps = (
    instanceId: string,
    projectId: string,
    versionId: string,
    gameVersion?: string,
    loader?: string,
    progress?: Channel<ContentInstallProgress>,
  ) => invoke<InstalledItem[]>('spectra_content_install', {
    instanceId,
    projectId,
    versionId,
    gameVersion: gameVersion ?? null,
    loader: loader ?? null,
    progress: progress ?? null,
  })

  const installModpack = (projectId: string, versionId: string, progress: Channel<ContentInstallProgress>) =>
    invoke<Instance>('spectra_content_install_modpack', { projectId, versionId, progress })

  return { search, project, versions, categories, installWithDeps, installModpack }
}
