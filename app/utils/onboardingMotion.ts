export const WAVE_DURATION = 1.8
type Vec3 = [number, number, number]
const radians = (value: number) => value * Math.PI / 180
const smooth = (value: number) => { const t = Math.max(0, Math.min(1, value)); return t * t * (3 - 2 * t) }

/** Periodic Catmull–Rom, including neighbours across the seam. Values are degrees or model pixels. */
function loop(values: readonly number[], seconds: number): number {
  const at = ((seconds % 4) + 4) % 4
  const index = Math.floor(at), t = at - index
  const v = (offset: number) => values[(index + offset + values.length) % values.length]!
  return 0.5 * (2 * v(0) + (-v(-1) + v(1)) * t + (2 * v(-1) - 5 * v(0) + 4 * v(1) - v(2)) * t * t + (-v(-1) + 3 * v(0) - 3 * v(1) + v(2)) * t * t * t)
}

/** One continuous idle clock, with a temporary gesture layered over it. Feet stay planted. */
export function onboardingPose(seconds: number, waveAt: number | null = null) {
  const time = Math.max(0, seconds)
  const age = waveAt === null ? -1 : time - waveAt
  const lift = age >= 0 && age < WAVE_DURATION ? smooth(age / 0.4) * smooth((WAVE_DURATION - age) / 0.45) : 0
  const sway = Math.sin(Math.max(0, age - 0.4) * Math.PI * 6) * lift
  const breath = loop([-0.25, 0, -0.3, -0.45], time)
  return {
    head: [radians(loop([0, -1.6, -2.2, 1.8], time)), radians(loop([0, -2.5, 0, 2.5], time) - lift * 4), -lift * 0.035] as Vec3,
    // skinview3d faces +Z: negative X raises the arm forward, positive X swings it behind the back.
    rightArm: [radians(loop([-2, 0, 2, 0], time)) - lift * 2.95 - sway * 0.08, lift * 0.22, -radians(loop([3, 1.5, 4, 2], time)) - lift * 0.3 - sway * 0.22] as Vec3,
    leftArm: [radians(loop([1, -2, 0, 2], time)), 0, radians(loop([2, 4, 2.5, 1.5], time))] as Vec3,
    body: [0, 0, lift * 0.025] as Vec3,
    breath,
    shift: lift * 0.35,
    waving: age >= 0 && age < WAVE_DURATION,
  }
}
