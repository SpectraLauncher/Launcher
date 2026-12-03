import assert from 'node:assert/strict'
import { test } from 'node:test'
import { Euler, Vector3 } from 'three'
import { onboardingPose, WAVE_DURATION } from '../app/utils/onboardingMotion.ts'

const channels = pose => [...pose.head, ...pose.body, ...pose.leftArm, ...pose.rightArm, pose.breath, pose.shift]
test('idle is continuous at the loop seam in both position and velocity', () => {
  const epsilon = 0.0001
  const a = channels(onboardingPose(4 - epsilon)), b = channels(onboardingPose(4)), c = channels(onboardingPose(4 + epsilon))
  a.forEach((value,i) => {
    assert.ok(Math.abs(value-c[i]) < 0.001)
    assert.ok(Math.abs((b[i]-value)/epsilon-(c[i]-b[i])/epsilon) < 0.01)
  })
})
test('a finished wave rejoins the current idle, without restarting its clock or resetting joints', () => {
  const start = 2.7, end = start + WAVE_DURATION
  channels(onboardingPose(end,start)).forEach((value,i) => assert.ok(Math.abs(value-channels(onboardingPose(end))[i]) < 1e-12))
  const before = channels(onboardingPose(end-0.0001,start)), after = channels(onboardingPose(end+0.0001,start))
  before.forEach((value,i) => assert.ok(Math.abs(value-after[i]) < 0.001))
  assert.deepEqual(channels(onboardingPose(start,start)),channels(onboardingPose(start)))
})
test('the hand rises and lowers in front of the player for slim and classic arms', () => {
  // The actual skinview3d wrist centres relative to the shoulder. +Z is the face side.
  for (const wristX of [-0.5, -1]) {
    for (const time of [0.1, 0.2, 0.3, 1.5, 1.6]) {
      const hand = new Vector3(wristX, -10, 0).applyEuler(new Euler(...onboardingPose(time, 0).rightArm))
      assert.ok(hand.z > 1, `hand went behind the shoulder at ${time}s (wristX=${wristX}, z=${hand.z})`)
    }
    const raised = new Vector3(wristX, -10, 0).applyEuler(new Euler(...onboardingPose(0.7, 0).rightArm))
    assert.ok(raised.y > 0, 'the raised hand should be above its shoulder')
  }
})
test('idle stays restrained over a full minute', () => {
  for(let t=0;t<60;t+=0.1) {
    const pose=onboardingPose(t)
    assert.ok(channels(pose).every(Number.isFinite))
    assert.ok(Math.abs(pose.head[0])<0.06)
    assert.ok(Math.abs(pose.head[1])<0.06)
    assert.ok(Math.abs(pose.breath)<0.6)
    assert.equal(pose.shift,0)
  }
})
