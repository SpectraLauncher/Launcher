import { invoke } from '@tauri-apps/api/core'
import { listen, type UnlistenFn } from '@tauri-apps/api/event'

export interface Job {
  id: string
  kind: 'content' | 'update' | 'modpack' | 'game'
  name: string
  instance_id: string | null
  state: 'waiting' | 'running' | 'paused' | 'done' | 'failed' | 'cancelled'
  bytes: number
  total_bytes: number
  files: number
  total_files: number
  can_pause: boolean
  error: string | null
}

/** Bytes a second for each job, smoothed so that the time left does not jump around. */
const speeds = new Map<string, { at: number, bytes: number, speed: number }>()

export const jobPercent = (job: Job): number | null => {
  // A pack counts its files, one mod counts its bytes.
  const [done, total] = job.total_files > 1 ? [job.files, job.total_files] : [job.bytes, job.total_bytes]
  return total ? Math.min(100, Math.floor((done / total) * 100)) : null
}

export const isActive = (job: Job) => ['waiting', 'running', 'paused'].includes(job.state)

export const useJobs = () => {
  const jobs = useState<(Job & { speed: number })[]>('jobs', () => [])

  function put(job: Job) {
    const now = performance.now()
    const last = speeds.get(job.id)
    let speed = 0
    if (job.state === 'running' && last && now > last.at) {
      const current = Math.max(0, job.bytes - last.bytes) / ((now - last.at) / 1000)
      speed = last.speed ? last.speed * 0.8 + current * 0.2 : current
    }
    if (isActive(job)) speeds.set(job.id, { at: now, bytes: job.bytes, speed })
    else speeds.delete(job.id)
    const entry = { ...job, speed }
    jobs.value = jobs.value.some(j => j.id === job.id)
      ? jobs.value.map(j => (j.id === job.id ? entry : j))
      : [...jobs.value, entry]
  }

  async function attach(): Promise<UnlistenFn> {
    const stop = await listen<Job>('jobs://changed', e => put(e.payload))
    for (const job of await invoke<Job[]>('list_jobs')) put(job)
    return stop
  }

  const control = (id: string, action: 'pause' | 'resume' | 'cancel') => invoke('control_job', { id, action })
  async function clearFinished() {
    await invoke('clear_jobs')
    jobs.value = jobs.value.filter(isActive)
  }

  return { jobs, active: computed(() => jobs.value.filter(isActive)), attach, control, clearFinished }
}
